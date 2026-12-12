use std::collections::HashMap;
use std::mem::size_of;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::core::BOOL;
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic,
    IsWindow, IsWindowVisible, IsZoomed, SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    ShowWindow, WS_CHILD, WS_THICKFRAME,
};

use crate::actions::WindowAction;
use crate::geometry::{
    FrameInsets, Rect, compute_target_rect, resolve_cycled_action, transfer_to_monitor,
};

const CYCLE_TOLERANCE_PX: i32 = 16;

#[derive(Debug, Clone, Copy)]
pub struct MonitorEntry {
    pub handle: isize,
    pub work_area: Rect,
}

/// Stateful window manipulation engine living on the worker thread.
pub struct WindowManager {
    /// Stores the pre-snap visible rect per HWND for `Restore` (`Ctrl+Alt+Backspace`).
    restore_history: HashMap<isize, Rect>,
}

impl WindowManager {
    pub fn new() -> Self {
        Self {
            restore_history: HashMap::new(),
        }
    }

    pub fn execute(&mut self, action: WindowAction) -> Result<()> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            tracing::debug!("no foreground window");
            return Ok(());
        }

        if !is_manageable_window(hwnd) {
            tracing::debug!(hwnd = ?hwnd.0, "skipping non-manageable foreground window");
            return Ok(());
        }

        // Prune dead handles opportunistically.
        self.restore_history
            .retain(|&raw, _| unsafe { IsWindow(Some(HWND(raw as *mut _))).as_bool() });

        let hwnd_key = hwnd.0 as isize;

        if action == WindowAction::Restore {
            if let Some(prev_rect) = self.restore_history.remove(&hwnd_key) {
                apply_visible_rect(hwnd, prev_rect, false)?;
                tracing::debug!(hwnd = hwnd_key, ?prev_rect, "restored window");
            } else if unsafe { IsZoomed(hwnd).as_bool() } {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
            }
            return Ok(());
        }

        let current_visible = get_visible_rect(hwnd)?;
        let monitors = enumerate_monitors();
        if monitors.is_empty() {
            return Ok(());
        }

        let current_mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let current_idx = monitors
            .iter()
            .position(|m| m.handle == current_mon.0 as isize)
            .unwrap_or(0);
        let src_work = monitors[current_idx].work_area;

        // Remember initial geometry before snapping if we haven't already saved one.
        self.restore_history
            .entry(hwnd_key)
            .or_insert(current_visible);

        match action {
            WindowAction::NextDisplay | WindowAction::PrevDisplay => {
                if monitors.len() < 2 {
                    return Ok(());
                }
                let next_idx = match action {
                    WindowAction::NextDisplay => (current_idx + 1) % monitors.len(),
                    WindowAction::PrevDisplay => (current_idx + monitors.len() - 1) % monitors.len(),
                    _ => unreachable!(),
                };
                let dst_work = monitors[next_idx].work_area;
                let target = transfer_to_monitor(current_visible, src_work, dst_work);
                // Double-apply when crossing monitors to settle mixed-DPI rescaling.
                apply_visible_rect(hwnd, target, true)?;
                tracing::debug!(?action, ?target, "moved window across display");
            }
            _ => {
                let effective =
                    resolve_cycled_action(action, current_visible, src_work, CYCLE_TOLERANCE_PX);
                let target = compute_target_rect(effective, current_visible, src_work);
                apply_visible_rect(hwnd, target, false)?;
                tracing::debug!(?action, ?effective, ?target, "applied window geometry");
            }
        }

        Ok(())
    }
}

fn is_manageable_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
        {
            return false;
        }

        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CHILD.0) != 0 {
            return false;
        }

        // Skip cloaked UWP/virtual-desktop windows.
        let mut cloaked: u32 = 0;
        let cloaked_ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        )
        .is_ok();
        if cloaked_ok && cloaked != 0 {
            return false;
        }

        // Skip shell chrome (desktop, taskbar, start menu hosts).
        let class_name = get_class_name(hwnd);
        if matches!(
            class_name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "NotifyIconOverflowWindow"
        ) {
            return false;
        }

        // Only resize windows with a thick frame (standard resizable windows).
        (style & WS_THICKFRAME.0) != 0
    }
}

fn get_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn get_window_rect(hwnd: HWND) -> Result<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.context("GetWindowRect failed")?;
    Ok(Rect::from_ltrb(r.left, r.top, r.right, r.bottom))
}

fn get_visible_rect(hwnd: HWND) -> Result<Rect> {
    let mut r = RECT::default();
    let dwm_res = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut _,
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

fn apply_visible_rect(hwnd: HWND, visible_target: Rect, cross_monitor_double_pass: bool) -> Result<()> {
    unsafe {
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }

        let insets = get_frame_insets(hwnd);
        let raw = insets.expand_for_set_window_pos(visible_target);
        SetWindowPos(
            hwnd,
            None,
            raw.x,
            raw.y,
            raw.width,
            raw.height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .context("SetWindowPos failed")?;

        if cross_monitor_double_pass {
            // Re-read insets after DPI change on the destination monitor and re-align.
            let updated_insets = get_frame_insets(hwnd);
            let updated_raw = updated_insets.expand_for_set_window_pos(visible_target);
            let _ = SetWindowPos(
                hwnd,
                None,
                updated_raw.x,
                updated_raw.y,
                updated_raw.width,
                updated_raw.height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    Ok(())
}

/// Enumerates all active monitors sorted stably left-to-right, then top-to-bottom.
pub fn enumerate_monitors() -> Vec<MonitorEntry> {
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
        if unsafe { GetMonitorInfoW(hmonitor, &mut info).as_bool() } {
            let w = info.rcWork;
            list.push(MonitorEntry {
                handle: hmonitor.0 as isize,
                work_area: Rect::from_ltrb(w.left, w.top, w.right, w.bottom),
            });
        }
        BOOL(1)
    }

    let mut monitors: Vec<MonitorEntry> = Vec::new();
    let ptr = &mut monitors as *mut Vec<MonitorEntry> as isize;
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(ptr));
    }

    monitors.sort_by_key(|m| (m.work_area.x, m.work_area.y));
    monitors
}
