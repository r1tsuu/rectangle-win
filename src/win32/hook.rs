use std::mem::size_of;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use crossbeam_channel::Sender;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::actions::WindowAction;
use crate::keybindings::{KeyDecision, Modifiers, evaluate_keydown};

static ACTION_TX: OnceLock<Sender<WindowAction>> = OnceLock::new();

/// RAII guard for the global `WH_KEYBOARD_LL` hook.
pub struct KeyboardHook {
    handle: HHOOK,
}

impl KeyboardHook {
    /// Installs the low-level keyboard hook on the current thread (which must run
    /// a Win32 message loop).
    pub fn install(action_tx: Sender<WindowAction>) -> Result<Self> {
        let _ = ACTION_TX.set(action_tx);
        let handle = unsafe {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), None, 0)
                .context("SetWindowsHookExW(WH_KEYBOARD_LL) failed")?
        };
        Ok(Self { handle })
    }
}

impl Drop for KeyboardHook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.handle);
        }
    }
}

unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 {
        let msg = wparam.0 as u32;
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };

            // Ignore synthetic keys (including our own 0xFF Start Menu mask key).
            if (kb.flags.0 & LLKHF_INJECTED.0) == 0 {
                let mods = current_modifiers();
                match evaluate_keydown(kb.vkCode, mods) {
                    KeyDecision::PassThrough => {}
                    KeyDecision::SuppressWindowsShortcut => {
                        inject_win_mask_key();
                        return LRESULT(1);
                    }
                    KeyDecision::Trigger(action) => {
                        if mods.win {
                            inject_win_mask_key();
                        }
                        if let Some(tx) = ACTION_TX.get() {
                            let _ = tx.try_send(action);
                        }
                        return LRESULT(1);
                    }
                }
            }
        }
    }

    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn is_key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

fn current_modifiers() -> Modifiers {
    Modifiers {
        ctrl: is_key_down(VK_LCONTROL) || is_key_down(VK_RCONTROL),
        alt: is_key_down(VK_LMENU) || is_key_down(VK_RMENU),
        shift: is_key_down(VK_LSHIFT) || is_key_down(VK_RSHIFT),
        win: is_key_down(VK_LWIN) || is_key_down(VK_RWIN),
    }
}

/// Injects an unassigned synthetic virtual key (`0xFF`) so that when the user
/// releases `Win` after a swallowed `Win + *` chord, Windows Explorer does not
/// interpret it as a bare Start Menu tap.
fn inject_win_mask_key() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xFF),
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xFF),
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}
