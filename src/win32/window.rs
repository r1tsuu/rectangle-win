use std::collections::HashMap;
use std::mem::size_of;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic,
    IsWindow, IsWindowVisible, IsZoomed, SW_MAXIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowPos, ShowWindow, WS_CAPTION, WS_CHILD, WS_THICKFRAME,
};
use windows::core::BOOL;

use crate::actions::WindowAction;
use crate::geometry::{
    FrameInsets, Rect, compute_target_rect, is_fullscreen_rect, resolve_cycled_action,
    transfer_to_monitor, transfer_to_monitor_fixed_size,
};
use crate::win32::system::is_d3d_fullscreen_active;

const CYCLE_TOLERANCE_PX: i32 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct WindowId(isize);

impl WindowId {
    fn from_hwnd(hwnd: HWND) -> Self {
        Self(hwnd.0 as isize)
    }

    fn as_hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct MonitorId(isize);

impl MonitorId {
    fn from_hmonitor(hmonitor: HMONITOR) -> Self {
        Self(hmonitor.0 as isize)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct MonitorEntry {
    pub id: MonitorId,
    pub work_area: Rect,
    pub monitor_area: Rect,
}

#[derive(Debug, Clone, Copy)]
struct LastSnap {
    effective_action: WindowAction,
    actual_rect: Rect,
    monitor: MonitorId,
}

#[derive(Debug, Clone, Copy)]
struct WindowState {
    restore_rect: Rect,
    was_maximized: bool,
    last_snap: Option<LastSnap>,
}

#[derive(Debug, Clone, Copy)]
struct WindowCapabilities {
    resizable: bool,
    has_caption: bool,
}

/// Stateful window manipulation engine owned by the worker thread.
#[derive(Debug)]
pub(crate) struct WindowManager {
    states: HashMap<WindowId, WindowState>,
}

impl WindowManager {
    pub(crate) fn new() -> Self {
        Self {
            states: HashMap::new(),
        }
    }

    pub(crate) fn execute(&mut self, action: WindowAction) -> Result<()> {
        if is_d3d_fullscreen_active() {
            tracing::debug!("bypassing action while exclusive D3D fullscreen app is active");
            return Ok(());
        }

        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            tracing::debug!("no foreground window");
            return Ok(());
        }

        let Some(caps) = inspect_window(hwnd) else {
            tracing::debug!(hwnd = ?hwnd.0, "skipping non-manageable foreground window");
            return Ok(());
        };

        if !caps.resizable && requires_resize(action) {
            tracing::debug!(hwnd = ?hwnd.0, ?action, "skipping resize action on non-resizable window");
            return Ok(());
        }

        // Prune dead window handles opportunistically.
        self.states
            .retain(|&id, _| unsafe { IsWindow(Some(id.as_hwnd())).as_bool() });

        let monitors = enumerate_monitors();
        if monitors.is_empty() {
            return Ok(());
        }

        let current_mon =
            MonitorId::from_hmonitor(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) });
        let current_idx = monitors
            .iter()
            .position(|m| m.id == current_mon)
            .unwrap_or(0);
        let current_monitor = monitors[current_idx];

        let raw_rect = get_window_rect(hwnd)?;
        if is_fullscreen_rect(
            raw_rect,
            current_monitor.monitor_area,
            caps.has_caption,
            caps.resizable,
        ) {
            tracing::debug!(hwnd = ?hwnd.0, "bypassing borderless fullscreen window");
            return Ok(());
        }

        let id = WindowId::from_hwnd(hwnd);
        if action == WindowAction::Restore {
            return self.restore_window(hwnd, id, caps);
        }

        self.apply_action(hwnd, id, caps, action, &monitors, current_idx)
    }

    fn restore_window(&mut self, hwnd: HWND, id: WindowId, caps: WindowCapabilities) -> Result<()> {
        if let Some(state) = self.states.remove(&id) {
            if state.was_maximized {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
                tracing::debug!(?id, "restored window to maximized state");
            } else {
                apply_visible_rect(hwnd, state.restore_rect, !caps.resizable, false)?;
                tracing::debug!(?id, rect = ?state.restore_rect, "restored window");
            }
        } else if unsafe { IsZoomed(hwnd).as_bool() } {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
        }
        Ok(())
    }

    fn apply_action(
        &mut self,
        hwnd: HWND,
        id: WindowId,
        caps: WindowCapabilities,
        action: WindowAction,
        monitors: &[MonitorEntry],
        current_idx: usize,
    ) -> Result<()> {
        let current_monitor = monitors[current_idx];
        let current_visible = get_visible_rect(hwnd)?;
        let was_zoomed = unsafe { IsZoomed(hwnd).as_bool() };

        // If the user manually moved/resized away from our last snap, refresh restore state.
        let active_last_snap = self
            .states
            .get(&id)
            .and_then(|s| s.last_snap)
            .filter(|last| {
                last.monitor == current_monitor.id
                    && current_visible.approx_eq(last.actual_rect, CYCLE_TOLERANCE_PX)
            });

        if active_last_snap.is_none() {
            self.states.insert(
                id,
                WindowState {
                    restore_rect: current_visible,
                    was_maximized: was_zoomed,
                    last_snap: None,
                },
            );
        }

        match action {
            WindowAction::NextDisplay | WindowAction::PrevDisplay => {
                if monitors.len() < 2 {
                    return Ok(());
                }
                let next_idx = match action {
                    WindowAction::NextDisplay => (current_idx + 1) % monitors.len(),
                    WindowAction::PrevDisplay => {
                        (current_idx + monitors.len() - 1) % monitors.len()
                    }
                    _ => return Ok(()),
                };
                let dst_monitor = monitors[next_idx];
                let target = if caps.resizable {
                    transfer_to_monitor(
                        current_visible,
                        current_monitor.work_area,
                        dst_monitor.work_area,
                    )
                } else {
                    transfer_to_monitor_fixed_size(
                        current_visible,
                        current_monitor.work_area,
                        dst_monitor.work_area,
                    )
                };
                apply_visible_rect(hwnd, target, !caps.resizable, true)?;
                self.record_last_snap(hwnd, id, action, dst_monitor.id);
                tracing::debug!(?action, ?target, "moved window across display");
            }
            _ => {
                let effective = resolve_cycled_action(
                    action,
                    active_last_snap.map(|s| s.effective_action),
                    current_visible,
                    current_monitor.work_area,
                    CYCLE_TOLERANCE_PX,
                );
                let target =
                    compute_target_rect(effective, current_visible, current_monitor.work_area);
                let nosize = !caps.resizable && effective == WindowAction::Center;
                apply_visible_rect(hwnd, target, nosize, was_zoomed)?;
                self.record_last_snap(hwnd, id, effective, current_monitor.id);
                tracing::debug!(?action, ?effective, ?target, "applied window geometry");
            }
        }

        Ok(())
    }

    fn record_last_snap(
        &mut self,
        hwnd: HWND,
        id: WindowId,
        effective_action: WindowAction,
        monitor: MonitorId,
    ) {
        if let (Ok(actual_rect), Some(state)) = (get_visible_rect(hwnd), self.states.get_mut(&id)) {
            state.last_snap = Some(LastSnap {
                effective_action,
                actual_rect,
                monitor,
            });
        }
    }
}

fn requires_resize(action: WindowAction) -> bool {
    !matches!(
        action,
        WindowAction::Center
            | WindowAction::Restore
            | WindowAction::NextDisplay
            | WindowAction::PrevDisplay
    )
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "size_of::<u32>() is 4 and fits in u32"
)]
fn inspect_window(hwnd: HWND) -> Option<WindowCapabilities> {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
        {
            return None;
        }

        let style = GetWindowLongW(hwnd, GWL_STYLE).cast_unsigned();
        if (style & WS_CHILD.0) != 0 {
            return None;
        }

        // Skip cloaked UWP / other-virtual-desktop windows.
        let mut cloaked: u32 = 0;
        let cloaked_ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
        .is_ok();
        if cloaked_ok && cloaked != 0 {
            return None;
        }

        // Skip shell chrome (desktop, taskbar, start menu hosts, our own IPC window).
        let class_name = get_class_name(hwnd);
        if matches!(
            class_name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "NotifyIconOverflowWindow"
                | "RectangleWinIpc"
        ) {
            return None;
        }

        let resizable = (style & WS_THICKFRAME.0) != 0;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
        if !resizable && !has_caption {
            return None;
        }

        Some(WindowCapabilities {
            resizable,
            has_caption,
        })
    }
}

fn get_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    let Ok(len) = usize::try_from(len) else {
        return String::new();
    };
    if len == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len])
}

fn get_window_rect(hwnd: HWND) -> Result<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &raw mut r) }.context("GetWindowRect failed")?;
    Ok(Rect::from_ltrb(r.left, r.top, r.right, r.bottom))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "size_of::<RECT>() is 16 and fits in u32"
)]
fn get_visible_rect(hwnd: HWND) -> Result<Rect> {
    let mut r = RECT::default();
    let dwm_res = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
    };
    if dwm_res.is_ok() {
        Ok(Rect::from_ltrb(r.left, r.top, r.right, r.bottom))
    } else {
        get_window_rect(hwnd)
    }
}

fn get_frame_insets(hwnd: HWND) -> FrameInsets {
    match (get_window_rect(hwnd), get_visible_rect(hwnd)) {
        (Ok(win_rect), Ok(vis_rect)) => FrameInsets::between(win_rect, vis_rect),
        _ => FrameInsets::default(),
    }
}

fn apply_visible_rect(
    hwnd: HWND,
    visible_target: Rect,
    nosize: bool,
    force_second_pass: bool,
) -> Result<()> {
    let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
    if nosize {
        flags |= SWP_NOSIZE;
    }

    unsafe {
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }

        let insets = get_frame_insets(hwnd);
        let raw = insets.expand_for_set_window_pos(visible_target);
        if let Err(err) = SetWindowPos(hwnd, None, raw.x, raw.y, raw.width, raw.height, flags) {
            if err.code() == ERROR_ACCESS_DENIED.to_hresult() {
                anyhow::bail!(
                    "access denied moving window (target app is elevated; run `rect start` elevated)"
                );
            }
            return Err(err).context("SetWindowPos failed");
        }

        // Re-check insets after un-maximizing or crossing monitors with different DPIs.
        let updated_insets = get_frame_insets(hwnd);
        if force_second_pass || updated_insets != insets {
            let updated_raw = updated_insets.expand_for_set_window_pos(visible_target);
            let _ = SetWindowPos(
                hwnd,
                None,
                updated_raw.x,
                updated_raw.y,
                updated_raw.width,
                updated_raw.height,
                flags,
            );
        }
    }
    Ok(())
}

/// Enumerates active monitors sorted stably left-to-right, then top-to-bottom.
#[expect(
    clippy::cast_possible_truncation,
    reason = "size_of::<MONITORINFO>() is 40 and fits in u32"
)]
pub(crate) fn enumerate_monitors() -> Vec<MonitorEntry> {
    unsafe extern "system" fn enum_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _lprect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(lparam.0 as *mut Vec<MonitorEntry>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmonitor, &raw mut info).as_bool() } {
            let w = info.rcWork;
            let m = info.rcMonitor;
            list.push(MonitorEntry {
                id: MonitorId::from_hmonitor(hmonitor),
                work_area: Rect::from_ltrb(w.left, w.top, w.right, w.bottom),
                monitor_area: Rect::from_ltrb(m.left, m.top, m.right, m.bottom),
            });
        }
        BOOL(1)
    }

    let mut monitors: Vec<MonitorEntry> = Vec::new();
    let ptr = (&raw mut monitors) as isize;
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(ptr));
    }

    monitors.sort_by_key(|m| (m.work_area.x, m.work_area.y));
    monitors
}
