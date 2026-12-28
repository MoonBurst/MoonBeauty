//! Shared tooltip rendering primitives.

use crate::libraries::style::{
    bare_input, flat_btn, inset_y, ShapeBox, ShapeType, SlantAngle, SlantSide, TextExt,
};
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::{container, row};
use iced::{Color, Element, Length, Point, Rectangle, Theme};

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

/// Fixed-size, clipped card that holds the rows of a bar tooltip.
pub fn tooltip_card<'a, M: 'a>(
    col: iced::widget::Column<'a, M>,
    width: f32,
    height: f32,
    vpad: f32,
) -> Element<'a, M> {
    container(col)
        .padding(inset_y(vpad))
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .clip(true)
        .into()
}

/// A dropdown's header row: one bold title on the left and, where the
/// dropdown offers one, its own control on the right. Every bar dropdown tops
/// its body with this row, so the headers look like one set.
pub fn header_row<'a, M: 'a>(
    label: impl Into<String>,
    color: Color,
    fs: u16,
    trailing: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let mut header = iced::widget::row![
        iced::widget::text(label.into())
            .size((fs.max(12)) as f32)
            .bold()
            .color(color)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::space::horizontal(),
    ]
    .align_y(iced::Alignment::Center)
    .width(Length::Fill);
    if let Some(trailing) = trailing {
        header = header.push(trailing);
    }
    header.into()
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
        let lp = (self.body_left + shift + self.safe).clamp(0.0, (self.surface_w - inner).max(0.0));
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

    /// Slope of the body's own edge: how far it leans across one pixel of
    /// height. A box that sits in the body leans by the same amount, so it
    /// stays parallel to the border around it.
    pub fn edge_slope(&self, border_width: f32) -> f32 {
        self.slant_h / (self.total_h - border_width).max(1.0)
    }

    pub fn row<'a, M: 'a>(&self, inner: Element<'a, M>, y_mid: f32, row_h: f32) -> Element<'a, M> {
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

/// A scrollbar drawn along a dropdown body's slanted right edge.
///
/// The scrollable itself hides its built-in bar. This canvas draws a slim rail
/// that follows the body's lean and a solid thumb at the current scroll
/// offset, and turns a press or drag on the rail into a scroll fraction.
pub struct DiagonalScrollbar<M> {
    pub y_top: f32,
    pub list_h: f32,
    pub content_h: f32,
    pub scroll_y: f32,
    pub total_h: f32,
    pub surface_w: f32,
    /// Left edge of the body where it meets the capsule, in surface coords.
    pub body_left: f32,
    pub body_w: f32,
    /// Signed slide of the body's sides over the full height: positive when
    /// the body leans right, negative when it leans left.
    pub shear: f32,
    pub half_tt: f32,
    pub rail_color: Color,
    pub thumb_color: Color,
    pub on_fraction: fn(f32) -> M,
    pub on_release: fn() -> M,
}

impl<M> DiagonalScrollbar<M> {
    /// Centre of the rail at a local y. The rail sits on the body's right
    /// edge, which slides with the body's lean, so it must move the same way
    /// the edge does (and it lives in surface coordinates because the edge
    /// travels outside the body's top-row width).
    fn track_cx(&self, local_y: f32) -> f32 {
        let global_y = self.y_top + local_y;
        let frac = (global_y / self.total_h.max(1.0)).clamp(0.0, 1.0);
        let border_x = self.body_left + self.body_w + self.shear * frac - self.half_tt;
        (border_x - 8.0).clamp(6.0, (self.surface_w - 6.0).max(6.0))
    }
}

impl<M: 'static> iced::widget::canvas::Program<M> for DiagonalScrollbar<M> {
    type State = bool;

    fn update(
        &self,
        dragging: &mut Self::State,
        event: &iced::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Option<iced::widget::Action<M>> {
        use iced::mouse;
        if self.content_h <= self.list_h + 1.0 {
            *dragging = false;
            return None;
        }
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pt) = cursor.position_in(bounds) {
                    if (pt.x - self.track_cx(pt.y)).abs() <= 10.0 {
                        *dragging = true;
                        let frac = (pt.y / bounds.height.max(1.0)).clamp(0.0, 1.0);
                        return Some(iced::widget::Action::publish((self.on_fraction)(frac)));
                    }
                }
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if *dragging => {
                if let Some(pt) = cursor.position() {
                    let frac = ((pt.y - bounds.y) / bounds.height.max(1.0)).clamp(0.0, 1.0);
                    return Some(iced::widget::Action::publish((self.on_fraction)(frac)));
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if *dragging => {
                *dragging = false;
                return Some(iced::widget::Action::publish((self.on_release)()));
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if self.content_h <= self.list_h + 1.0 {
            return vec![frame.into_geometry()];
        }
        let h = bounds.height.max(1.0);
        if !h.is_finite() || h <= 8.0 {
            return vec![frame.into_geometry()];
        }

        let rail_hw = 1.5;
        let (rx0, rx1) = (self.track_cx(2.0), self.track_cx(h - 2.0));
        let rail_path = Path::new(|b| {
            b.move_to(Point::new(rx0 - rail_hw, 2.0));
            b.line_to(Point::new(rx0 + rail_hw, 2.0));
            b.line_to(Point::new(rx1 + rail_hw, h - 2.0));
            b.line_to(Point::new(rx1 - rail_hw, h - 2.0));
            b.close();
        });
        frame.fill(&rail_path, self.rail_color);

        let track_span = (h - 4.0).max(1.0);
        let min_thumb = 24.0_f32.min(track_span);
        let thumb_h = ((self.list_h / self.content_h) * track_span).clamp(min_thumb, track_span);
        let max_scroll = (self.content_h - self.list_h).max(1.0);
        let scroll_frac = (self.scroll_y / max_scroll).clamp(0.0, 1.0);
        let ty0 = 2.0 + scroll_frac * (track_span - thumb_h);
        let ty1 = ty0 + thumb_h;
        let (tx0, tx1) = (self.track_cx(ty0), self.track_cx(ty1));
        let thumb_hw = 2.5;
        let thumb_path = Path::new(|b| {
            b.move_to(Point::new(tx0 - thumb_hw, ty0));
            b.line_to(Point::new(tx0 + thumb_hw, ty0));
            b.line_to(Point::new(tx1 + thumb_hw, ty1));
            b.line_to(Point::new(tx1 - thumb_hw, ty1));
            b.close();
        });
        frame.fill(&thumb_path, self.thumb_color);

        vec![frame.into_geometry()]
    }
}

pub struct KillButtonShape {
    pub w: f32,
    pub h: f32,
    pub slant: f32,
    /// Lean of the tooltip body this button sits in: true when the body leans
    /// right, so the button's bottom edge sits further right than its top.
    pub slant_right: bool,
    pub x_color: Color,
}

/// Horizontal shift of the kill button's cross: it leans the same way as the
/// module's own edge, so the glyph sits square in a slanted box.
fn cross_lean(h: f32, slant: f32, slant_right: bool) -> f32 {
    let r_y = (h * 0.26).max(3.0);
    let sign = if slant_right { -1.0 } else { 1.0 };
    sign * slant * r_y / h.max(1.0)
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
        let w = self.w;
        let h = self.h;
        let sl = self.slant;

        // Only the cross is drawn here: the box behind it is the module's own
        // shape, so the button matches the capsule it belongs to.
        let cx = w / 2.0;
        let cy = h / 2.0;
        let r_x = (w * 0.26).max(3.0);
        let r_y = (h * 0.26).max(3.0);
        let stroke_w = (h * 0.09).max(1.5);

        let delta = cross_lean(h, sl, self.slant_right);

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
/// How the boxes inside a dropdown are drawn.
///
/// The bar capsule, the body under it and the boxes inside that body all read
/// one shape, so a rounded module gets rounded bubbles and a slanted one
/// slanted bubbles, instead of each module picking its own corners.
#[derive(Clone, Copy, Debug)]
pub struct BubbleStyle {
    pub shape: ShapeType,
    /// Lean of a slanted shape, so an inner box edges over at the same angle as
    /// the capsule and the body under it.
    pub angle: Option<SlantAngle>,
    pub border_width: f32,
}

impl BubbleStyle {
    pub fn new(shape: ShapeType, angle: Option<SlantAngle>, border_width: f32) -> Self {
        Self {
            shape,
            angle,
            border_width,
        }
    }

    /// The module's inner boxes in its own shape: a bar capsule's slanted box,
    /// a pill's rounded one, a hexagon's chamfered one.
    pub fn of_module(
        shape: TooltipShape,
        slant_l: SlantSide,
        slant_r: SlantSide,
        lean: f32,
        border_width: f32,
        corner_cut: f32,
        overlay_angle: f32,
    ) -> Self {
        match shape {
            TooltipShape::Slant => Self::new(
                ShapeType::Slant {
                    left: slant_l,
                    right: slant_r,
                },
                Some(SlantAngle::new(lean.abs())),
                border_width,
            ),
            // A keystone's body is upright with chamfered corners, so its
            // inner boxes use the same chamfer angle as the panel.
            TooltipShape::Keystone => Self::new(
                ShapeType::AngledHexagon {
                    cut: corner_cut.max(4.0),
                    angle_deg: overlay_angle,
                },
                None,
                border_width,
            ),
            TooltipShape::Rounded { radius } => {
                Self::new(ShapeType::Rounded(radius), None, border_width)
            }
            TooltipShape::Hexagon { cut, angle_deg } => Self::new(
                ShapeType::AngledHexagon {
                    cut: cut as f32,
                    angle_deg: angle_deg as f32,
                },
                None,
                border_width,
            ),
            TooltipShape::Flat => Self::new(ShapeType::Flat, None, border_width),
        }
    }

    /// The shape a box `h` tall is drawn with: a rounded or chamfered corner
    /// shrinks so a small bubble keeps its outline instead of turning into a
    /// square.
    pub fn for_height(&self, h: f32) -> ShapeType {
        match self.shape {
            ShapeType::Rounded(r) => ShapeType::Rounded(((r as f32).min(h * 0.5)) as u16),
            ShapeType::Hexagon { cut } => ShapeType::Hexagon {
                cut: ((cut as f32).min(h * 0.45)) as u16,
            },
            ShapeType::AngledHexagon { cut, angle_deg } => ShapeType::AngledHexagon {
                cut: cut.min(h * 0.45),
                angle_deg,
            },
            other => other,
        }
    }

    /// Horizontal room a box `h` tall loses on each side to its slant or
    /// chamfered corners.
    pub fn pad(&self, h: f32) -> f32 {
        if let Some(a) = self.angle {
            return a.run((h - self.border_width).max(1.0));
        }
        match self.shape {
            ShapeType::Hexagon { cut } => (cut as f32).min(h * 0.45),
            ShapeType::AngledHexagon { cut, angle_deg } => {
                let cut = cut.min(h * 0.45);
                cut * angle_deg.to_radians().cos() * std::f32::consts::SQRT_2
            }
            _ => 0.0,
        }
    }
}

/// A box inside a dropdown, drawn in the module's own shape.
#[allow(clippy::too_many_arguments)]
pub fn shaped_bubble<'a, M: 'static>(
    style: BubbleStyle,
    bg: Color,
    border: Color,
    width: f32,
    height: f32,
    pad_extra: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    // Both sizes are exact: a shape layer that fills its parent ends up as
    // large as the content instead of the box, which drew small boxes around
    // short labels.
    let width = width.max(1.0);
    let mut bg_box = ShapeBox::new()
        .shape(style.for_height(height))
        .background(bg)
        .border(border, style.border_width)
        .size(Length::Fixed(width), Length::Fixed(height));
    if let Some(angle) = style.angle {
        bg_box = bg_box.slant_angle(angle);
    }
    // The text has to clear the slanted edge on both sides, or it runs into
    // the border as the box narrows.
    let pad = style.pad(height) + pad_extra;
    let inner = container(content)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .align_y(iced::Alignment::Center)
        .padding(iced::Padding {
            top: 0.0,
            right: pad,
            bottom: 0.0,
            left: pad,
        });
    iced::widget::Stack::new()
        .push(bg_box.view())
        .push(inner)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

/// A pressable box inside a dropdown, in the module's own shape: the bubble
/// and the hit area are one widget, so a press on the slanted corner works.
#[allow(clippy::too_many_arguments)]
pub fn shaped_button<'a, M: Clone + 'static>(
    label: impl Into<String>,
    msg: M,
    style: BubbleStyle,
    bg: Color,
    fg: Color,
    border: Color,
    width: f32,
    height: f32,
    fs: u16,
) -> Element<'a, M> {
    let width = width.max(1.0);
    let height = height.max(1.0);
    let mut bg_box = ShapeBox::new()
        .shape(style.for_height(height))
        .background(bg)
        .border(border, style.border_width)
        .size(Length::Fixed(width), Length::Fixed(height));
    if let Some(angle) = style.angle {
        bg_box = bg_box.slant_angle(angle);
    }
    let pad = style.pad(height) + 8.0;
    let label = iced::widget::text(label.into())
        .size(fs as f32)
        .bold()
        .color(fg)
        .wrapping(iced::widget::text::Wrapping::None);
    // The button is the whole bubble, so a press anywhere on the slanted box
    // works. The label sits inside the padding that keeps it clear of the edge.
    let content = container(label)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: pad,
            bottom: 0.0,
            left: pad,
        });
    let btn = iced::widget::button(content)
        .on_press(msg)
        .padding(0)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .style(flat_btn);
    iced::widget::Stack::new()
        .push(bg_box.view())
        .push(btn)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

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
    Hexagon { cut: u16, angle_deg: u16 },
}

impl TooltipShape {
    /// The shape a bar capsule is drawn with, read from `module_shape`.
    ///
    /// The bar's own box, the body under it and every box inside that body go
    /// through here, so the string is read in one place and the three can not
    /// drift apart.
    pub fn of_capsule(
        module_shape: &str,
        slant_width: f32,
        cap_h: f32,
        keystone: bool,
        hex_angle_deg: u16,
    ) -> Self {
        match module_shape {
            "rounded" => Self::Rounded {
                radius: ((slant_width * 1.5) as u16)
                    .max(4)
                    .min((cap_h * 0.5) as u16),
            },
            "hexagon" => Self::Hexagon {
                cut: ((slant_width * 1.5) as u16)
                    .max(4)
                    .min((cap_h * 0.45) as u16),
                angle_deg: hex_angle_deg.clamp(1, 89),
            },
            "flat" => Self::Flat,
            _ if keystone => Self::Keystone,
            _ => Self::Slant,
        }
    }

    /// The same shape as a [`ShapeType`], for a box the bar draws itself.
    pub fn as_shape_type(self, slant_l: SlantSide, slant_r: SlantSide) -> ShapeType {
        match self {
            Self::Slant | Self::Keystone => ShapeType::Slant {
                left: slant_l,
                right: slant_r,
            },
            Self::Rounded { radius } => ShapeType::Rounded(radius),
            Self::Hexagon { cut, angle_deg } => ShapeType::AngledHexagon {
                cut: cut as f32,
                angle_deg: angle_deg as f32,
            },
            Self::Flat => ShapeType::Flat,
        }
    }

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
    cap_w: f32,
    cx: i32,
    sw: i32,
    grow_right: bool,
    surface_w: f32,
    centered: bool,
    cap_top: f32,
) -> (iced_layershell::reexport::Anchor, (i32, i32, i32, i32)) {
    use iced_layershell::reexport::Anchor;

    let margin_top = cap_top.max(0.0) as i32;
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

/// A process name, cut to the width a kill row gives it.
pub fn truncate_proc_name(name: &str) -> String {
    crate::libraries::util::truncate_tail(name, 22, "...")
}

#[allow(clippy::too_many_arguments)]
pub fn proc_kill_row<'a, M: Clone + 'static>(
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
    bubble: BubbleStyle,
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
    let kill_h = (row_h - 4.0).max(20.0);
    let x_slant = tooltip_slope * kill_h;

    let kill_shape = KillButtonShape {
        w: kill_w,
        h: kill_h,
        slant: x_slant,
        slant_right,
        x_color: danger,
    };

    let kill_canvas: Element<'a, M> = canvas::Canvas::new(kill_shape)
        .width(Length::Fixed(kill_w))
        .height(Length::Fixed(kill_h))
        .into();

    // The box behind the cross is the module's own shape, like every other
    // bubble in the dropdown.
    let kill_box = shaped_bubble(
        bubble,
        surface_alt,
        danger,
        kill_w + 8.0,
        kill_h,
        2.0,
        container(kill_canvas)
            .width(Length::Fill)
            .center_x(Length::Fill),
    );
    let kill_btn = iced::widget::button(kill_box)
        .on_press(on_kill)
        .padding(0)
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

/// Height of a dropdown's search field, and of one row in a kill list with the
/// gap under it. The sizer and the renderer both read these.
pub const SEARCH_H: f32 = 40.0;
pub const PROC_GAP: f32 = 2.0;

/// Height of one process row in a kill list at `fs`.
pub fn proc_h(fs: u16) -> f32 {
    fs as f32 + 10.0
}

/// The dropdown's program search field, placed in the body and advanced past.
#[allow(clippy::too_many_arguments)]
pub fn slanted_search_bar<'a, M: Clone + 'static>(
    query: &str,
    on_input: fn(String) -> M,
    t: &crate::libraries::config::theme::ShellTheme,
    alpha: f32,
    y: &mut f32,
    spec: SlantedRowSpec,
    fs: u16,
    bubble: BubbleStyle,
    gap: f32,
) -> Element<'a, M> {
    let search_h = SEARCH_H;
    let y_mid_search = *y + search_h * 0.5;
    let search_w = spec.inner_w().max(100.0);

    let input_text_col = Color { a: 1.0, ..t.text };
    let input_muted = Color { a: 1.0, ..t.muted };
    let selection_col = Color { a: 1.0, ..t.focus };

    // The field follows the module's shape too, so a rounded module's search
    // box is not a slanted one.
    let search_input = iced::widget::text_input("Search programs...", query)
        .on_input(on_input)
        .padding(iced::Padding {
            top: 8.0,
            bottom: 8.0,
            left: 0.0,
            right: 0.0,
        })
        .size(fs as f32)
        .width(Length::Fill)
        .style(bare_input(input_muted, input_text_col, selection_col));

    let search_layer = shaped_bubble(
        bubble,
        Color {
            a: t.surface_alt.a * alpha,
            ..t.surface_alt
        },
        Color {
            a: t.text.a * alpha,
            ..t.text
        },
        search_w,
        search_h,
        8.0,
        search_input,
    );

    let row_el = spec.row(search_layer, y_mid_search, search_h);
    *y += search_h + gap;
    row_el
}

#[cfg(test)]
mod tests {
    use super::{cross_lean, DiagonalScrollbar, SlantedRowSpec};
    use iced::Color;

    fn bar(shear: f32) -> DiagonalScrollbar<()> {
        DiagonalScrollbar {
            y_top: 0.0,
            list_h: 200.0,
            content_h: 400.0,
            scroll_y: 0.0,
            total_h: 400.0,
            surface_w: 400.0,
            body_left: 20.0,
            body_w: 200.0,
            shear,
            half_tt: 2.0,
            rail_color: Color::BLACK,
            thumb_color: Color::BLACK,
            on_fraction: |_| (),
            on_release: || (),
        }
    }

    #[test]
    fn scrollbar_rail_follows_the_body_lean() {
        // Right edge sits 8px inside the body's border, at the body's top row.
        let edge = 20.0 + 200.0 - 2.0 - 8.0;
        let right = bar(100.0);
        assert!((right.track_cx(0.0) - edge).abs() < 0.01);
        assert!((right.track_cx(400.0) - (edge + 100.0)).abs() < 0.01);

        // A body leaning left must carry the rail left, not right.
        let left = bar(-100.0);
        assert!((left.track_cx(400.0) - (edge - 100.0)).abs() < 0.01);
    }

    #[test]
    fn kill_cross_leans_with_the_tooltip_body() {
        // Leaning right: the top of the cross shifts right of the middle.
        assert!(cross_lean(24.0, 8.0, true) < -0.1);
        // Leaning left: mirrored, so right-side tooltips point the other way.
        assert!(cross_lean(24.0, 8.0, false) > 0.1);
        // A box with no slant draws an upright cross.
        assert_eq!(cross_lean(24.0, 0.0, false), 0.0);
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
