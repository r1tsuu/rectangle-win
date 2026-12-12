use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::OnceLock;
use std::thread;

use anyhow::{Context, Result, bail};
use crossbeam_channel::{Sender, bounded};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW, GetMessageW,
    HWND_MESSAGE, MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, WM_APP,
    WM_CLOSE, WM_DESTROY, WNDCLASSW,
};
use windows::core::PCWSTR;

use crate::actions::WindowAction;
use crate::win32::dpi::init_dpi_awareness;
use crate::win32::hook::KeyboardHook;
use crate::win32::window::{WindowManager, enumerate_monitors};

const IPC_CLASS_NAME: &[u16] = &[
    b'R' as u16, b'e' as u16, b'c' as u16, b't' as u16, b'a' as u16, b'n' as u16, b'g' as u16,
    b'l' as u16, b'e' as u16, b'W' as u16, b'i' as u16, b'n' as u16, b'I' as u16, b'p' as u16,
    b'c' as u16, 0,
];
const IPC_WINDOW_TITLE: &[u16] = &[
    b'R' as u16, b'e' as u16, b'c' as u16, b't' as u16, b'D' as u16, b'a' as u16, b'e' as u16,
    b'm' as u16, b'o' as u16, b'n' as u16, 0,
];

const WM_APP_EXEC_ACTION: u32 = WM_APP + 1;

static IPC_ACTION_TX: OnceLock<Sender<WindowAction>> = OnceLock::new();

pub fn find_daemon_window() -> Option<HWND> {
    unsafe {
        FindWindowExW(
            Some(HWND_MESSAGE),
            None,
            PCWSTR(IPC_CLASS_NAME.as_ptr()),
            PCWSTR(IPC_WINDOW_TITLE.as_ptr()),
        )
        .ok()
        .filter(|h| !h.0.is_null())
    }
}

pub fn start_detached() -> Result<()> {
    if find_daemon_window().is_some() {
        bail!("rect daemon is already running (use `rect stop` first)");
    }

    let exe = std::env::current_exe().context("failed to locate current executable")?;
    Command::new(exe)
        .args(["start", "--foreground"])
        .creation_flags(DETACHED_PROCESS.0 | CREATE_NO_WINDOW.0)
        .spawn()
        .context("failed to spawn detached daemon process")?;

    println!("rect daemon started in background");
    Ok(())
}

pub fn run_foreground() -> Result<()> {
    init_dpi_awareness();

    if find_daemon_window().is_some() {
        bail!("rect daemon is already running");
    }

    let (tx, rx) = bounded::<WindowAction>(64);
    let _ = IPC_ACTION_TX.set(tx.clone());

    let worker = thread::Builder::new()
        .name("rect-window-worker".into())
        .spawn(move || {
            let mut wm = WindowManager::new();
            while let Ok(action) = rx.recv() {
                if let Err(err) = wm.execute(action) {
                    tracing::warn!(?action, "window action failed: {err:#}");
                }
            }
        })
        .context("failed to spawn worker thread")?;

    let ipc_hwnd = create_ipc_window()?;
    let _hook = KeyboardHook::install(tx)?;

    tracing::info!("rect daemon running (Ctrl+Alt bindings active, Win+Snap shortcuts suppressed)");

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = DestroyWindow(ipc_hwnd);
    }

    drop(_hook);
    let _ = worker.join();
    tracing::info!("rect daemon stopped");
    Ok(())
}

pub fn stop_daemon() -> Result<()> {
    match find_daemon_window() {
        Some(hwnd) => {
            unsafe {
                PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))
                    .context("failed to signal daemon to stop")?;
            }
            println!("rect daemon stop signal sent");
            Ok(())
        }
        None => {
            println!("rect daemon is not running");
            Ok(())
        }
    }
}

pub fn print_status() {
    if find_daemon_window().is_some() {
        println!("running");
    } else {
        println!("stopped");
    }
}

pub fn exec_action(action: WindowAction) -> Result<()> {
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

    // Fallback: execute directly when daemon isn't running.
    init_dpi_awareness();
    let mut wm = WindowManager::new();
    wm.execute(action)
}

pub fn run_doctor() {
    init_dpi_awareness();

    let daemon_running = find_daemon_window().is_some();
    let monitors = enumerate_monitors();

    println!("rect doctor");
    println!("-----------");
    println!(
        "Daemon status : {}",
        if daemon_running { "running" } else { "stopped" }
    );
    println!("DPI awareness : Per-Monitor V2 enabled");
    println!("Monitors ({}) :", monitors.len());
    for (idx, m) in monitors.iter().enumerate() {
        println!(
            "  [{}] work_area = ({}, {}) {}x{}",
            idx, m.work_area.x, m.work_area.y, m.work_area.width, m.work_area.height
        );
    }
    println!(
        "Note          : Elevated (Admin) windows require running `rect start` from an elevated shell."
    );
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
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            PCWSTR(IPC_CLASS_NAME.as_ptr()),
            PCWSTR(IPC_WINDOW_TITLE.as_ptr()),
            Default::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance.into()),
            None,
        )
        .context("CreateWindowExW(HWND_MESSAGE) failed")?;

        Ok(hwnd)
    }
}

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
                let _ = tx.try_send(action);
            }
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
