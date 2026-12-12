use crate::actions::WindowAction;

#[cfg(test)]
mod tests;

/// Screen-space rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub(crate) const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub(crate) const fn from_ltrb(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }

    pub(crate) const fn right(self) -> i32 {
        self.x + self.width
    }

    pub(crate) const fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// Approximate equality within a pixel tolerance (accounts for apps that
    /// snap dimensions to character cells or enforce minimum widths).
    pub(crate) fn approx_eq(self, other: Self, tolerance: i32) -> bool {
        (self.x - other.x).abs() <= tolerance
            && (self.y - other.y).abs() <= tolerance
            && (self.width - other.width).abs() <= tolerance
            && (self.height - other.height).abs() <= tolerance
    }
}

/// Per-side invisible DWM frame border insets (`window_rect` vs `extended_frame_bounds`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FrameInsets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl FrameInsets {
    pub(crate) fn between(window_rect: Rect, visible_rect: Rect) -> Self {
        Self {
            left: (visible_rect.x - window_rect.x).max(0),
            top: (visible_rect.y - window_rect.y).max(0),
            right: (window_rect.right() - visible_rect.right()).max(0),
            bottom: (window_rect.bottom() - visible_rect.bottom()).max(0),
        }
    }

    /// Expands a desired visible rect so that after DWM clips invisible drop-shadow
    /// borders, the visible frame lands on `visible_target`.
    pub(crate) fn expand_for_set_window_pos(self, visible_target: Rect) -> Rect {
        Rect {
            x: visible_target.x - self.left,
            y: visible_target.y - self.top,
            width: visible_target.width + self.left + self.right,
            height: visible_target.height + self.top + self.bottom,
        }
    }
}

/// Returns true if a window covers the full monitor without standard window chrome
/// (borderless fullscreen games, F11 browsers, fullscreen video).
pub(crate) fn is_fullscreen_rect(
    window_rect: Rect,
    monitor_rect: Rect,
    has_caption: bool,
    has_thickframe: bool,
) -> bool {
    let covers_monitor = window_rect.x <= monitor_rect.x + 1
        && window_rect.y <= monitor_rect.y + 1
        && window_rect.right() >= monitor_rect.right() - 1
        && window_rect.bottom() >= monitor_rect.bottom() - 1;
    covers_monitor && (!has_caption || !has_thickframe)
}

/// Resolves repeated-press cycling for half actions (`1/2 -> 2/3 -> 1/3 -> 1/2`).
///
/// Uses `last_applied` when the window has not moved away from its last snapped
/// position so character-cell apps (Windows Terminal) and min-width apps still
/// cycle reliably even when their actual size differs from the ideal pixel target.
pub(crate) fn resolve_cycled_action(
    requested: WindowAction,
    last_applied: Option<WindowAction>,
    current_visible: Rect,
    work_area: Rect,
    tolerance: i32,
) -> WindowAction {
    if let Some(prev) = last_applied {
        match (requested, prev) {
            (WindowAction::LeftHalf, WindowAction::LeftHalf) => {
                return WindowAction::FirstTwoThirds;
            }
            (WindowAction::LeftHalf, WindowAction::FirstTwoThirds) => {
                return WindowAction::FirstThird;
            }
            (WindowAction::LeftHalf, WindowAction::FirstThird) => return WindowAction::LeftHalf,
            (WindowAction::RightHalf, WindowAction::RightHalf) => {
                return WindowAction::LastTwoThirds;
            }
            (WindowAction::RightHalf, WindowAction::LastTwoThirds) => {
                return WindowAction::LastThird;
            }
            (WindowAction::RightHalf, WindowAction::LastThird) => return WindowAction::RightHalf,
            _ => {}
        }
    }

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
pub(crate) fn compute_target_rect(action: WindowAction, current: Rect, work: Rect) -> Rect {
    let half_w = work.width / 2;
    let half_h = work.height / 2;
    let third_w = work.width / 3;
    let two_thirds_w = (work.width * 2) / 3;

    match action {
        WindowAction::LeftHalf => Rect::new(work.x, work.y, half_w, work.height),
        WindowAction::RightHalf => {
            Rect::new(work.x + half_w, work.y, work.width - half_w, work.height)
        }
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
        WindowAction::CenterThird => Rect::new(
            work.x + third_w,
            work.y,
            work.width - 2 * third_w,
            work.height,
        ),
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
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped monitor pixel coordinates fit comfortably in i32"
)]
pub(crate) fn transfer_to_monitor(current: Rect, src_work: Rect, dst_work: Rect) -> Rect {
    let rel_x = f64::from(current.x - src_work.x) / f64::from(src_work.width.max(1));
    let rel_y = f64::from(current.y - src_work.y) / f64::from(src_work.height.max(1));
    let rel_w = f64::from(current.width) / f64::from(src_work.width.max(1));
    let rel_h = f64::from(current.height) / f64::from(src_work.height.max(1));

    let w = ((rel_w * f64::from(dst_work.width)).round() as i32).clamp(200, dst_work.width);
    let h = ((rel_h * f64::from(dst_work.height)).round() as i32).clamp(150, dst_work.height);
    let x = (dst_work.x + (rel_x * f64::from(dst_work.width)).round() as i32)
        .clamp(dst_work.x, dst_work.right() - w);
    let y = (dst_work.y + (rel_y * f64::from(dst_work.height)).round() as i32)
        .clamp(dst_work.y, dst_work.bottom() - h);

    Rect::new(x, y, w, h)
}

/// Transfers a fixed-size (non-resizable) window proportionally across monitors
/// while keeping its exact pixel dimensions.
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped monitor pixel coordinates fit comfortably in i32"
)]
pub(crate) fn transfer_to_monitor_fixed_size(
    current: Rect,
    src_work: Rect,
    dst_work: Rect,
) -> Rect {
    let rel_x = f64::from(current.x - src_work.x) / f64::from(src_work.width.max(1));
    let rel_y = f64::from(current.y - src_work.y) / f64::from(src_work.height.max(1));

    let max_x = (dst_work.right() - current.width).max(dst_work.x);
    let max_y = (dst_work.bottom() - current.height).max(dst_work.y);

    let x =
        (dst_work.x + (rel_x * f64::from(dst_work.width)).round() as i32).clamp(dst_work.x, max_x);
    let y =
        (dst_work.y + (rel_y * f64::from(dst_work.height)).round() as i32).clamp(dst_work.y, max_y);

    Rect::new(x, y, current.width, current.height)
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
