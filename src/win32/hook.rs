use std::mem::size_of;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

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
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::actions::WindowAction;
use crate::keybindings::{
    KeyDecision, MOD_LALT, MOD_LCTRL, MOD_LSHIFT, MOD_LWIN, MOD_RALT, MOD_RCTRL, MOD_RSHIFT,
    MOD_RWIN, evaluate_keydown, modifier_bit, modifiers_from_bits, reconcile_modifier_bits,
    update_modifier_bits,
};

static ACTION_TX: OnceLock<Sender<Option<WindowAction>>> = OnceLock::new();
static MOD_BITS: AtomicU8 = AtomicU8::new(0);

/// RAII guard for the global `WH_KEYBOARD_LL` hook.
#[derive(Debug)]
pub(crate) struct KeyboardHook {
    handle: HHOOK,
}

impl KeyboardHook {
    /// Installs the low-level keyboard hook on the current thread (which must run
    /// a Win32 message loop).
    pub(crate) fn install(action_tx: Sender<Option<WindowAction>>) -> Result<Self> {
        let _ = ACTION_TX.set(action_tx);
        MOD_BITS.store(query_os_modifier_bits(), Ordering::Relaxed);
        let handle = unsafe {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), None, 0)
                .context("SetWindowsHookExW(WH_KEYBOARD_LL) failed")?
        };
        Ok(Self { handle })
    }

    /// Reinstalls the low-level keyboard hook (e.g., after system resume from sleep/hibernate).
    pub(crate) fn reinstall(&mut self) -> Result<()> {
        unsafe {
            let _ = UnhookWindowsHookEx(self.handle);
        }
        MOD_BITS.store(query_os_modifier_bits(), Ordering::Relaxed);
        self.handle = unsafe {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), None, 0)
                .context("SetWindowsHookExW(WH_KEYBOARD_LL) reinstall failed")?
        };
        Ok(())
    }
}

impl Drop for KeyboardHook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.handle);
        }
    }
}

/// Clears tracked modifier state (called on session lock/unlock via `WM_WTSSESSION_CHANGE`).
pub(crate) fn reset_modifiers() {
    MOD_BITS.store(0, Ordering::Relaxed);
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "Win32 hook wparam carries a u32 message ID and HC_ACTION fits in i32"
)]
unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 {
        let msg = wparam.0 as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

        if is_down || is_up {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };

            // Ignore synthetic keys (including our own 0xFF Start/Alt mask key).
            if (kb.flags.0 & LLKHF_INJECTED.0) == 0 {
                if modifier_bit(kb.vkCode).is_some() {
                    let prev = MOD_BITS.load(Ordering::Relaxed);
                    let next = update_modifier_bits(prev, kb.vkCode, is_down);
                    MOD_BITS.store(next, Ordering::Relaxed);
                } else if is_down {
                    // Combine tracked hook transitions with live OS state to recover from
                    // missed keyups across UAC prompts or elevated windows.
                    let tracked = MOD_BITS.load(Ordering::Relaxed);
                    let os_bits = query_os_modifier_bits();
                    let reconciled = reconcile_modifier_bits(tracked, os_bits) | os_bits;
                    MOD_BITS.store(reconciled, Ordering::Relaxed);

                    let mods = modifiers_from_bits(reconciled);
                    match evaluate_keydown(kb.vkCode, mods) {
                        KeyDecision::PassThrough => {}
                        KeyDecision::SuppressWindowsShortcut => {
                            inject_menu_mask_key();
                            return LRESULT(1);
                        }
                        KeyDecision::Trigger(action) => {
                            if mods.win() || mods.alt() {
                                inject_menu_mask_key();
                            }
                            if let Some(tx) = ACTION_TX.get() {
                                let _ = tx.try_send(Some(action));
                            }
                            return LRESULT(1);
                        }
                    }
                }
            }
        }
    }

    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn is_key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(i32::from(vk.0)).cast_unsigned() & 0x8000) != 0 }
}

fn query_os_modifier_bits() -> u8 {
    let mut bits = 0u8;
    if is_key_down(VK_LCONTROL) {
        bits |= MOD_LCTRL;
    }
    if is_key_down(VK_RCONTROL) {
        bits |= MOD_RCTRL;
    }
    if is_key_down(VK_LMENU) {
        bits |= MOD_LALT;
    }
    if is_key_down(VK_RMENU) {
        bits |= MOD_RALT;
    }
    if is_key_down(VK_LSHIFT) {
        bits |= MOD_LSHIFT;
    }
    if is_key_down(VK_RSHIFT) {
        bits |= MOD_RSHIFT;
    }
    if is_key_down(VK_LWIN) {
        bits |= MOD_LWIN;
    }
    if is_key_down(VK_RWIN) {
        bits |= MOD_RWIN;
    }
    bits
}

/// Injects an unassigned synthetic virtual key (`0xFF`) so that releasing `Win`
/// or `Alt` after a swallowed chord does not open the Start Menu or activate a
/// window's menu bar.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "size_of::<INPUT>() is a small fixed constant (40 bytes on x64)"
)]
fn inject_menu_mask_key() {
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
