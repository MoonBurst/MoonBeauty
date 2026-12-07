//! The one definition of a slanted capsule edge.
//!
//! A bar capsule, the dropdown under it and the dropdown's own rows all draw
//! the same edge. They used to derive it separately from `theme.slant_width`
//! and different heights, so on another bar height, resolution or monitor the
//! dropdown's edge drifted away from the capsule's. Everything now reads a
//! single [`SlantAngle`], and both shapes come from [`slanted_path`].

use iced::widget::canvas::{Path, Stroke};
use iced::{Color, Point, Size};

/// Horizontal run per vertical pixel along a capsule's slanted edge.
///
/// This is the angle, independent of how tall the box being drawn is: a
/// dropdown four times the height of its capsule has four times the run and so
/// keeps the same edge line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlantAngle(f32);

impl SlantAngle {
    pub fn new(slope: f32) -> Self {
        Self(slope.max(0.0))
    }

    /// The bar capsule's edge: `slant_width` px of run across the capsule's
    /// own box, which is shorter than the bar it sits in.
    pub fn for_capsules(slant_width: f32, bar_height: f32) -> Self {
        Self::new(slant_width / crate::bar::geometry::capsule_height(bar_height))
    }

    pub fn flat() -> Self {
        Self(0.0)
    }

    /// Horizontal run of this edge over a box `height` px tall.
    pub fn run(self, height: f32) -> f32 {
        self.0 * height.max(0.0)
    }

    pub fn slope(self) -> f32 {
        self.0
    }
}

/// The four corners of a slanted box.
#[derive(Clone, Copy, Debug)]
pub struct SlantCorners {
    pub top_left: Point,
    pub top_right: Point,
    pub bottom_right: Point,
    pub bottom_left: Point,
}

/// Corners of a box `w` wide from `top` to `bottom`, whose left and right edges
/// each run `left_run` / `right_run` px over that height. A positive run leans
/// the bottom edge to the right (`/`), a negative one to the left (`\`).
/// `inset` is the border half width, kept clear on every side.
pub fn slant_corners(
    w: f32,
    top: f32,
    bottom: f32,
    left_run: f32,
    right_run: f32,
    inset: f32,
) -> SlantCorners {
    let (lt, lb) = left_insets(left_run, w);
    let (rt, rb) = right_insets(right_run, w);
    SlantCorners {
        top_left: Point::new(inset + lt, top),
        top_right: Point::new(w - inset - rt, top),
        bottom_right: Point::new(w - inset - rb, bottom),
        bottom_left: Point::new(inset + lb, bottom),
    }
}

/// Closed outline of a slanted box, as drawn by a capsule or a dropdown.
pub fn slanted_path(
    w: f32,
    top: f32,
    bottom: f32,
    left_run: f32,
    right_run: f32,
    inset: f32,
) -> Path {
    let c = slant_corners(w, top, bottom, left_run, right_run, inset);
    Path::new(|b| {
        b.move_to(c.top_left);
        b.line_to(c.top_right);
        b.line_to(c.bottom_right);
        b.line_to(c.bottom_left);
        b.close();
    })
}

/// Outline plus border of a slanted box: the border is drawn as two horizontal
/// bars and two stroked diagonals so it stays crisp at any height.
pub fn draw_slanted_box(
    frame: &mut iced::widget::canvas::Frame,
    w: f32,
    top: f32,
    bottom: f32,
    left_run: f32,
    right_run: f32,
    inset: f32,
    background: Color,
    border_color: Color,
    border_width: f32,
) {
    let c = slant_corners(w, top, bottom, left_run, right_run, inset);
    if background.a > 0.0 {
        let path = slanted_path(w, top, bottom, left_run, right_run, inset);
        frame.fill(&path, background);
    }
    if border_width <= 0.0 || border_color.a <= 0.0 {
        return;
    }
    let half = border_width / 2.0;
    let top_w = (c.top_right.x - c.top_left.x).max(1.0);
    frame.fill_rectangle(
        Point::new(c.top_left.x, top),
        Size::new(top_w, border_width),
        border_color,
    );
    let bottom_w = (c.bottom_right.x - c.bottom_left.x).max(1.0);
    frame.fill_rectangle(
        Point::new(c.bottom_left.x, (bottom - border_width).max(top)),
        Size::new(bottom_w, border_width),
        border_color,
    );
    let stroke = Stroke::default()
        .with_color(border_color)
        .with_width(border_width);
    let left_edge = Path::new(|b| {
        b.move_to(Point::new(c.top_left.x, c.top_left.y));
        b.line_to(Point::new(c.bottom_left.x, c.bottom_left.y));
    });
    let right_edge = Path::new(|b| {
        b.move_to(Point::new(c.top_right.x, c.top_right.y));
        b.line_to(Point::new(c.bottom_right.x, c.bottom_right.y));
    });
    frame.stroke(&left_edge, stroke);
    frame.stroke(&right_edge, stroke);
    let _ = half;
}

/// Insets at the top and bottom of a left edge for a run: positive run means
/// the bottom of the edge sits further right, so the top has no inset.
fn left_insets(run: f32, w: f32) -> (f32, f32) {
    let r = run.clamp(-w * 0.5, w * 0.5);
    if r >= 0.0 {
        (0.0, r)
    } else {
        (-r, 0.0)
    }
}

/// Same for a right edge, measured inward from the right side: a positive run
/// (bottom further right) means the *top* carries the inset.
fn right_insets(run: f32, w: f32) -> (f32, f32) {
    let r = run.clamp(-w * 0.5, w * 0.5);
    if r >= 0.0 {
        (r, 0.0)
    } else {
        (0.0, -r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_angle_is_the_same_for_a_dropdown_of_any_height() {
        let angle = SlantAngle::for_capsules(28.0, 50.0);
        assert!((angle.run(38.0) - 28.0).abs() < 0.01);
        // A dropdown four times the capsule's height keeps the slope.
        assert!((angle.run(152.0) - 112.0).abs() < 0.01);
        assert!((angle.slope() - 28.0 / 38.0).abs() < 0.001);
    }

    #[test]
    fn positive_run_leans_right_and_negative_run_leans_left() {
        // Both edges lean the same way, like a parallelogram: / /
        let box_ = slant_corners(200.0, 0.0, 40.0, 30.0, 30.0, 0.0);
        assert_eq!(box_.top_left, Point::new(0.0, 0.0));
        assert_eq!(box_.bottom_left, Point::new(30.0, 40.0));
        assert_eq!(box_.top_right, Point::new(170.0, 0.0));
        assert_eq!(box_.bottom_right, Point::new(200.0, 40.0));
        // Mirrored: \ \
        let mirror = slant_corners(200.0, 0.0, 40.0, -30.0, -30.0, 0.0);
        assert_eq!(mirror.top_left, Point::new(30.0, 0.0));
        assert_eq!(mirror.bottom_left, Point::new(0.0, 40.0));
        assert_eq!(mirror.top_right, Point::new(200.0, 0.0));
        assert_eq!(mirror.bottom_right, Point::new(170.0, 40.0));
    }
}
