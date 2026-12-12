use crate::actions::WindowAction;

/// Screen-space rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn from_ltrb(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }

    pub const fn right(self) -> i32 {
        self.x + self.width
    }

    pub const fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// Approximate equality within a pixel tolerance (accounts for apps that
    /// snap dimensions to character cells or enforce minimum widths).
    pub fn approx_eq(self, other: Self, tolerance: i32) -> bool {
        (self.x - other.x).abs() <= tolerance
            && (self.y - other.y).abs() <= tolerance
            && (self.width - other.width).abs() <= tolerance
            && (self.height - other.height).abs() <= tolerance
    }
}

/// Per-side invisible DWM frame border insets (`window_rect` vs `extended_frame_bounds`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameInsets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl FrameInsets {
    pub fn between(window_rect: Rect, visible_rect: Rect) -> Self {
        Self {
            left: (visible_rect.x - window_rect.x).max(0),
            top: (visible_rect.y - window_rect.y).max(0),
            right: (window_rect.right() - visible_rect.right()).max(0),
            bottom: (window_rect.bottom() - visible_rect.bottom()).max(0),
        }
    }

    /// Expands a desired visible rect so that after DWM clips invisible drop-shadow
    /// borders, the visible frame lands cleanly on `visible_target`.
    pub fn expand_for_set_window_pos(self, visible_target: Rect) -> Rect {
        Rect {
            x: visible_target.x - self.left,
            y: visible_target.y - self.top,
            width: visible_target.width + self.left + self.right,
            height: visible_target.height + self.top + self.bottom,
        }
    }
}

/// Repeated-press fraction cycling for half actions (Rectangle default: 1/2 -> 2/3 -> 1/3).
pub fn resolve_cycled_action(
    requested: WindowAction,
    current_visible: Rect,
    work_area: Rect,
    tolerance: i32,
) -> WindowAction {
    let half = compute_target_rect(requested, current_visible, work_area);
    match requested {
        WindowAction::LeftHalf => {
            if current_visible.approx_eq(half, tolerance) {
                WindowAction::FirstTwoThirds
            } else {
                let two_thirds =
                    compute_target_rect(WindowAction::FirstTwoThirds, current_visible, work_area);
                if current_visible.approx_eq(two_thirds, tolerance) {
                    WindowAction::FirstThird
                } else {
                    WindowAction::LeftHalf
                }
            }
        }
        WindowAction::RightHalf => {
            if current_visible.approx_eq(half, tolerance) {
                WindowAction::LastTwoThirds
            } else {
                let two_thirds =
                    compute_target_rect(WindowAction::LastTwoThirds, current_visible, work_area);
                if current_visible.approx_eq(two_thirds, tolerance) {
                    WindowAction::LastThird
                } else {
                    WindowAction::RightHalf
                }
            }
        }
        other => other,
    }
}

/// Computes the desired visible rectangle inside `work_area` for a single-monitor action.
pub fn compute_target_rect(action: WindowAction, current: Rect, work: Rect) -> Rect {
    let half_w = work.width / 2;
    let half_h = work.height / 2;
    let third_w = work.width / 3;
    let two_thirds_w = (work.width * 2) / 3;

    match action {
        WindowAction::LeftHalf => Rect::new(work.x, work.y, half_w, work.height),
        WindowAction::RightHalf => Rect::new(work.x + half_w, work.y, work.width - half_w, work.height),
        WindowAction::TopHalf => Rect::new(work.x, work.y, work.width, half_h),
        WindowAction::BottomHalf => {
            Rect::new(work.x, work.y + half_h, work.width, work.height - half_h)
        }
        WindowAction::TopLeft => Rect::new(work.x, work.y, half_w, half_h),
        WindowAction::TopRight => Rect::new(work.x + half_w, work.y, work.width - half_w, half_h),
        WindowAction::BottomLeft => {
            Rect::new(work.x, work.y + half_h, half_w, work.height - half_h)
        }
        WindowAction::BottomRight => Rect::new(
            work.x + half_w,
            work.y + half_h,
            work.width - half_w,
            work.height - half_h,
        ),
        WindowAction::FirstThird => Rect::new(work.x, work.y, third_w, work.height),
        WindowAction::CenterThird => {
            Rect::new(work.x + third_w, work.y, work.width - 2 * third_w, work.height)
        }
        WindowAction::LastThird => {
            Rect::new(work.x + work.width - third_w, work.y, third_w, work.height)
        }
        WindowAction::FirstTwoThirds => Rect::new(work.x, work.y, two_thirds_w, work.height),
        WindowAction::LastTwoThirds => Rect::new(
            work.x + work.width - two_thirds_w,
            work.y,
            two_thirds_w,
            work.height,
        ),
        WindowAction::Maximize => work,
        WindowAction::Center => {
            let w = current.width.min(work.width);
            let h = current.height.min(work.height);
            Rect::new(
                work.x + (work.width - w) / 2,
                work.y + (work.height - h) / 2,
                w,
                h,
            )
        }
        WindowAction::Larger => resize_by_step(current, work, 1),
        WindowAction::Smaller => resize_by_step(current, work, -1),
        WindowAction::Restore | WindowAction::NextDisplay | WindowAction::PrevDisplay => current,
    }
}

/// Transfers `current` proportionally from `src_work` onto `dst_work`.
pub fn transfer_to_monitor(current: Rect, src_work: Rect, dst_work: Rect) -> Rect {
    let rel_x = (current.x - src_work.x) as f64 / src_work.width.max(1) as f64;
    let rel_y = (current.y - src_work.y) as f64 / src_work.height.max(1) as f64;
    let rel_w = current.width as f64 / src_work.width.max(1) as f64;
    let rel_h = current.height as f64 / src_work.height.max(1) as f64;

    let w = ((rel_w * dst_work.width as f64).round() as i32).clamp(200, dst_work.width);
    let h = ((rel_h * dst_work.height as f64).round() as i32).clamp(150, dst_work.height);
    let x = (dst_work.x + (rel_x * dst_work.width as f64).round() as i32)
        .clamp(dst_work.x, dst_work.right() - w);
    let y = (dst_work.y + (rel_y * dst_work.height as f64).round() as i32)
        .clamp(dst_work.y, dst_work.bottom() - h);

    Rect::new(x, y, w, h)
}

fn resize_by_step(current: Rect, work: Rect, direction: i32) -> Rect {
    let step_w = (work.width / 20).max(20) * direction;
    let step_h = (work.height / 20).max(20) * direction;

    let min_w = (work.width / 6).max(300);
    let min_h = (work.height / 6).max(200);

    let new_w = (current.width + step_w * 2).clamp(min_w, work.width);
    let new_h = (current.height + step_h * 2).clamp(min_h, work.height);

    let center_x = current.x + current.width / 2;
    let center_y = current.y + current.height / 2;

    let new_x = (center_x - new_w / 2).clamp(work.x, work.right() - new_w);
    let new_y = (center_y - new_h / 2).clamp(work.y, work.bottom() - new_h);

    Rect::new(new_x, new_y, new_w, new_h)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn repeated_left_half_cycles_half_two_thirds_one_third() {
        let random = Rect::new(100, 100, 800, 600);
        let a1 = resolve_cycled_action(WindowAction::LeftHalf, random, WORK, 16);
        assert_eq!(a1, WindowAction::LeftHalf);

        let r1 = compute_target_rect(a1, random, WORK);
        let a2 = resolve_cycled_action(WindowAction::LeftHalf, r1, WORK, 16);
        assert_eq!(a2, WindowAction::FirstTwoThirds);

        let r2 = compute_target_rect(a2, r1, WORK, );
        let a3 = resolve_cycled_action(WindowAction::LeftHalf, r2, WORK, 16);
        assert_eq!(a3, WindowAction::FirstThird);

        let r3 = compute_target_rect(a3, r2, WORK);
        let a4 = resolve_cycled_action(WindowAction::LeftHalf, r3, WORK, 16);
        assert_eq!(a4, WindowAction::LeftHalf);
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
}
