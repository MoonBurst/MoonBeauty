use super::inset_x;
use super::slant::{slanted_path, SlantAngle};
use crate::libraries::config::theme::ShellTheme;
use iced::mouse::Cursor;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Size, Theme};

#[derive(Debug, Clone, Copy)]
pub struct AngledHexGeometry {
    pub dx: f32,
    pub dy: f32,
}

impl AngledHexGeometry {
    pub fn new(win_w: f32, win_h: f32, cut: f32, angle_deg: f32) -> Self {
        let rad = angle_deg.to_radians();
        let sqrt2 = std::f32::consts::SQRT_2;
        Self {
            dx: (cut * rad.cos() * sqrt2).min(win_w * 0.45).max(0.0),
            dy: (cut * rad.sin() * sqrt2).min(win_h * 0.45).max(0.0),
        }
    }

    pub fn inset_at(self, y: f32, pad: f32) -> f32 {
        if self.dy > y {
            (self.dx * (1.0 - (y / self.dy))).max(0.0) + pad
        } else {
            pad
        }
    }

    pub fn standard_insets(self) -> (f32, f32, f32) {
        let header = self.inset_at(20.0, 16.0);
        let footer = self.inset_at(20.0, 16.0);
        let body = header.min(footer) + 4.0;
        (header, body, footer)
    }

    pub fn search_list_insets(self) -> (f32, f32, f32, f32) {
        let search = self.inset_at(18.0, 16.0);
        let list_top = self.inset_at(72.0, 16.0);
        let list_bottom = self.inset_at(45.0, 16.0);
        let list_side = list_top.max(list_bottom).max(20.0);
        (search, list_top, list_bottom, list_side)
    }
}

/// Horizontal insets `(header, body, footer)` that keep a standalone overlay's
/// rows clear of the angled-hexagon corner cuts.
pub fn hex_insets(cut: f32, angle_deg: f32, win_w: f32, win_h: f32) -> (f32, f32, f32) {
    AngledHexGeometry::new(win_w, win_h, cut, angle_deg).standard_insets()
}

/// `(search, list_top, list_bottom, list_side)` insets for search-and-list
/// overlays shaped as the same angled hexagon.
pub fn hex_search_insets(cut: f32, angle_deg: f32, win_w: f32, win_h: f32) -> (f32, f32, f32, f32) {
    AngledHexGeometry::new(win_w, win_h, cut, angle_deg).search_list_insets()
}

/// The card corner cut and angle, and the row insets that clear the cuts:
/// `(cut, angle, header, body, footer)`.
pub fn hex_card_insets(theme: &ShellTheme, win_w: f32, win_h: f32) -> (f32, f32, f32, f32, f32) {
    let cut = theme.overlay_cut;
    let angle = theme.overlay_angle;
    let (header, body, footer) = hex_insets(cut, angle, win_w, win_h);
    (cut, angle, header, body, footer)
}

/// A full-width overlay row inset horizontally by `inset`, so its content
/// stays clear of the angled card's cuts.
pub fn inset_row<'a, M: 'a>(content: impl Into<Element<'a, M>>, inset: f32) -> Element<'a, M> {
    iced::widget::container(content)
        .width(Length::Fill)
        .padding(inset_x(inset))
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapeType {
    Rounded(u16),
    Flat,
    Slant { left: SlantSide, right: SlantSide },
    Hexagon { cut: u16 },
    AngledHexagon { cut: f32, angle_deg: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlantSide {
    Left,
    Right,
}

#[derive(Debug, Clone)]
pub struct ShapeBox {
    pub shape: ShapeType,
    pub background: Color,
    pub border_color: Color,
    pub border_width: f32,
    pub slant_width: f32,
    /// When set, the slanted shape uses this angle instead of `slant_width`,
    /// so its edge matches the bar capsules at any height.
    pub slant_angle: Option<SlantAngle>,
    pub width: Length,
    pub height: Length,
}

impl Default for ShapeBox {
    fn default() -> Self {
        Self {
            shape: ShapeType::Slant {
                left: SlantSide::Left,
                right: SlantSide::Right,
            },
            background: Color::from_rgb8(15, 15, 15),
            border_color: Color::from_rgb8(0, 51, 153),
            border_width: 2.0,
            slant_width: 12.0,
            slant_angle: None,
            width: Length::Fill,
            height: Length::Fill,
        }
    }
}

impl ShapeBox {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shape(mut self, shape: ShapeType) -> Self {
        self.shape = shape;
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.background = color;
        self
    }

    pub fn border(mut self, color: Color, width: f32) -> Self {
        self.border_color = color;
        self.border_width = width;
        self
    }

    pub fn slant_width(mut self, width: f32) -> Self {
        self.slant_width = width;
        self
    }

    /// Draw the slant at the given angle rather than `slant_width` pixels over
    /// this box's height, so the edge matches the bar capsules.
    pub fn slant_angle(mut self, angle: SlantAngle) -> Self {
        self.slant_angle = Some(angle);
        self
    }

    pub fn size(mut self, width: Length, height: Length) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let w = self.width;
        let h = self.height;
        Canvas::new(self).width(w).height(h).into()
    }
}

/// Last-rendered bounds and shape parameters, used to skip needless redraws.
type ShapeKey = (Rectangle, ShapeType, Color, Color, f32, f32);

#[derive(Default)]
pub struct ShapeBoxState {
    key: std::cell::Cell<Option<ShapeKey>>,
    cache: canvas::Cache,
}

impl<Message> canvas::Program<Message> for ShapeBox {
    // Tracks the last-rendered bounds and shape params. We only request a
    // redraw when one of them changes — NOT on every event. The old code
    // requested redraw unconditionally, which combined with the 50 ms IPC
    // poll (20 events/sec) to force a full-bar repaint at 60 fps idle.
    type State = ShapeBoxState;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &iced::Event,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Option<iced::widget::Action<Message>> {
        let key = (
            bounds,
            self.shape,
            self.background,
            self.border_color,
            self.border_width,
            self.slant_width,
        );
        if state.key.get() != Some(key) {
            state.key.set(Some(key));
            state.cache.clear();
            return Some(iced::widget::Action::request_redraw());
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let w = bounds.width;
        let h = bounds.height;
        let half = self.border_width / 2.0;

        if w <= half * 2.0 || h <= half * 2.0 {
            return vec![Frame::new(renderer, bounds.size()).into_geometry()];
        }
        let key = (
            bounds,
            self.shape,
            self.background,
            self.border_color,
            self.border_width,
            self.slant_width,
        );
        if state.key.get() != Some(key) {
            state.key.set(Some(key));
            state.cache.clear();
        }

        let geom = state
            .cache
            .draw(renderer, bounds.size(), |frame: &mut Frame| {
                let path = match self.shape {
                    ShapeType::Flat => Path::rectangle(
                        Point::new(half, half),
                        Size::new(w - self.border_width, h - self.border_width),
                    ),
                    ShapeType::Rounded(r) => {
                        let radius = (r as f32).min(w / 2.0).min(h / 2.0);
                        Path::rounded_rectangle(
                            Point::new(half, half),
                            Size::new(w - self.border_width, h - self.border_width),
                            radius.into(),
                        )
                    }
                    ShapeType::Slant { left, right } => {
                        // One angle for the bar and its dropdowns: the run comes from
                        // the slant angle over this box's height, so a capsule and the
                        // dropdown that continues it always share one edge line.
                        let angle = self.slant_angle.unwrap_or_else(|| {
                            SlantAngle::new(self.slant_width / (h - self.border_width).max(1.0))
                        });
                        let run = angle.run(h - self.border_width);
                        let run_for = |side: SlantSide| match side {
                            SlantSide::Left => run,
                            SlantSide::Right => -run,
                        };
                        slanted_path(w, half, h - half, run_for(left), run_for(right), half)
                    }
                    ShapeType::Hexagon { cut } => {
                        let c = (cut as f32).min(w * 0.35).min(h * 0.45);
                        chamfered_path(w, h, half, c, c)
                    }
                    ShapeType::AngledHexagon { cut, angle_deg } => {
                        let AngledHexGeometry { dx, dy } =
                            AngledHexGeometry::new(w, h, cut, angle_deg);
                        chamfered_path(w, h, half, dx, dy)
                    }
                };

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
            });

        vec![geom]
    }
}

/// An eight-point outline with every corner cut in by `dx` on the sides and
/// `dy` on the top and bottom, inset by `half` for the border width.
fn chamfered_path(w: f32, h: f32, half: f32, dx: f32, dy: f32) -> Path {
    Path::new(|builder| {
        builder.move_to(Point::new(dx + half, half));
        builder.line_to(Point::new(w - dx - half, half));
        builder.line_to(Point::new(w - half, dy + half));
        builder.line_to(Point::new(w - half, h - dy - half));
        builder.line_to(Point::new(w - dx - half, h - half));
        builder.line_to(Point::new(dx + half, h - half));
        builder.line_to(Point::new(half, h - dy - half));
        builder.line_to(Point::new(half, dy + half));
        builder.close();
    })
}

/// Whether a point lies inside the outline path that `ShapeBox` strokes in a
/// `w`×`h` box. The mask ends at the border's centre line, so the stroke
/// covers the image edge and no image pixels show outside the outline.
pub fn point_in_shape(
    shape: &ShapeType,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    slant_width: f32,
    border_width: f32,
) -> bool {
    let half = border_width.max(0.0) / 2.0;
    if x < half || y < half || x > w - half || y > h - half {
        return false;
    }
    match *shape {
        ShapeType::Flat => true,
        ShapeType::Rounded(radius) => {
            let r = (radius as f32).min(w / 2.0).min(h / 2.0);
            if r <= 0.0 {
                return true;
            }
            let min_x = half + r;
            let max_x = w - half - r;
            let min_y = half + r;
            let max_y = h - half - r;
            let cx = if min_x <= max_x {
                x.clamp(min_x, max_x)
            } else {
                w / 2.0
            };
            let cy = if min_y <= max_y {
                y.clamp(min_y, max_y)
            } else {
                h / 2.0
            };
            let dx = x - cx;
            let dy = y - cy;
            dx * dx + dy * dy <= r * r
        }
        ShapeType::Hexagon { cut } => {
            let c = (cut as f32).min(w * 0.35).min(h * 0.45);
            let k = c + 2.0 * half;
            x + y >= k && (w - x) + y >= k && x + (h - y) >= k && (w - x) + (h - y) >= k
        }
        ShapeType::AngledHexagon { cut, angle_deg } => {
            let g = AngledHexGeometry::new(w, h, cut, angle_deg);
            if g.dx <= 0.0 || g.dy <= 0.0 {
                return true;
            }
            let k = 1.0 + half * (1.0 / g.dx + 1.0 / g.dy);
            (x / g.dx) + (y / g.dy) >= k
                && ((w - x) / g.dx) + (y / g.dy) >= k
                && (x / g.dx) + ((h - y) / g.dy) >= k
                && ((w - x) / g.dx) + ((h - y) / g.dy) >= k
        }
        ShapeType::Slant { left, right } => {
            let span = (h - border_width).max(1.0);
            let run = SlantAngle::new(slant_width.max(0.0) / span)
                .run((h - border_width).max(0.0));
            let run_for = |side: SlantSide| match side {
                SlantSide::Left => run,
                SlantSide::Right => -run,
            };
            let c = crate::libraries::style::slant::slant_corners(
                w,
                half,
                h - half,
                run_for(left),
                run_for(right),
                half,
            );
            let verts = [
                (c.top_left.x, c.top_left.y),
                (c.top_right.x, c.top_right.y),
                (c.bottom_right.x, c.bottom_right.y),
                (c.bottom_left.x, c.bottom_left.y),
            ];
            let mut sign = 0.0_f32;
            for i in 0..verts.len() {
                let (x1, y1) = verts[i];
                let (x2, y2) = verts[(i + 1) % verts.len()];
                let cross = (x2 - x1) * (y - y1) - (y2 - y1) * (x - x1);
                if cross.abs() < 1e-6 {
                    continue;
                }
                if sign == 0.0 {
                    sign = cross.signum();
                } else if cross.signum() != sign {
                    return false;
                }
            }
            true
        }
    }
}

/// Chamfered corner cut shared by overlay rows, tabs, and buttons.
pub fn box_cut(scale: f32) -> u16 {
    (16.0 * scale).round().max(2.0) as u16
}

/// Button drawn inside the same chamfered hexagon box as overlay rows.
pub fn hex_button<'a, M: Clone + 'a + 'static>(
    content: impl Into<Element<'a, M>>,
    on_press: Option<M>,
    background: Color,
    border: Color,
    border_width: f32,
    cut: u16,
    padding: iced::Padding,
    width: Length,
) -> Element<'a, M> {
    let inner = iced::widget::container(content)
        .padding(padding)
        .width(width)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);
    let shape = ShapeBox::new()
        .shape(ShapeType::Hexagon { cut })
        .background(background)
        .border(border, border_width)
        .size(Length::Fill, Length::Fill);
    iced::widget::button(
        iced::widget::Stack::new()
            .push(inner)
            .push_under(shape.view()),
    )
    .on_press_maybe(on_press)
    .padding(0.0)
    .width(width)
    .style(super::flat_btn)
    .into()
}

/// Panel drawn inside the same chamfered hexagon box as overlay rows.
pub fn hex_box<'a, M: 'a + 'static>(
    content: impl Into<Element<'a, M>>,
    background: Color,
    border: Color,
    border_width: f32,
    cut: u16,
    padding: iced::Padding,
    width: Length,
    height: Length,
) -> Element<'a, M> {
    let inner = iced::widget::container(content)
        .padding(padding)
        .width(width)
        .height(height);
    let shape = ShapeBox::new()
        .shape(ShapeType::Hexagon { cut })
        .background(background)
        .border(border, border_width)
        .size(Length::Fill, Length::Fill);
    iced::widget::Stack::new()
        .push(inner)
        .push_under(shape.view())
        .into()
}

pub fn angled_hex_card<'a, M: 'static>(
    win_w: f32,
    win_h: f32,
    cut: f32,
    angle_deg: f32,
    background: Color,
    border: Color,
    border_width: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let card_bg = ShapeBox::new()
        .shape(ShapeType::AngledHexagon { cut, angle_deg })
        .background(background)
        .border(border, border_width)
        .size(Length::Fixed(win_w), Length::Fixed(win_h));

    let card_content = iced::widget::container(content)
        .width(Length::Fixed(win_w))
        .height(Length::Fixed(win_h));

    let card = iced::widget::Stack::new()
        .push(card_bg.view())
        .push(card_content);

    iced::widget::container(card)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
}

/// `angled_hex_card` colored the way overlays normally are: the shell theme's
/// background and border, at the theme's border width.
pub fn themed_hex_card<'a, M: 'static>(
    win_w: f32,
    win_h: f32,
    cut: f32,
    angle_deg: f32,
    theme: &ShellTheme,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    angled_hex_card(
        win_w,
        win_h,
        cut,
        angle_deg,
        theme.background,
        theme.border,
        theme.border_width,
        content,
    )
}
