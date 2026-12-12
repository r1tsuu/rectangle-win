use crate::actions::WindowAction;

#[cfg(test)]
mod tests;

/// Logical modifier chord bitmask (normalized across left and right keys).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Modifiers(u8);

impl Modifiers {
    pub(crate) const CTRL: Self = Self(1 << 0);
    pub(crate) const ALT: Self = Self(1 << 1);
    pub(crate) const SHIFT: Self = Self(1 << 2);
    pub(crate) const WIN: Self = Self(1 << 3);

    pub(crate) const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    pub(crate) const fn ctrl(self) -> bool {
        self.contains(Self::CTRL)
    }

    pub(crate) const fn alt(self) -> bool {
        self.contains(Self::ALT)
    }

    pub(crate) const fn shift(self) -> bool {
        self.contains(Self::SHIFT)
    }

    pub(crate) const fn win(self) -> bool {
        self.contains(Self::WIN)
    }
}

/// Decision made synchronously inside `WH_KEYBOARD_LL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyDecision {
    /// Let Windows and the focused app handle the key normally.
    PassThrough,
    /// Swallow a built-in Windows shortcut and mask Win so Start Menu stays closed.
    SuppressWindowsShortcut,
    /// Swallow the keystroke and dispatch a Rectangle action to the worker thread.
    Trigger(WindowAction),
}

// Bit flags for the 8 physical modifier keys tracked inside the low-level hook.
pub(crate) const MOD_LCTRL: u8 = 1 << 0;
pub(crate) const MOD_RCTRL: u8 = 1 << 1;
pub(crate) const MOD_LALT: u8 = 1 << 2;
pub(crate) const MOD_RALT: u8 = 1 << 3;
pub(crate) const MOD_LSHIFT: u8 = 1 << 4;
pub(crate) const MOD_RSHIFT: u8 = 1 << 5;
pub(crate) const MOD_LWIN: u8 = 1 << 6;
pub(crate) const MOD_RWIN: u8 = 1 << 7;

// Virtual-Key codes (WinUser.h).
pub(crate) const VK_BACK: u32 = 0x08;
pub(crate) const VK_RETURN: u32 = 0x0D;
pub(crate) const VK_LEFT: u32 = 0x25;
pub(crate) const VK_UP: u32 = 0x26;
pub(crate) const VK_RIGHT: u32 = 0x27;
pub(crate) const VK_DOWN: u32 = 0x28;
pub(crate) const VK_C: u32 = 0x43;
pub(crate) const VK_D: u32 = 0x44;
pub(crate) const VK_E: u32 = 0x45;
pub(crate) const VK_F: u32 = 0x46;
pub(crate) const VK_G: u32 = 0x47;
pub(crate) const VK_I: u32 = 0x49;
pub(crate) const VK_J: u32 = 0x4A;
pub(crate) const VK_K: u32 = 0x4B;
pub(crate) const VK_T: u32 = 0x54;
pub(crate) const VK_U: u32 = 0x55;
pub(crate) const VK_Z: u32 = 0x5A;
pub(crate) const VK_LWIN_CODE: u32 = 0x5B;
pub(crate) const VK_RWIN_CODE: u32 = 0x5C;
pub(crate) const VK_LSHIFT_CODE: u32 = 0xA0;
pub(crate) const VK_RSHIFT_CODE: u32 = 0xA1;
pub(crate) const VK_LCONTROL_CODE: u32 = 0xA2;
pub(crate) const VK_RCONTROL_CODE: u32 = 0xA3;
pub(crate) const VK_LMENU_CODE: u32 = 0xA4;
pub(crate) const VK_RMENU_CODE: u32 = 0xA5;
pub(crate) const VK_OEM_PLUS: u32 = 0xBB; // '=' / '+' on US keyboard
pub(crate) const VK_OEM_MINUS: u32 = 0xBD; // '-' / '_' on US keyboard

/// Maps a modifier VK code to its bit in the tracker mask, or `None` for non-modifiers.
pub(crate) fn modifier_bit(vk_code: u32) -> Option<u8> {
    match vk_code {
        VK_LCONTROL_CODE => Some(MOD_LCTRL),
        VK_RCONTROL_CODE => Some(MOD_RCTRL),
        VK_LMENU_CODE => Some(MOD_LALT),
        VK_RMENU_CODE => Some(MOD_RALT),
        VK_LSHIFT_CODE => Some(MOD_LSHIFT),
        VK_RSHIFT_CODE => Some(MOD_RSHIFT),
        VK_LWIN_CODE => Some(MOD_LWIN),
        VK_RWIN_CODE => Some(MOD_RWIN),
        _ => None,
    }
}

/// Applies a modifier key transition to the tracked bitmask.
pub(crate) fn update_modifier_bits(bits: u8, vk_code: u32, is_down: bool) -> u8 {
    match modifier_bit(vk_code) {
        Some(mask) if is_down => bits | mask,
        Some(mask) => bits & !mask,
        None => bits,
    }
}

/// Drops any modifier bit that Windows reports as no longer physically down
/// (recovers from missed keyups across UAC prompts or elevated windows).
pub(crate) fn reconcile_modifier_bits(tracked: u8, os_async_down: u8) -> u8 {
    tracked & os_async_down
}

/// Projects the 8-key bitmask onto logical `Modifiers`.
pub(crate) fn modifiers_from_bits(bits: u8) -> Modifiers {
    let mut mods = Modifiers::default();
    if (bits & (MOD_LCTRL | MOD_RCTRL)) != 0 {
        mods = mods.with(Modifiers::CTRL);
    }
    if (bits & (MOD_LALT | MOD_RALT)) != 0 {
        mods = mods.with(Modifiers::ALT);
    }
    if (bits & (MOD_LSHIFT | MOD_RSHIFT)) != 0 {
        mods = mods.with(Modifiers::SHIFT);
    }
    if (bits & (MOD_LWIN | MOD_RWIN)) != 0 {
        mods = mods.with(Modifiers::WIN);
    }
    mods
}

/// Evaluates a keydown event against Rectangle's US defaults and the Windows Snap suppression list.
pub(crate) fn evaluate_keydown(vk_code: u32, mods: Modifiers) -> KeyDecision {
    // 1. Ctrl + Alt + Win + Left/Right -> Previous / Next Display (macOS Ctrl+Opt+Cmd+Left/Right)
    if mods == Modifiers::CTRL.with(Modifiers::ALT).with(Modifiers::WIN) {
        return match vk_code {
            VK_RIGHT => KeyDecision::Trigger(WindowAction::NextDisplay),
            VK_LEFT => KeyDecision::Trigger(WindowAction::PrevDisplay),
            _ => KeyDecision::PassThrough,
        };
    }

    // 2. Ctrl + Alt + <key> -> Rectangle core defaults (macOS Ctrl+Opt+<key>)
    if mods == Modifiers::CTRL.with(Modifiers::ALT) {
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

    // 3. Suppress built-in Windows Snap / window-management shortcuts.
    if mods.win() && !mods.ctrl() {
        let is_arrow = matches!(vk_code, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN);

        if !mods.shift() && !mods.alt() && is_arrow {
            return KeyDecision::SuppressWindowsShortcut;
        }
        if mods.shift() && !mods.alt() && is_arrow {
            return KeyDecision::SuppressWindowsShortcut;
        }
        if mods.alt() && !mods.shift() && matches!(vk_code, VK_UP | VK_DOWN) {
            return KeyDecision::SuppressWindowsShortcut;
        }
        if !mods.shift() && !mods.alt() && vk_code == VK_Z {
            return KeyDecision::SuppressWindowsShortcut;
        }
    }

    KeyDecision::PassThrough
}
