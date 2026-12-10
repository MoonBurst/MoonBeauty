//! Shared tooltip rendering primitives.

use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::{container, row};
use iced::{Color, Element, Length, Point, Rectangle, Theme};
use crate::libraries::style::{bare_input, flat_btn};

fn padded_row<'a, M: 'a>(
    inner: Element<'a, M>,
    lp: f32,
    rp: f32,
    total_w: f32,
    row_h: f32,
) -> Element<'a, M> {
    let inner_w = (total_w - lp - rp).max(10.0);

    let inner_clipped = container(inner)
        .width(Length::Fixed(inner_w))
        .height(Length::Fixed(row_h))
        .clip(true);

    row![
        iced::widget::container(iced::widget::Space::new()).width(Length::Fixed(lp)),
        inner_clipped,
        iced::widget::container(iced::widget::Space::new()).width(Length::Fixed(rp)),
    ]
    .height(Length::Fixed(row_h))
    .width(Length::Fixed(total_w))
    .into()
}

#[derive(Clone, Copy)]
pub struct SlantedRowSpec {
    pub total_h: f32,
    pub slant_h: f32,
    pub slant_right: bool,
    /// Horizontal shift of the dropdown's bottom edge, signed: the body is a
    /// parallelogram leaning at the bar module's angle.
    pub shear: f32,
    pub safe: f32,
    /// Width of the body; every row's content is laid out in this width.
    pub w_f: f32,
    /// Width of the layer surface the rows are laid out across. The body slides
    /// as it descends, so rows need the whole surface, not just the body.
    pub surface_w: f32,
    /// The body's left edge where it meets the capsule, in surface coordinates.
    pub body_left: f32,
    /// Horizontal and vertical chamfer of the body's four corners. Zero for a
    /// leaning body; non-zero for a keystone's wide, upright panel, whose rows
    /// have to stay clear of the cut corners.
    pub corner_cut: (f32, f32),
}

impl SlantedRowSpec {
    /// Insets from the surface's edges to a row's content.
    ///
    /// The body is a parallelogram: its whole width slides toward the screen
    /// middle as it descends, at the bar module's own angle. Rows slide with
    /// it rather than being trimmed on one side, so the text block leans at
    /// that same angle, keeps its full width all the way down, and mirrors
    /// correctly when the capsule is on the other half of the bar.
    pub fn row_insets(&self, y_mid: f32, row_h: f32) -> (f32, f32) {
        // A row that straddles a chamfered corner has to clear both ends of
        // it, or it pokes out of the body's cut.
        let half_row = row_h * 0.5;
        let cut = self
            .corner_inset((y_mid - half_row).max(0.0))
            .max(self.corner_inset((y_mid + half_row).min(self.total_h)));
        if cut > 0.0 {
            // A keystone's panel is upright and centred: both sides of the row
            // pull in by the same amount, so the content stays inside the cut
            // and the block stays centred.
            let lp = self.body_left + self.safe + cut;
            let rp = self.surface_w - self.w_f - self.body_left + self.safe + cut;
            return (lp.max(0.0), rp.max(0.0));
        }
        let frac = (y_mid / self.total_h.max(1.0)).clamp(0.0, 1.0);
        let shift = self.shear * frac;
        let inner = self.inner_w();
        let lp = (self.body_left + shift + self.safe)
            .clamp(0.0, (self.surface_w - inner).max(0.0));
        (lp, (self.surface_w - inner - lp).max(0.0))
    }

    /// How far inside the body's edge `y` is, because of a chamfered corner.
    fn corner_inset(&self, y: f32) -> f32 {
        let (cut_x, cut_y) = self.corner_cut;
        if cut_x <= 0.0 || cut_y <= 0.0 {
            return 0.0;
        }
        let from_top = (cut_y - y).max(0.0) * cut_x / cut_y;
        let from_bottom = (y - (self.total_h - cut_y)).max(0.0) * cut_x / cut_y;
        from_top.max(from_bottom)
    }

    /// Width of the content inside a row: the body's width, the same at every
    /// depth because the rows slide instead of shrinking.
    pub fn inner_w(&self) -> f32 {
        (self.w_f - 2.0 * self.safe).max(10.0)
    }

    pub fn row<'a, M: 'a>(
        &self,
        inner: Element<'a, M>,
        y_mid: f32,
        row_h: f32,
    ) -> Element<'a, M> {
        let (lp, rp) = self.row_insets(y_mid, row_h);
        padded_row(inner, lp, rp, self.surface_w, row_h)
    }

    pub fn push<'a, M: 'a>(
        &self,
        col: iced::widget::Column<'a, M>,
        y: &mut f32,
        inner: Element<'a, M>,
        row_h: f32,
        gap: f32,
    ) -> iced::widget::Column<'a, M> {
        let out = col.push(self.row(inner, *y + row_h * 0.5, row_h));
        *y += row_h + gap;
        out
    }
}

pub struct KillButtonShape {
    pub w: f32,
    pub h: f32,
    pub slant: f32,
    /// Lean of the tooltip body this button sits in: true when the body leans
    /// right, so the button's bottom edge sits further right than its top.
    pub slant_right: bool,
    pub background: Color,
    pub border_color: Color,
    pub border_width: f32,
    pub x_color: Color,
}

/// Corners of the kill button's parallelogram, clockwise from top-left. The
/// button leans with the tooltip body so a row on either side of the bar reads
/// as one slanted surface.
fn kill_button_corners(w: f32, h: f32, slant: f32, half: f32, slant_right: bool) -> [Point; 4] {
    if slant_right {
        [
            Point::new(half, half),
            Point::new(w - slant - half, half),
            Point::new(w - half, h - half),
            Point::new(slant + half, h - half),
        ]
    } else {
        [
            Point::new(slant + half, half),
            Point::new(w - half, half),
            Point::new(w - slant - half, h - half),
            Point::new(half, h - half),
        ]
    }
}

impl<Message> canvas::Program<Message> for KillButtonShape {
    type State = ();
    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let half = self.border_width / 2.0;
        let w = self.w;
        let h = self.h;
        let sl = self.slant;

        let [tl_p, tr_p, br_p, bl_p] =
            kill_button_corners(w, h, sl, half, self.slant_right);
        let path = Path::new(|b| {
            b.move_to(tl_p);
            b.line_to(tr_p);
            b.line_to(br_p);
            b.line_to(bl_p);
            b.close();
        });

        if self.background.a > 0.0 {
            frame.fill(&path, self.background);
        }
        if self.border_width > 0.0 && self.border_color.a > 0.0 {
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(self.border_color)
                    .with_width(self.border_width),
            );
        }

        let cx = w / 2.0;
        let cy = h / 2.0;
        let r_x = (w * 0.26).max(3.0);
        let r_y = (h * 0.26).max(3.0);
        let stroke_w = (h * 0.09).max(1.5);

        let inner_h = (h - 2.0 * half).max(1.0);
        let sl_sign = if self.slant_right { -1.0 } else { 1.0 };
        let delta = sl_sign * sl * r_y / inner_h;

        let tl = Point::new(cx - r_x + delta, cy - r_y);
        let tr = Point::new(cx + r_x + delta, cy - r_y);
        let bl = Point::new(cx - r_x - delta, cy + r_y);
        let br = Point::new(cx + r_x - delta, cy + r_y);

        let x_stroke = Stroke::default()
            .with_color(self.x_color)
            .with_width(stroke_w)
            .with_line_cap(canvas::LineCap::Round);
        let diag_a = Path::new(|b| {
            b.move_to(tl);
            b.line_to(br);
        });
        let diag_b = Path::new(|b| {
            b.move_to(bl);
            b.line_to(tr);
        });
        frame.stroke(&diag_a, x_stroke);
        frame.stroke(&diag_b, x_stroke);

        vec![frame.into_geometry()]
    }
}

/// A bar module's box, in the dropdown surface's own pixels.
///
/// An open dropdown's surface spans the bar row over every module its body
/// reaches, so presses there would otherwise be swallowed by the surface
/// instead of reaching the bar. Each hit is a module under the strip.
#[derive(Debug, Clone)]
pub struct BarHit {
    pub left: f32,
    pub right: f32,
    pub id: String,
}

/// Outline a dropdown body draws under its capsule.
///
/// The bar can draw a capsule as a slant, a hexagon, a rounded pill or a flat
/// box. A body that always drew the slanted parallelogram read as a different
/// control whenever the capsule was not slanted, so the dropdown follows the
/// module's own shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooltipShape {
    /// Leaning body that continues a slanted capsule's own edge.
    Slant,
    /// Centred, upright panel with chamfered corners (a slant keystone).
    Keystone,
    /// Centred rounded-rectangle bubble under a rounded capsule.
    Rounded { radius: u16 },
    /// Centred rectangle under a flat capsule.
    Flat,
    /// Centred hexagon panel under a hexagon capsule.
    Hexagon { cut: u16 },
}

impl TooltipShape {
    /// Whether the panel hangs centred under the capsule rather than growing
    /// out of one of its edges.
    pub fn centered(self) -> bool {
        !matches!(self, TooltipShape::Slant)
    }

    /// Whether the body is drawn as a continuation of the capsule's outline.
    pub fn is_slant(self) -> bool {
        matches!(self, TooltipShape::Slant | TooltipShape::Keystone)
    }
}

#[derive(Debug, Clone)]
pub struct InBarTooltipConfig {
    pub id: String,
    pub w: u32,
    pub h: u32,
    pub cx: i32,
    pub sw: u32,
    pub cap_w: f32,
    pub grow_right: bool,
    pub slant_l: crate::libraries::style::shape_box::SlantSide,
    pub slant_r: crate::libraries::style::shape_box::SlantSide,
    pub shape: TooltipShape,
    pub drop_ms: f32,
    pub expand_ms: f32,
    /// Hold between the drop and the widening phase (settings).
    pub pause_ms: f32,
    /// Bar modules the surface covers, sorted left to right.
    pub bar_hits: Vec<BarHit>,
    /// Height of the capsule's box; the body starts exactly here.
    pub cap_h: f32,
    /// Width of the layer surface: the capsule plus the widest body.
    pub surface_w: f32,
}

/// Place the dropdown's surface so the capsule it draws sits exactly where the
/// bar draws that capsule: same top (the bar's row padding) and same left/right
/// corner. The surface is wide enough for the widest body, which grows toward
/// the screen middle, so a capsule on the left half grows right and one on the
/// right half grows left.
pub fn layer_anchor_and_margin_for(
    _s: &crate::libraries::config::ShellSettings,
    cap_w: f32,
    cx: i32,
    sw: i32,
    grow_right: bool,
    surface_w: f32,
    centered: bool,
) -> (iced_layershell::reexport::Anchor, (i32, i32, i32, i32)) {
    use iced_layershell::reexport::Anchor;

    let margin_top = crate::bar::geometry::capsule_box_top().max(0.0) as i32;
    let cap_left = cx - (cap_w / 2.0) as i32;

    if centered {
        // A centred panel is drawn under the capsule whatever its width. Clamp
        // the surface to the output so a dropdown on the last module does not
        // hang off the screen edge.
        let left = (cx - (surface_w / 2.0) as i32).clamp(0, (sw - surface_w as i32).max(0));
        (Anchor::Top | Anchor::Left, (margin_top, 0, 0, left))
    } else if grow_right {
        (
            Anchor::Top | Anchor::Left,
            (margin_top, 0, 0, cap_left.max(0)),
        )
    } else {
        (
            Anchor::Top | Anchor::Right,
            (margin_top, (sw - cap_left - cap_w as i32).max(0), 0, 0),
        )
    }
}

pub fn truncate_proc_name(name: &str) -> String {
    let max = 22;
    if name.chars().count() > max {
        let mut s: String = name.chars().take(max - 3).collect();
        s.push_str("...");
        s
    } else {
        name.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn proc_kill_row<'a, M: Clone + 'a>(
    name: String,
    metric_str: String,
    metric_w: f32,
    on_kill: M,
    t: &crate::libraries::config::theme::ShellTheme,
    font_size: u16,
    alpha: f32,
    row_w: f32,
    row_h: f32,
    slant_right: bool,
    tooltip_slope: f32,
) -> Element<'a, M> {
    let apply = |c: Color| Color {
        a: c.a * alpha,
        ..c
    };
    let muted = apply(t.muted);
    let danger = apply(t.danger);
    let text_col = apply(t.text);
    let surface_alt = apply(t.surface_alt);

    let kill_w = 32.0;
    let kill_h = 24.0;
    let kill_border = t.control_border_width;
    let half_k = kill_border * 0.5;
    let x_slant = tooltip_slope * (kill_h - 2.0 * half_k);

    let kill_shape = KillButtonShape {
        w: kill_w,
        h: kill_h,
        slant: x_slant,
        slant_right,
        background: surface_alt,
        border_color: danger,
        border_width: kill_border,
        x_color: danger,
    };

    let kill_canvas: Element<'a, M> = canvas::Canvas::new(kill_shape)
        .width(Length::Fixed(kill_w))
        .height(Length::Fixed(kill_h))
        .into();

    let kill_btn = iced::widget::button(kill_canvas)
        .on_press(on_kill)
        .padding(0)
        .width(Length::Fixed(kill_w))
        .height(Length::Fixed(row_h))
        .style(flat_btn);

    let name_clip = container(
        iced::widget::text(name)
            .size((font_size.saturating_sub(4).max(9)) as f32)
            .color(text_col)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Length::Fill)
    .height(Length::Fixed(row_h))
    .align_y(iced::Alignment::Center)
    .clip(true);

    let metric_container = container(
        iced::widget::text(metric_str)
            .size((font_size.saturating_sub(4).max(9)) as f32)
            .color(muted)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Length::Fixed(metric_w))
    .height(Length::Fixed(row_h))
    .align_y(iced::Alignment::Center)
    .padding([0.0, 6.0])
    .clip(true);

    row![name_clip, metric_container, kill_btn]
        .spacing(8.0)
        .align_y(iced::Alignment::Center)
        .width(Length::Fixed(row_w))
        .into()
}

#[allow(clippy::too_many_arguments)]
pub fn slanted_search_bar<'a, M: Clone + 'static>(
    query: &str,
    on_input: fn(String) -> M,
    t: &crate::libraries::config::theme::ShellTheme,
    control_border_width: f32,
    alpha: f32,
    y: f32,
    spec: SlantedRowSpec,
    fs: u16,
    tooltip_slope: f32,
    gap: f32,
    frame_ms: u64,
) -> (Element<'a, M>, f32) {
    let search_h = 40.0;
    let y_mid_search = y + search_h * 0.5;
    let search_w = spec.inner_w().max(100.0);
    let half_s = control_border_width * 0.5;
    let search_slant = tooltip_slope * (search_h - 2.0 * half_s);

    let search_bg = crate::overlays::tooltip_engine::ParallelogramBg {
        w: search_w,
        h: search_h,
        angle: crate::libraries::style::SlantAngle::new(tooltip_slope),
        slant_right: spec.slant_right,
        background: Color {
            a: t.surface_alt.a * alpha,
            ..t.surface_alt
        },
        border_color: Color {
            a: t.text.a * alpha,
            ..t.text
        },
        border_width: control_border_width,
        frame: frame_ms,
    };

    let input_text_col = Color { a: 1.0, ..t.text };
    let input_muted = Color { a: 1.0, ..t.muted };
    let selection_col = Color { a: 1.0, ..t.focus };

    let search_input = iced::widget::text_input("Search programs...", query)
        .on_input(on_input)
        .padding(iced::Padding {
            top: 8.0,
            bottom: 8.0,
            left: search_slant + 8.0,
            right: search_slant + 8.0,
        })
        .size(fs as f32)
        .width(Length::Fill)
        .style(bare_input(input_muted, input_text_col, selection_col));

    let search_layer: Element<'a, M> = iced::widget::Stack::new()
        .push(search_bg.view())
        .push(
            container(search_input)
                .width(Length::Fixed(search_w))
                .height(Length::Fixed(search_h))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(Length::Fixed(search_w))
        .height(Length::Fixed(search_h))
        .into();

    let row_el = spec.row(search_layer, y_mid_search, search_h);

    (row_el, y + search_h + gap)
}

#[cfg(test)]
mod tests {
    use super::{kill_button_corners, SlantedRowSpec};

    #[test]
    fn kill_button_leans_with_the_tooltip_body() {
        // Leaning right: the bottom edge is shifted right of the top edge.
        let right = kill_button_corners(40.0, 24.0, 8.0, 2.0, true);
        assert!(right[3].x > right[0].x + 1.0);
        assert!(right[2].x > right[1].x + 1.0);

        // Leaning left: mirrored, so right-side tooltips point the other way.
        let left = kill_button_corners(40.0, 24.0, 8.0, 2.0, false);
        assert!(left[3].x < left[0].x - 1.0);
        assert!(left[2].x < left[1].x - 1.0);
    }

    #[test]
    fn rows_slide_along_the_slant_at_constant_width() {
        let spec = SlantedRowSpec {
            total_h: 320.0,
            slant_h: 80.0,
            slant_right: false,
            shear: -80.0,
            safe: 16.0,
            w_f: 540.0,
            surface_w: 620.0,
            body_left: 80.0,
            corner_cut: (0.0, 0.0),
        };
        // A body leaning left slides its rows left as they sit lower: the
        // content keeps the body's width at every depth and moves as a block.
        assert!((spec.inner_w() - 508.0).abs() < 0.01);
        let (lp_top, rp_top) = spec.row_insets(0.0, 30.0);
        assert!((lp_top - 96.0).abs() < 0.01);
        assert!((rp_top - 16.0).abs() < 0.01);
        let (lp_mid, rp_mid) = spec.row_insets(160.0, 30.0);
        assert!((lp_mid - 56.0).abs() < 0.01);
        assert!((rp_mid - 56.0).abs() < 0.01);
        let (lp_bot, rp_bot) = spec.row_insets(320.0, 30.0);
        assert!((lp_bot - 16.0).abs() < 0.01);
        assert!((rp_bot - 96.0).abs() < 0.01);
        // Every row keeps the same content width.
        for y in [0.0, 80.0, 160.0, 240.0, 320.0] {
            let (l, r) = spec.row_insets(y, 30.0);
            assert!((620.0 - l - r - 508.0).abs() < 0.01);
        }
    }

    #[test]
    fn keystone_rows_are_centred_and_clear_the_cut_corners() {
        let spec = SlantedRowSpec {
            total_h: 320.0,
            slant_h: 0.0,
            slant_right: false,
            shear: 0.0,
            safe: 16.0,
            w_f: 540.0,
            surface_w: 540.0,
            body_left: 0.0,
            corner_cut: (28.0, 38.0),
        };
        // Middle of the panel: symmetric, body width only.
        assert_eq!(spec.row_insets(160.0, 30.0), (16.0, 16.0));
        // First and last rows pull in from both chamfered corners by the same
        // amount, so the text block stays centred.
        let (lp_top, rp_top) = spec.row_insets(15.0, 30.0);
        assert!((lp_top - rp_top).abs() < 0.01);
        assert!((lp_top - 16.0 - 28.0).abs() < 0.01);
        let (lp_bot, rp_bot) = spec.row_insets(305.0, 30.0);
        assert!((lp_bot - 16.0 - 28.0).abs() < 0.01);
        assert!((rp_bot - 16.0 - 28.0).abs() < 0.01);
    }
}

