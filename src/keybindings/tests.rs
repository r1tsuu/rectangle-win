use super::*;

const CTRL_ALT: Modifiers = Modifiers::CTRL.with(Modifiers::ALT);
const WIN_ONLY: Modifiers = Modifiers::WIN;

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
    assert_eq!(
        evaluate_keydown(VK_OEM_PLUS, CTRL_ALT),
        KeyDecision::Trigger(WindowAction::Larger)
    );
    assert_eq!(
        evaluate_keydown(VK_OEM_MINUS, CTRL_ALT),
        KeyDecision::Trigger(WindowAction::Smaller)
    );
}

#[test]
fn display_switch_matches_ctrl_alt_win_arrows() {
    let mods = CTRL_ALT.with(Modifiers::WIN);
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
        evaluate_keydown(VK_RIGHT, WIN_ONLY.with(Modifiers::SHIFT)),
        KeyDecision::SuppressWindowsShortcut
    );
    assert_eq!(
        evaluate_keydown(VK_UP, WIN_ONLY.with(Modifiers::ALT)),
        KeyDecision::SuppressWindowsShortcut
    );

    // Non-snap Win shortcuts must pass through untouched (e.g. Win+E).
    assert_eq!(evaluate_keydown(VK_E, WIN_ONLY), KeyDecision::PassThrough);
}

#[test]
fn modifier_tracker_updates_and_reconciles_stuck_keys() {
    let mut bits = 0u8;
    bits = update_modifier_bits(bits, VK_LCONTROL_CODE, true);
    bits = update_modifier_bits(bits, VK_LMENU_CODE, true);
    assert_eq!(modifiers_from_bits(bits), CTRL_ALT);

    // Simulate Win+L where Win keyup was lost on the lock screen:
    bits = update_modifier_bits(bits, VK_LWIN_CODE, true);
    assert!(modifiers_from_bits(bits).win());

    // OS reports only Ctrl+Alt are actually held after unlock:
    bits = reconcile_modifier_bits(bits, MOD_LCTRL | MOD_LALT);
    assert_eq!(modifiers_from_bits(bits), CTRL_ALT);

    bits = update_modifier_bits(bits, VK_LCONTROL_CODE, false);
    assert!(!modifiers_from_bits(bits).ctrl());
    assert!(modifiers_from_bits(bits).alt());
}
