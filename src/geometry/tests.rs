use super::*;

const MONITOR: Rect = Rect::new(0, 0, 1920, 1080);
const WORK: Rect = Rect::new(0, 0, 1920, 1040);

#[test]
fn halves_tile_without_gap() {
    let left = compute_target_rect(WindowAction::LeftHalf, WORK, WORK);
    let right = compute_target_rect(WindowAction::RightHalf, WORK, WORK);
    assert_eq!(left, Rect::new(0, 0, 960, 1040));
    assert_eq!(right, Rect::new(960, 0, 960, 1040));
    assert_eq!(left.right(), right.x);
    assert_eq!(right.right(), WORK.right());
}

#[test]
fn thirds_cover_full_width() {
    let first = compute_target_rect(WindowAction::FirstThird, WORK, WORK);
    let center = compute_target_rect(WindowAction::CenterThird, WORK, WORK);
    let last = compute_target_rect(WindowAction::LastThird, WORK, WORK);
    assert_eq!(first.right(), center.x);
    assert_eq!(center.right(), last.x);
    assert_eq!(last.right(), WORK.right());
}

#[test]
fn quarters_tile_work_area() {
    let tl = compute_target_rect(WindowAction::TopLeft, WORK, WORK);
    let tr = compute_target_rect(WindowAction::TopRight, WORK, WORK);
    let bl = compute_target_rect(WindowAction::BottomLeft, WORK, WORK);
    let br = compute_target_rect(WindowAction::BottomRight, WORK, WORK);
    assert_eq!(tl.right(), tr.x);
    assert_eq!(tl.bottom(), bl.y);
    assert_eq!(bl.right(), br.x);
    assert_eq!(br.right(), WORK.right());
    assert_eq!(br.bottom(), WORK.bottom());
}

#[test]
fn repeated_left_half_cycles_half_two_thirds_one_third() {
    let random = Rect::new(100, 100, 800, 600);
    let a1 = resolve_cycled_action(WindowAction::LeftHalf, None, random, WORK, 24);
    assert_eq!(a1, WindowAction::LeftHalf);

    let r1 = compute_target_rect(a1, random, WORK);
    let a2 = resolve_cycled_action(WindowAction::LeftHalf, Some(a1), r1, WORK, 24);
    assert_eq!(a2, WindowAction::FirstTwoThirds);

    let r2 = compute_target_rect(a2, r1, WORK);
    let a3 = resolve_cycled_action(WindowAction::LeftHalf, Some(a2), r2, WORK, 24);
    assert_eq!(a3, WindowAction::FirstThird);

    let r3 = compute_target_rect(a3, r2, WORK);
    let a4 = resolve_cycled_action(WindowAction::LeftHalf, Some(a3), r3, WORK, 24);
    assert_eq!(a4, WindowAction::LeftHalf);
}

#[test]
fn cycling_works_for_character_cell_quantized_terminal() {
    // Windows Terminal rounds 960x1040 to 948x1012 (28px height delta).
    let quantized_terminal = Rect::new(0, 0, 948, 1012);
    let next = resolve_cycled_action(
        WindowAction::LeftHalf,
        Some(WindowAction::LeftHalf),
        quantized_terminal,
        WORK,
        24,
    );
    assert_eq!(next, WindowAction::FirstTwoThirds);
}

#[test]
fn fullscreen_detection_distinguishes_borderless_vs_normal() {
    assert!(is_fullscreen_rect(MONITOR, MONITOR, false, false));
    assert!(is_fullscreen_rect(MONITOR, MONITOR, true, false));
    assert!(!is_fullscreen_rect(MONITOR, MONITOR, true, true));
    assert!(!is_fullscreen_rect(WORK, MONITOR, false, false));
}

#[test]
fn dwm_inset_expansion_aligns_visible_frame() {
    let insets = FrameInsets {
        left: 7,
        top: 0,
        right: 7,
        bottom: 7,
    };
    let visible = Rect::new(0, 0, 960, 1040);
    let expanded = insets.expand_for_set_window_pos(visible);
    assert_eq!(expanded, Rect::new(-7, 0, 974, 1047));
}

#[test]
fn transfer_to_monitor_preserves_half_proportion() {
    let dst = Rect::new(1920, 0, 2560, 1400);
    let left_half = Rect::new(0, 0, 960, 1040);
    let moved = transfer_to_monitor(left_half, WORK, dst);
    assert_eq!(moved, Rect::new(1920, 0, 1280, 1400));
}

#[test]
fn fixed_size_transfer_keeps_dimensions() {
    let dst = Rect::new(1920, 0, 2560, 1400);
    let dialog = Rect::new(480, 260, 400, 300);
    let moved = transfer_to_monitor_fixed_size(dialog, WORK, dst);
    assert_eq!(moved.width, 400);
    assert_eq!(moved.height, 300);
    assert!(moved.x >= dst.x && moved.right() <= dst.right());
}
