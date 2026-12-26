//! Full HSV color picker for tag colors and palette colors.
//!
//! One canvas holds a saturation/value square and a hue bar. Clicking or
//! dragging inside either region sends the new value as a `SettingsMessage`.
//! The surrounding settings view also provides a hex text input and presets.

use super::SettingsMessage;
use crate::libraries::config::theme::hex_to_rgb;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Size, Theme};

const PICKER_W: f32 = 240.0;
const SV_H: f32 = 150.0;
const GAP: f32 = 10.0;
const HUE_H: f32 = 18.0;

const SV_COLS: usize = 36;
const SV_ROWS: usize = 24;
const HUE_SEGMENTS: usize = 48;

// ── Color conversion helpers ──────────────────────────────────────

/// Accept 3- or 6-digit hex (with or without `#`). Returns `#RRGGBB` uppercase.
pub(super) fn normalize_hex(input: &str) -> Option<String> {
    let clean = input.trim().trim_start_matches('#');
    if !clean.is_ascii() || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let expanded = match clean.len() {
        3 => clean.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => clean.to_string(),
        _ => return None,
    };
    Some(format!("#{}", expanded.to_ascii_uppercase()))
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;

    let hue = if delta <= f32::EPSILON {
        0.0
    } else if max == rf {
        60.0 * (((gf - bf) / delta).rem_euclid(6.0))
    } else if max == gf {
        60.0 * ((bf - rf) / delta + 2.0)
    } else {
        60.0 * ((rf - gf) / delta + 4.0)
    };
    let sat = if max <= f32::EPSILON {
        0.0
    } else {
        delta / max
    };
    (hue.rem_euclid(360.0), sat, max)
}

pub(super) fn hex_hsv(hex: &str) -> (f32, f32, f32) {
    let (r, g, b) = hex_to_rgb(hex);
    rgb_to_hsv(r, g, b)
}

pub(super) fn color_hue(hex: &str) -> f32 {
    hex_hsv(hex).0
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0).floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to_u8 = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to_u8(r), to_u8(g), to_u8(b))
}

pub(super) fn hsv_to_hex(h: f32, s: f32, v: f32) -> String {
    let (r, g, b) = hsv_to_rgb(h, s, v);
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

pub(super) fn hsv_to_color(h: f32, s: f32, v: f32) -> Color {
    let (r, g, b) = hsv_to_rgb(h, s, v);
    Color::from_rgb8(r, g, b)
}

// ── Canvas widget ─────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum DragTarget {
    #[default]
    None,
    Sv,
    Hue,
}

/// Public because `Program::State` leaks into the type signature.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PickerDragState {
    target: DragTarget,
    /// Live color while dragging, before the final message is sent.
    preview: Option<(PickerTarget, f32, f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerTarget {
    Profile(usize),
    Palette(usize),
}

pub struct ColorPicker {
    pub target: PickerTarget,
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    pub scale: f32,
    pub border: Color,
}

impl ColorPicker {
    fn width(&self) -> f32 {
        PICKER_W * self.scale
    }

    fn sv_h(&self) -> f32 {
        SV_H * self.scale
    }

    fn gap(&self) -> f32 {
        GAP * self.scale
    }

    fn hue_h(&self) -> f32 {
        HUE_H * self.scale
    }

    fn total_h(&self) -> f32 {
        self.sv_h() + self.gap() + self.hue_h()
    }

    pub fn view(self) -> Element<'static, SettingsMessage> {
        let w = self.width();
        let h = self.total_h();
        Canvas::new(self)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .into()
    }

    fn sv_value(&self, x: f32, y: f32) -> (f32, f32) {
        let s = if self.width() > 0.0 {
            (x / self.width()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let v = if self.sv_h() > 0.0 {
            1.0 - (y / self.sv_h()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (s, v)
    }

    fn hue_value(&self, x: f32) -> f32 {
        if self.width() > 0.0 {
            (x / self.width()).clamp(0.0, 1.0) * 360.0
        } else {
            0.0
        }
    }

    fn sv_message(&self, s: f32, v: f32) -> SettingsMessage {
        match self.target {
            PickerTarget::Profile(idx) => SettingsMessage::ProfilePickerSv(idx, s, v),
            PickerTarget::Palette(idx) => SettingsMessage::PalettePickerSv(idx, s, v),
        }
    }

    fn hue_message(&self, h: f32) -> SettingsMessage {
        match self.target {
            PickerTarget::Profile(idx) => SettingsMessage::ProfilePickerHue(idx, h),
            PickerTarget::Palette(idx) => SettingsMessage::PalettePickerHue(idx, h),
        }
    }

    fn message_for(&self, drag: DragTarget, (h, s, v): (f32, f32, f32)) -> Option<SettingsMessage> {
        match drag {
            DragTarget::Sv => Some(self.sv_message(s, v)),
            DragTarget::Hue => Some(self.hue_message(h)),
            DragTarget::None => None,
        }
    }

    fn drag_value(&self, drag: DragTarget, x: f32, y: f32) -> Option<(f32, f32, f32)> {
        match drag {
            DragTarget::Sv => {
                let (s, v) = self.sv_value(x, y.clamp(0.0, self.sv_h()));
                Some((self.hue, s, v))
            }
            DragTarget::Hue => Some((self.hue_value(x), self.sat, self.val)),
            DragTarget::None => None,
        }
    }

    fn drag_at(&self, p: Point) -> Option<(DragTarget, (f32, f32, f32))> {
        if p.x < 0.0 || p.x > self.width() {
            return None;
        }
        let sv_h = self.sv_h();
        if p.y >= 0.0 && p.y <= sv_h {
            let (s, v) = self.sv_value(p.x, p.y);
            return Some((DragTarget::Sv, (self.hue, s, v)));
        }
        let hue_top = sv_h + self.gap();
        if p.y >= hue_top && p.y <= hue_top + self.hue_h() {
            return Some((DragTarget::Hue, (self.hue_value(p.x), self.sat, self.val)));
        }
        None
    }
}

impl canvas::Program<SettingsMessage> for ColorPicker {
    type State = PickerDragState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<SettingsMessage>> {
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_in(bounds) {
                    if let Some((target, (h, s, v))) = self.drag_at(p) {
                        state.target = target;
                        state.preview = Some((self.target, h, s, v));
                        return Some(iced::widget::Action::request_redraw().and_capture());
                    }
                }
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.target == DragTarget::None {
                    return None;
                }
                if let Some(p) = cursor.position() {
                    let local_x = (p.x - bounds.x).clamp(0.0, self.width());
                    let local_y = p.y - bounds.y;
                    if let Some((h, s, v)) = self.drag_value(state.target, local_x, local_y) {
                        state.preview = Some((self.target, h, s, v));
                    }
                    return Some(iced::widget::Action::request_redraw().and_capture());
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let drag = state.target;
                let preview = state.preview;
                state.target = DragTarget::None;
                state.preview = None;
                if drag == DragTarget::None {
                    return None;
                }
                let action = preview
                    .filter(|(target, ..)| *target == self.target)
                    .and_then(|(_, h, s, v)| self.message_for(drag, (h, s, v)))
                    .map(iced::widget::Action::publish)
                    .unwrap_or_else(iced::widget::Action::request_redraw);
                return Some(action);
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = self.width();
        let sv_h = self.sv_h();
        let (hue, sat, val) = match state.preview {
            Some((target, h, s, v)) if target == self.target => (h, s, v),
            _ => (self.hue, self.sat, self.val),
        };

        // Saturation/value square: saturation grows left → right,
        // value falls top → bottom. Drawn as a grid of solid cells.
        let cell_w = w / SV_COLS as f32;
        let cell_h = sv_h / SV_ROWS as f32;
        for cy in 0..SV_ROWS {
            for cx in 0..SV_COLS {
                let s = cx as f32 / (SV_COLS - 1) as f32;
                let v = 1.0 - cy as f32 / (SV_ROWS - 1) as f32;
                let color = hsv_to_color(hue, s, v);
                frame.fill_rectangle(
                    Point::new(cx as f32 * cell_w, cy as f32 * cell_h),
                    Size::new(cell_w + 0.5, cell_h + 0.5),
                    color,
                );
            }
        }
        frame.stroke(
            &Path::rectangle(Point::ORIGIN, Size::new(w - 1.0, sv_h - 1.0)),
            Stroke::default().with_color(self.border).with_width(1.0),
        );

        // Selection ring on the square.
        let hx = sat.clamp(0.0, 1.0) * w;
        let hy = (1.0 - val.clamp(0.0, 1.0)) * sv_h;
        let ring = Path::circle(Point::new(hx, hy), 6.0 * self.scale);
        frame.stroke(
            &ring,
            Stroke::default()
                .with_color(Color::BLACK)
                .with_width(4.0 * self.scale),
        );
        frame.stroke(
            &ring,
            Stroke::default()
                .with_color(Color::WHITE)
                .with_width(2.0 * self.scale),
        );

        // Hue bar at the bottom.
        let hue_top = sv_h + self.gap();
        let hue_h = self.hue_h();
        let seg_w = w / HUE_SEGMENTS as f32;
        for j in 0..HUE_SEGMENTS {
            let hdeg = j as f32 * 360.0 / HUE_SEGMENTS as f32;
            let color = hsv_to_color(hdeg, 1.0, 1.0);
            frame.fill_rectangle(
                Point::new(j as f32 * seg_w, hue_top),
                Size::new(seg_w + 0.5, hue_h),
                color,
            );
        }
        frame.stroke(
            &Path::rectangle(Point::new(0.0, hue_top), Size::new(w - 1.0, hue_h - 1.0)),
            Stroke::default().with_color(self.border).with_width(1.0),
        );

        // Hue handle.
        let ux = hue.rem_euclid(360.0) / 360.0 * w;
        let handle_w = 6.0 * self.scale;
        let handle_x = (ux - handle_w / 2.0).clamp(0.0, (w - handle_w).max(0.0));
        let handle_rect = Rectangle::new(Point::new(handle_x, hue_top), Size::new(handle_w, hue_h));
        frame.fill_rectangle(handle_rect.position(), handle_rect.size(), Color::WHITE);
        frame.stroke(
            &Path::rectangle(handle_rect.position(), Size::new(handle_w, hue_h - 1.0)),
            Stroke::default().with_color(Color::BLACK).with_width(1.0),
        );

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::{hex_hsv, hsv_to_hex, normalize_hex};

    #[test]
    fn hex_round_trips_through_hsv() {
        for hex in ["#38FEDC", "#ED54BA", "#000000", "#FFFFFF", "#132ED1"] {
            let (h, s, v) = hex_hsv(hex);
            assert_eq!(hsv_to_hex(h, s, v).to_ascii_uppercase(), hex);
        }
    }

    #[test]
    fn normalizes_three_and_six_digit_hex() {
        assert_eq!(normalize_hex("#fff").as_deref(), Some("#FFFFFF"));
        assert_eq!(normalize_hex("38fedc").as_deref(), Some("#38FEDC"));
        assert_eq!(normalize_hex("#12345"), None);
        assert_eq!(normalize_hex("#gggggg"), None);
    }
}
