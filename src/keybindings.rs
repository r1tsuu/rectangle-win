use crate::actions::WindowAction;

/// Active modifier flags normalized for US layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

/// Decision made synchronously inside `WH_KEYBOARD_LL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyDecision {
    /// Let Windows / focused app process the key normally.
    PassThrough,
    /// Swallow a built-in Windows shortcut (and mask Win key so Start Menu doesn't open).
    SuppressWindowsShortcut,
    /// Swallow keystroke and dispatch a Rectangle action to the worker thread.
    Trigger(WindowAction),
}

// Virtual-Key codes (WinUser.h)
pub const VK_BACK: u32 = 0x08;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_C: u32 = 0x43;
pub const VK_D: u32 = 0x44;
pub const VK_E: u32 = 0x45;
pub const VK_F: u32 = 0x46;
pub const VK_G: u32 = 0x47;
pub const VK_I: u32 = 0x49;
pub const VK_J: u32 = 0x4A;
pub const VK_K: u32 = 0x4B;
pub const VK_T: u32 = 0x54;
pub const VK_U: u32 = 0x55;
pub const VK_Z: u32 = 0x5A;
pub const VK_OEM_PLUS: u32 = 0xBB; // '=' / '+' on US keyboard
pub const VK_OEM_MINUS: u32 = 0xBD; // '-' / '_' on US keyboard

/// Evaluates a keydown event against Rectangle's US defaults and the Windows Snap suppression list.
pub fn evaluate_keydown(vk_code: u32, mods: Modifiers) -> KeyDecision {
    // 1. Ctrl + Alt + Win + Left/Right -> Previous / Next Display (macOS Ctrl+Opt+Cmd+Left/Right)
    if mods.ctrl && mods.alt && mods.win && !mods.shift {
        return match vk_code {
            VK_RIGHT => KeyDecision::Trigger(WindowAction::NextDisplay),
            VK_LEFT => KeyDecision::Trigger(WindowAction::PrevDisplay),
            _ => KeyDecision::PassThrough,
        };
    }

    // 2. Ctrl + Alt + <key> -> Rectangle core defaults (macOS Ctrl+Opt+<key>)
    if mods.ctrl && mods.alt && !mods.win && !mods.shift {
        let action = match vk_code {
            VK_LEFT => Some(WindowAction::LeftHalf),
            VK_RIGHT => Some(WindowAction::RightHalf),
            VK_UP => Some(WindowAction::TopHalf),
            VK_DOWN => Some(WindowAction::BottomHalf),
            VK_U => Some(WindowAction::TopLeft),
            VK_I => Some(WindowAction::TopRight),
            VK_J => Some(WindowAction::BottomLeft),
            VK_K => Some(WindowAction::BottomRight),
            VK_D => Some(WindowAction::FirstThird),
            VK_F => Some(WindowAction::CenterThird),
            VK_G => Some(WindowAction::LastThird),
            VK_E => Some(WindowAction::FirstTwoThirds),
            VK_T => Some(WindowAction::LastTwoThirds),
            VK_RETURN => Some(WindowAction::Maximize),
            VK_C => Some(WindowAction::Center),
            VK_BACK => Some(WindowAction::Restore),
            VK_OEM_PLUS => Some(WindowAction::Larger),
            VK_OEM_MINUS => Some(WindowAction::Smaller),
            _ => None,
        };
        if let Some(action) = action {
            return KeyDecision::Trigger(action);
        }
    }

    // 3. Suppress built-in Windows Snap / window-management shortcuts
    if mods.win && !mods.ctrl {
        let is_arrow = matches!(vk_code, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN);

        // Win + Arrows (Snap left/right, maximize, restore/minimize)
        if !mods.shift && !mods.alt && is_arrow {
            return KeyDecision::SuppressWindowsShortcut;
        }
        // Win + Shift + Arrows (Move across monitors, vertical stretch/restore)
        if mods.shift && !mods.alt && is_arrow {
            return KeyDecision::SuppressWindowsShortcut;
        }
        // Win + Alt + Up/Down (Windows 11 top/bottom half snap)
        if mods.alt && !mods.shift && matches!(vk_code, VK_UP | VK_DOWN) {
            return KeyDecision::SuppressWindowsShortcut;
        }
        // Win + Z (Windows 11 Snap Layouts flyout)
        if !mods.shift && !mods.alt && vk_code == VK_Z {
            return KeyDecision::SuppressWindowsShortcut;
        }
    }

    KeyDecision::PassThrough
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL_ALT: Modifiers = Modifiers {
        ctrl: true,
        alt: true,
        shift: false,
        win: false,
    };

    const WIN_ONLY: Modifiers = Modifiers {
        ctrl: false,
        alt: false,
        shift: false,
        win: true,
    };

    #[test]
    fn rectangle_defaults_match() {
        assert_eq!(
            evaluate_keydown(VK_LEFT, CTRL_ALT),
            KeyDecision::Trigger(WindowAction::LeftHalf)
        );
        assert_eq!(
            evaluate_keydown(VK_RETURN, CTRL_ALT),
            KeyDecision::Trigger(WindowAction::Maximize)
        );
        assert_eq!(
            evaluate_keydown(VK_BACK, CTRL_ALT),
            KeyDecision::Trigger(WindowAction::Restore)
        );
        assert_eq!(
            evaluate_keydown(VK_U, CTRL_ALT),
            KeyDecision::Trigger(WindowAction::TopLeft)
        );
    }

    #[test]
    fn display_switch_matches_ctrl_alt_win_arrows() {
        let mods = Modifiers {
            ctrl: true,
            alt: true,
            shift: false,
            win: true,
        };
        assert_eq!(
            evaluate_keydown(VK_RIGHT, mods),
            KeyDecision::Trigger(WindowAction::NextDisplay)
        );
        assert_eq!(
            evaluate_keydown(VK_LEFT, mods),
            KeyDecision::Trigger(WindowAction::PrevDisplay)
        );
    }

    #[test]
    fn suppresses_windows_snap_shortcuts_only() {
        assert_eq!(
            evaluate_keydown(VK_LEFT, WIN_ONLY),
            KeyDecision::SuppressWindowsShortcut
        );
        assert_eq!(
            evaluate_keydown(VK_Z, WIN_ONLY),
            KeyDecision::SuppressWindowsShortcut
        );
        assert_eq!(
            evaluate_keydown(
                VK_RIGHT,
                Modifiers {
                    shift: true,
                    win: true,
                    ..Default::default()
                }
            ),
            KeyDecision::SuppressWindowsShortcut
        );
        assert_eq!(
            evaluate_keydown(
                VK_UP,
                Modifiers {
                    alt: true,
                    win: true,
                    ..Default::default()
                }
            ),
            KeyDecision::SuppressWindowsShortcut
        );

        // Non-snap Win shortcuts must pass through untouched (e.g. Win+E, Win+R)
        assert_eq!(evaluate_keydown(VK_E, WIN_ONLY), KeyDecision::PassThrough);
    }
}
