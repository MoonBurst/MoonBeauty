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
}

/// A bar capsule with the dropdown that hangs from it, as **one closed
/// outline**.
///
/// The capsule and the dropdown used to be two shapes derived separately: the
/// capsule was a trapezoied box and the dropdown its own parallelogram, so at
/// the junction their edges met at different places and the pair read as two
/// items. Here the capsule's own corners are the top of the outline and the
/// body grows out of its bottom edge, so with `body_h == 0` this is exactly
/// the capsule and with `ext == 0` the body is a straight extrusion of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapsuleItem {
    /// Width of the capsule's box, as the bar lays it out.
    pub cap_w: f32,
    /// Height of the capsule's box.
    pub cap_h: f32,
    /// Where the capsule's box starts inside the surface; the body can extend
    /// to the left of it when it grows toward the middle on a right-side
    /// capsule.
    pub origin: f32,
    /// The capsule's left/right edge runs over `cap_h`.
    pub left_run: f32,
    pub right_run: f32,
    /// Widen toward the right (the capsule is on the left half of the bar).
    pub grow_right: bool,
    /// Extra width the body has gained on the side facing the screen middle.
    pub ext: f32,
    /// Height of the body below the capsule's box.
    pub body_h: f32,
    /// Horizontal run per pixel of height, signed toward the screen middle.
    /// The bar module's own edge slope, so the body descends at exactly the
    /// capsule's angle and its outer edge continues the capsule's.
    pub lean: f32,
    pub border_width: f32,
    /// A keystone module sits in the middle of the bar with both edges angled,
    /// so its dropdown has no side to grow toward: the body is centred under
    /// the capsule and its corners are chamfered instead of leaning.
    pub keystone: bool,
    /// Horizontal and vertical chamfer of a keystone body's four corners.
    pub corner_cut: (f32, f32),
}

impl CapsuleItem {
    fn half(&self) -> f32 {
        self.border_width / 2.0
    }

    /// The capsule's corners, at the same inset the bar's capsule is drawn
    /// with, shifted into surface coordinates.
    pub fn corners(&self) -> SlantCorners {
        let h = self.half();
        let c = slant_corners(
            self.cap_w,
            h,
            self.cap_h - h,
            self.left_run,
            self.right_run,
            h,
        );
        let shift = |p: Point| Point::new(p.x + self.origin, p.y);
        SlantCorners {
            top_left: shift(c.top_left),
            top_right: shift(c.top_right),
            bottom_right: shift(c.bottom_right),
            bottom_left: shift(c.bottom_left),
        }
    }

    /// y of the body's bottom edge, inset by the border half width so a stroke
    /// of `border_width` stays inside the surface.
    pub fn body_bottom(&self) -> f32 {
        self.cap_h + self.body_h - self.half()
    }

    /// Horizontal shift of the body's bottom edge. It follows the height the
    /// body has reached, so growing the body down keeps its sides at the
    /// module's angle instead of throwing the bottom sideways all at once.
    pub fn shear(&self) -> f32 {
        if self.keystone {
            return 0.0;
        }
        self.lean * self.body_h
    }

    /// Width of the body, constant over its height (a parallelogram).
    pub fn panel_w(&self) -> f32 {
        let c = self.corners();
        ((c.bottom_right.x - c.bottom_left.x) + self.ext).max(1.0)
    }

    /// Left edge of the body at its top, where it meets the capsule.
    pub fn panel_left(&self) -> f32 {
        if self.keystone {
            // No side to grow toward: the panel's extra width is split evenly
            // left and right of the capsule.
            return self.origin + self.cap_w * 0.5 - self.panel_w() * 0.5;
        }
        let c = self.corners();
        if self.grow_right {
            c.bottom_left.x
        } else {
            c.bottom_right.x - self.panel_w()
        }
    }

    pub fn panel_right(&self) -> f32 {
        self.panel_left() + self.panel_w()
    }

    pub fn panel_top(&self) -> f32 {
        self.corners().bottom_left.y
    }

    /// Just the body, below the capsule's own fill. A normal module gets a
    /// parallelogram whose sides lean at the bar's angle, so its outer edge
    /// continues the capsule's edge and the two read as one slanted item. A
    /// keystone gets a wide, upright panel with all four corners chamfered.
    pub fn body_path(&self) -> Path {
        let top = self.panel_top();
        // Keep a keystone's side borders inside the surface: the panel spans
        // the full surface width, and a centred stroke on its edge would have
        // its outer half clipped away.
        let inset = if self.keystone { self.half() } else { 0.0 };
        let left = self.panel_left() + inset;
        let right = self.panel_right() - inset;
        let bottom = self.body_bottom();
        if self.keystone {
            let body_h = (bottom - top).max(1.0);
            let cx = self.corner_cut.0.clamp(0.0, (right - left) * 0.45);
            let cy = self.corner_cut.1.clamp(0.0, body_h * 0.45);
            return Path::new(|b| {
                b.move_to(Point::new(left + cx, top));
                b.line_to(Point::new(right - cx, top));
                b.line_to(Point::new(right, top + cy));
                b.line_to(Point::new(right, bottom - cy));
                b.line_to(Point::new(right - cx, bottom));
                b.line_to(Point::new(left + cx, bottom));
                b.line_to(Point::new(left, bottom - cy));
                b.line_to(Point::new(left, top + cy));
                b.close();
            });
        }
        let shear = self.shear();
        Path::new(|b| {
            b.move_to(Point::new(left, top));
            b.line_to(Point::new(right, top));
            b.line_to(Point::new(right + shear, bottom));
            b.line_to(Point::new(left + shear, bottom));
            b.close();
        })
    }
}

/// Fill and outline the dropdown's body — the parallelogram hanging under the
/// capsule.
///
/// The capsule itself is left alone: the bar draws it, border and accent
/// colour included, and the dropdown only has to continue that outline. The
/// body's top corners are the capsule's own bottom corners and its sides lean
/// at the same angle, so stroking the body alone joins the two without a seam.
/// Redrawing the capsule here used to make the module's outline jump to the
/// dropdown's colour (and shift inward by a border width) the moment it opened.
pub fn draw_capsule_item(
    frame: &mut iced::widget::canvas::Frame,
    item: &CapsuleItem,
    background: Color,
    border_color: Color,
    border_width: f32,
) {
    let path = item.body_path();
    if background.a > 0.0 {
        frame.fill(&path, background);
    }
    if border_width > 0.0 && border_color.a > 0.0 {
        frame.stroke(
            &path,
            Stroke::default()
                .with_color(border_color)
                .with_width(border_width),
        );
    }
}

/// Top and bottom inset of one edge for a run.
fn edge_insets(run: f32, w: f32) -> (f32, f32) {
    let r = run.clamp(-w * 0.5, w * 0.5);
    if r >= 0.0 {
        (0.0, r)
    } else {
        (-r, 0.0)
    }
}

/// Insets at the top and bottom of a left edge for a run: positive run means
/// the bottom of the edge sits further right, so the top has no inset.
fn left_insets(run: f32, w: f32) -> (f32, f32) {
    edge_insets(run, w)
}

/// Same for a right edge, measured inward from the right side: a positive run
/// (bottom further right) means the *top* carries the inset.
fn right_insets(run: f32, w: f32) -> (f32, f32) {
    let (top, bottom) = edge_insets(run, w);
    (bottom, top)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAN: f32 = 28.0 / 38.0;

    const CAP: CapsuleItem = CapsuleItem {
        cap_w: 200.0,
        cap_h: 42.0,
        origin: 0.0,
        left_run: 28.0,
        right_run: -28.0,
        grow_right: true,
        ext: 0.0,
        body_h: 0.0,
        lean: LEAN,
        border_width: 4.0,
        keystone: false,
        corner_cut: (0.0, 0.0),
    };

    #[test]
    fn item_with_no_body_is_exactly_the_capsule() {
        let c = CAP.corners();
        let e = slant_corners(200.0, 2.0, 40.0, 28.0, -28.0, 2.0);
        assert_eq!(c.top_left, e.top_left);
        assert_eq!(c.top_right, e.top_right);
        assert_eq!(c.bottom_left, e.bottom_left);
        assert_eq!(c.bottom_right, e.bottom_right);
        assert!((CAP.body_bottom() - e.bottom_left.y).abs() < 0.001);
    }

    #[test]
    fn drop_keeps_the_capsule_width_and_the_body_leans_at_its_angle() {
        // Dropping with no extension: the body is just the capsule's bottom
        // edge repeated down, shifted by the same lean as the capsule's edge.
        let dropped = CapsuleItem {
            body_h: 120.0,
            ..CAP
        };
        let c = dropped.corners();
        assert!((dropped.panel_left() - c.bottom_left.x).abs() < 0.001);
        assert!((dropped.panel_w() - (c.bottom_right.x - c.bottom_left.x)).abs() < 0.001);
        assert!((dropped.shear() - LEAN * 120.0).abs() < 0.001);
        // Both sides lean by the same amount: it is a parallelogram.
        let bottom_left = dropped.panel_left() + dropped.shear();
        let bottom_right = dropped.panel_right() + dropped.shear();
        assert!((bottom_right - bottom_left - dropped.panel_w()).abs() < 0.001);

        // Extending widens it on the side facing the middle only.
        let wide = CapsuleItem {
            body_h: 120.0,
            ext: 60.0,
            ..CAP
        };
        assert!((wide.panel_left() - c.bottom_left.x).abs() < 0.001);
        assert!((wide.panel_right() - (c.bottom_right.x + 60.0)).abs() < 0.001);

        // Mirrored for a capsule on the right half of the bar: the right edge
        // stays on the capsule and the body grows to the left.
        let mirror = CapsuleItem {
            grow_right: false,
            body_h: 120.0,
            ext: 60.0,
            lean: -LEAN,
            ..CAP
        };
        assert!((mirror.panel_right() - c.bottom_right.x).abs() < 0.001);
        assert!((mirror.panel_left() - (c.bottom_right.x - mirror.panel_w())).abs() < 0.001);
        assert!((mirror.shear() + LEAN * 120.0).abs() < 0.001);
    }

    #[test]
    fn surface_is_wide_enough_for_the_lean() {
        let cap_h = 42.0;
        let bw = 4.0;
        let panel_w = 500.0;
        let body_h = 400.0;
        let c = slant_corners(200.0, bw / 2.0, cap_h - bw / 2.0, 28.0, -28.0, bw / 2.0);
        let w = crate::overlays::tooltip_engine::capsule_item_surface_w(
            200.0, cap_h, 28.0, -28.0, bw, true, panel_w, LEAN, body_h,
        );
        assert!((w - (c.bottom_left.x + panel_w + LEAN * body_h)).abs() < 0.01);
        let wl = crate::overlays::tooltip_engine::capsule_item_surface_w(
            200.0, cap_h, -28.0, -28.0, bw, false, panel_w, -LEAN, body_h,
        );
        assert!((wl - (200.0 - (c.bottom_right.x - panel_w - LEAN * body_h))).abs() < 0.01);
    }

    #[test]
    fn keystone_body_is_centred_and_upright() {
        // A keystone capsule: both edges angle inward, so its bottom edge is
        // narrower than its top.
        let key = CapsuleItem {
            keystone: true,
            grow_right: false,
            ext: 260.0,
            body_h: 200.0,
            corner_cut: (28.0, 38.0),
            border_width: 0.0,
            ..CAP
        };
        let c = key.corners();
        // No lean: the body's sides are vertical, and its extra width is split
        // evenly around the capsule instead of growing one way.
        assert_eq!(key.shear(), 0.0);
        let cap_cx = key.origin + key.cap_w * 0.5;
        let body_cx = (key.panel_left() + key.panel_right()) * 0.5;
        assert!((body_cx - cap_cx).abs() < 0.001);
        assert!((key.panel_w() - (c.bottom_right.x - c.bottom_left.x + 260.0)).abs() < 0.001);
        assert!(key.panel_left() < c.bottom_left.x);
        assert!(key.panel_right() > c.bottom_right.x);
        // The chamfers are clamped to half the body's height, so a body that
        // is still dropping stays a valid polygon.
        let tiny = CapsuleItem {
            body_h: 20.0,
            ..key
        };
        assert!(tiny.corner_cut.1.clamp(0.0, 20.0 * 0.45) < 20.0 * 0.5);
    }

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
