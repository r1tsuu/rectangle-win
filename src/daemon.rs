use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;

use anyhow::{Context, Result, bail};
use crossbeam_channel::{Sender, bounded};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
    WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{BOOL, PCWSTR};

use crate::actions::WindowAction;
use crate::win32::dpi::init_dpi_awareness;
use crate::win32::hook::{KeyboardHook, reset_modifiers};
use crate::win32::system::{is_process_elevated, is_windows_snap_enabled};
use crate::win32::window::{WindowManager, enumerate_monitors};

const IPC_CLASS_NAME: &[u16] = &[
    b'R' as u16,
    b'e' as u16,
    b'c' as u16,
    b't' as u16,
    b'a' as u16,
    b'n' as u16,
    b'g' as u16,
    b'l' as u16,
    b'e' as u16,
    b'W' as u16,
    b'i' as u16,
    b'n' as u16,
    b'I' as u16,
    b'p' as u16,
    b'c' as u16,
    0,
];
const IPC_WINDOW_TITLE: &[u16] = &[
    b'R' as u16,
    b'e' as u16,
    b'c' as u16,
    b't' as u16,
    b'D' as u16,
    b'a' as u16,
    b'e' as u16,
    b'm' as u16,
    b'o' as u16,
    b'n' as u16,
    0,
];

const WM_APP_EXEC_ACTION: u32 = WM_APP + 1;

static IPC_ACTION_TX: OnceLock<Sender<Option<WindowAction>>> = OnceLock::new();
static DAEMON_HWND: AtomicIsize = AtomicIsize::new(0);

pub(crate) fn find_daemon_window() -> Option<HWND> {
    unsafe {
        FindWindowW(
            PCWSTR(IPC_CLASS_NAME.as_ptr()),
            PCWSTR(IPC_WINDOW_TITLE.as_ptr()),
        )
        .ok()
        .filter(|h| !h.0.is_null())
    }
}

pub(crate) fn start_detached() -> Result<()> {
    if find_daemon_window().is_some() {
        bail!("rect daemon is already running (use `rect stop` first)");
    }

    let exe = std::env::current_exe().context("failed to locate current executable")?;
    Command::new(exe)
        .args(["start", "--foreground"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS.0 | CREATE_NO_WINDOW.0)
        .spawn()
        .context("failed to spawn detached daemon process")?;

    println!("rect daemon started in background");
    Ok(())
}

pub(crate) fn run_foreground() -> Result<()> {
    init_dpi_awareness();

    if find_daemon_window().is_some() {
        bail!("rect daemon is already running");
    }

    let (tx, rx) = bounded::<Option<WindowAction>>(64);
    let _ = IPC_ACTION_TX.set(tx.clone());

    let worker = thread::Builder::new()
        .name("rect-window-worker".into())
        .spawn(move || {
            let mut wm = WindowManager::new();
            while let Ok(Some(action)) = rx.recv() {
                if let Err(err) = wm.execute(action) {
                    tracing::warn!(?action, "window action failed: {err:#}");
                }
            }
        })
        .context("failed to spawn worker thread")?;

    let ipc_hwnd = create_ipc_window()?;
    DAEMON_HWND.store(ipc_hwnd.0 as isize, Ordering::Release);
    install_ctrl_c_handler();

    unsafe {
        if let Err(err) = WTSRegisterSessionNotification(ipc_hwnd, NOTIFY_FOR_THIS_SESSION) {
            tracing::warn!("WTSRegisterSessionNotification failed: {err}");
        }
    }

    let hook = KeyboardHook::install(tx.clone())?;
    tracing::info!("rect daemon running (Ctrl+Alt bindings active, Win+Snap shortcuts suppressed)");

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&raw mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
        let _ = WTSUnRegisterSessionNotification(ipc_hwnd);
        let _ = DestroyWindow(ipc_hwnd);
    }

    DAEMON_HWND.store(0, Ordering::Release);
    drop(hook);
    let _ = tx.send(None);
    let _ = worker.join();
    tracing::info!("rect daemon stopped");
    Ok(())
}

pub(crate) fn stop_daemon() -> Result<()> {
    if let Some(hwnd) = find_daemon_window() {
        unsafe {
            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))
                .context("failed to signal daemon to stop")?;
        }
        println!("rect daemon stop signal sent");
    } else {
        println!("rect daemon is not running");
    }
    Ok(())
}

pub(crate) fn print_status() {
    if find_daemon_window().is_some() {
        println!("running");
    } else {
        println!("stopped");
    }
}

pub(crate) fn exec_action(action: WindowAction) -> Result<()> {
    if let Some(hwnd) = find_daemon_window() {
        unsafe {
            PostMessageW(
                Some(hwnd),
                WM_APP_EXEC_ACTION,
                WPARAM(action.id()),
                LPARAM(0),
            )
            .context("failed to send action to running daemon")?;
        }
        return Ok(());
    }

    init_dpi_awareness();
    let mut wm = WindowManager::new();
    wm.execute(action)
}

pub(crate) fn run_doctor() {
    init_dpi_awareness();

    let daemon_running = find_daemon_window().is_some();
    let elevated = is_process_elevated();
    let native_snap = match is_windows_snap_enabled() {
        Some(true) => "enabled (Win+Arrow keys suppressed while rect runs)",
        Some(false) => "disabled in Windows Settings",
        None => "unknown",
    };
    let monitors = enumerate_monitors();

    println!("rect doctor");
    println!("-----------");
    println!(
        "Daemon status : {}",
        if daemon_running { "running" } else { "stopped" }
    );
    println!(
        "Privileges    : {}",
        if elevated {
            "elevated (can manage Admin windows)"
        } else {
            "standard (Admin windows ignored under UIPI)"
        }
    );
    println!("Native Snap   : {native_snap}");
    println!("DPI awareness : Per-Monitor V2 enabled");
    println!("Monitors ({}) :", monitors.len());
    for (idx, m) in monitors.iter().enumerate() {
        println!(
            "  [{idx}] work = ({}, {}) {}x{} | full = ({}, {}) {}x{}",
            m.work_area.x,
            m.work_area.y,
            m.work_area.width,
            m.work_area.height,
            m.monitor_area.x,
            m.monitor_area.y,
            m.monitor_area.width,
            m.monitor_area.height,
        );
    }
}

fn install_ctrl_c_handler() {
    unsafe extern "system" fn ctrl_handler(ctrl_type: u32) -> BOOL {
        if ctrl_type == CTRL_C_EVENT || ctrl_type == CTRL_BREAK_EVENT {
            let raw = DAEMON_HWND.load(Ordering::Acquire);
            if raw != 0 {
                let hwnd = HWND(raw as *mut _);
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                return BOOL(1);
            }
        }
        BOOL(0)
    }

    unsafe {
        if let Err(err) = SetConsoleCtrlHandler(Some(ctrl_handler), true) {
            tracing::warn!("SetConsoleCtrlHandler failed: {err}");
        }
    }
}

fn create_ipc_window() -> Result<HWND> {
    unsafe {
        let hinstance = GetModuleHandleW(None).context("GetModuleHandleW failed")?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(ipc_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(IPC_CLASS_NAME.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&raw const wc);

        // Hidden zero-size tool window: invisible in taskbar and Alt+Tab, yet receives
        // broadcast notifications (WM_DISPLAYCHANGE) and WTS session lock/unlock events.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(IPC_CLASS_NAME.as_ptr()),
            PCWSTR(IPC_WINDOW_TITLE.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .context("CreateWindowExW failed")?;

        Ok(hwnd)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "WTS session event codes in wparam are u32 constants"
)]
unsafe extern "system" fn ipc_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_EXEC_ACTION => {
            if let Some(action) = WindowAction::from_id(wparam.0)
                && let Some(tx) = IPC_ACTION_TX.get()
            {
                let _ = tx.try_send(Some(action));
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            let event = wparam.0 as u32;
            if event == WTS_SESSION_LOCK || event == WTS_SESSION_UNLOCK {
                reset_modifiers();
                tracing::debug!(event, "session lock/unlock: reset modifier state");
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            tracing::info!("display configuration changed");
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
