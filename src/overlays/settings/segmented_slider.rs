//! Segmented-block slider for the settings menu.
//!
//! Draws the track as a row of small chamfered blocks. Lit blocks show the
//! current value, and the last lit block is the bright tip color. Click or
//! drag anywhere on the track to set the value.

use super::*;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Theme};
use std::marker::PhantomData;
use std::ops::RangeInclusive;

/// Integer types used by the settings sliders.
pub trait SliderInt: Copy + 'static {
    fn to_f32(self) -> f32;
    fn from_f32(v: f32) -> Self;
}

macro_rules! impl_slider_int {
    ($($t:ty),*) => {
        $(impl SliderInt for $t {
            fn to_f32(self) -> f32 { self as f32 }
            fn from_f32(v: f32) -> Self { v.round() as $t }
        })*
    };
}
impl_slider_int!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

impl SliderInt for f32 {
    fn to_f32(self) -> f32 {
        self
    }
    fn from_f32(v: f32) -> Self {
        v
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DragState {
    pub dragging: bool,
}

pub struct SegmentedSlider<T: SliderInt> {
    min: f32,
    max: f32,
    value: f32,
    step: Option<f32>,
    on_change: Box<dyn Fn(T) -> SettingsMessage>,
    release: Option<SettingsMessage>,
    lit: Color,
    tip: Color,
    track: Color,
    border: Color,
    scale: f32,
    _marker: PhantomData<T>,
}

impl<T: SliderInt> SegmentedSlider<T> {
    pub fn new(
        range: RangeInclusive<T>,
        value: T,
        on_change: impl Fn(T) -> SettingsMessage + 'static,
        lit: Color,
        tip: Color,
        track: Color,
        border: Color,
        scale: f32,
    ) -> Self {
        Self {
            min: range.start().to_f32(),
            max: range.end().to_f32(),
            value: value.to_f32(),
            step: None,
            on_change: Box::new(on_change),
            release: None,
            lit,
            tip,
            track,
            border,
            scale,
            _marker: PhantomData,
        }
    }

    pub fn on_release(mut self, msg: SettingsMessage) -> Self {
        self.release = Some(msg);
        self
    }

    pub fn step(mut self, step: T) -> Self {
        self.step = Some(step.to_f32().max(1e-6));
        self
    }

    pub fn width(self, _width: Length) -> Self {
        self
    }

    fn height(&self) -> f32 {
        19.0 * self.scale
    }

    fn value_at(&self, x: f32, w: f32) -> T {
        let frac = (x / w.max(1.0)).clamp(0.0, 1.0);
        let mut v = self.min + frac * (self.max - self.min);
        // Snap to whole steps measured from the minimum, so integer sliders
        // (temp, %, GiB) can reach every single value in their range.
        let step = self.step.unwrap_or(1.0);
        v = self.min + ((v - self.min) / step).round() * step;
        T::from_f32(v.clamp(self.min, self.max))
    }

    fn fraction(&self) -> f32 {
        let span = self.max - self.min;
        if span.abs() < f32::EPSILON {
            0.0
        } else {
            ((self.value - self.min) / span).clamp(0.0, 1.0)
        }
    }

    pub fn view(self) -> Element<'static, SettingsMessage> {
        let h = self.height();
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(h))
            .into()
    }
}

impl<T: SliderInt> From<SegmentedSlider<T>> for Element<'static, SettingsMessage> {
    fn from(s: SegmentedSlider<T>) -> Self {
        s.view()
    }
}

fn chamfer_path(x: f32, y: f32, w: f32, h: f32, c: f32) -> Path {
    let c = c.min(w / 2.0).min(h / 2.0);
    let pts = [
        Point::new(x + c, y),
        Point::new(x + w - c, y),
        Point::new(x + w, y + c),
        Point::new(x + w, y + h - c),
        Point::new(x + w - c, y + h),
        Point::new(x + c, y + h),
        Point::new(x, y + h - c),
        Point::new(x, y + c),
    ];
    Path::new(|b| {
        b.move_to(pts[0]);
        for p in &pts[1..] {
            b.line_to(*p);
        }
        b.close();
    })
}

impl<T: SliderInt> canvas::Program<SettingsMessage> for SegmentedSlider<T> {
    type State = DragState;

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
                    state.dragging = true;
                    let val = self.value_at(p.x, bounds.width);
                    return Some(
                        iced::widget::Action::publish((self.on_change)(val)).and_capture(),
                    );
                }
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                if let Some(p) = cursor.position() {
                    let local_x = p.x - bounds.x;
                    let val = self.value_at(local_x, bounds.width);
                    return Some(iced::widget::Action::publish((self.on_change)(val)));
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.dragging =>
            {
                state.dragging = false;
                if let Some(msg) = &self.release {
                    return Some(iced::widget::Action::publish(msg.clone()));
                }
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
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let scale = self.scale.max(0.1);
        let gap = 4.0 * scale;
        let pitch = 22.0 * scale;
        let n = (((w + gap) / pitch).floor() as usize).clamp(6, 120);
        let block_w = ((w - gap * (n as f32 - 1.0)) / n as f32).max(1.0);
        let block_h = 12.0 * scale;
        let y = (bounds.height - block_h) / 2.0;
        let cut = 2.5 * scale;
        let lit = (self.fraction() * n as f32).round() as usize;

        for k in 0..n {
            let x = k as f32 * (block_w + gap);
            let path = chamfer_path(x, y, block_w, block_h, cut);
            if k < lit {
                let col = if k + 1 == lit { self.tip } else { self.lit };
                frame.fill(&path, col);
            } else {
                frame.fill(&path, self.track);
                frame.stroke(
                    &path,
                    Stroke::default()
                        .with_color(self.border)
                        .with_width(1.2 * scale),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}
