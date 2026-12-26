//! Annotator overlay.
//! - Watermark: LSB steganography — 1 bit per RGB channel, imperceptible.
//! - Reveal: decodes LSBs in-memory, shows recovered text as a UI overlay.
//!   No image capture, no temp files, no ImageMagick for reveal.
//! - Save: composes annotations via ImageMagick, then LSB-embeds watermark
//!   per recipient, writes `annotated_STAMP_{name}.png`.
//! - Enter: save (annotated+watermarked) then close. Always.

use super::magick_or_convert;
use crate::libraries::config::settings::ScreenshotSaveFormat;
use crate::libraries::style::{
    fill_box, flat_btn, framed_input,
    shape_box::{box_cut, hex_box, hex_button},
};
use iced::widget::canvas::{self, Canvas, Frame, Geometry};
use iced::widget::{button, container, text, text_input, Column, Row, Stack};
use iced::{mouse, Alignment, Color, Element, Length, Point, Rectangle, Size};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Rect,
    Ellipse,
    Arrow,
    Pen,
    Text,
    Counter,
    Redact,
    SelectText,
}
impl Tool {
    fn glyph(self) -> &'static str {
        match self {
            Self::Rect => "Rect",
            Self::Ellipse => "Circle",
            Self::Arrow => "Arrow",
            Self::Pen => "Pen",
            Self::Text => "Text",
            Self::Counter => "Num",
            Self::Redact => "Redact",
            Self::SelectText => "Copy Text",
        }
    }
    pub fn all() -> [Self; 8] {
        [
            Self::Rect,
            Self::Ellipse,
            Self::Arrow,
            Self::Pen,
            Self::Text,
            Self::Counter,
            Self::Redact,
            Self::SelectText,
        ]
    }
}

#[derive(Debug, Clone)]
pub struct Annotation {
    pub tool: Tool,
    pub start: Point,
    pub end: Point,
    pub points: Vec<Point>,
    pub color: Color,
    pub width: f32,
    pub number: u32,
    pub text: String,
    pub font_size: f32,
}

#[derive(Debug, Clone)]
pub enum AnnotatorMessage {
    Pressed(Point),
    Moved(Point),
    Released(Point),
    SetTool(Tool),
    SetColor(Color),
    Undo,
    ClearAll,
    Save,
    Cancel,
    WatermarkInputChanged(String),
    ToggleReveal,
    CharacterInput(String),
    BackspacePressed,
    CancelText,
    FontSizeUp,
    FontSizeDown,
    NewLinePressed,
    RevealReady(Result<Vec<u8>, String>),
    SaveDone(Result<(), String>),
    OcrDone(Result<String, String>),
    PasteRequested,
    PasteText(String),
}

pub const PALETTE: [Color; 8] = [
    Color::from_rgb(1.0, 0.27, 0.23),
    Color::from_rgb(1.0, 0.62, 0.04),
    Color::from_rgb(1.0, 0.84, 0.04),
    Color::from_rgb(0.20, 0.84, 0.29),
    Color::from_rgb(0.04, 0.52, 1.0),
    Color::from_rgb(0.37, 0.36, 0.90),
    Color::from_rgb(1.0, 1.0, 1.0),
    Color::from_rgb(0.11, 0.11, 0.12),
];

pub struct AnnotatorOverlay {
    pub handle: Option<iced::widget::image::Handle>,
    pub text_editing: Option<usize>,
    pub text_buffer: String,
    pub text_dragging: bool,
    pub text_drag_offset: Point,
    pub text_edit_original: Option<String>,
    pub text_font_size: f32,
    pub image_size: Size,
    pub annotations: Vec<Annotation>,
    in_progress: Option<Annotation>,
    pub tool: Tool,
    pub color: Color,
    pub stroke_width: f32,
    pub status: String,
    pub source_path: Option<PathBuf>,
    pub watermark_input: String,
    pub saving: bool,
    drawing: bool,
    pub reveal_mode: bool,
    pub reveal_text: Option<String>,
    pub reveal_handle: Option<iced::widget::image::Handle>,
    pub reveal_bytes: Option<Vec<u8>>,
    pending_text_select: Option<(Point, Point)>,
}

impl Default for AnnotatorOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl AnnotatorOverlay {
    pub fn new() -> Self {
        Self {
            handle: None,
            text_editing: None,
            text_buffer: String::new(),
            text_dragging: false,
            text_drag_offset: Point::ORIGIN,
            text_edit_original: None,
            text_font_size: 20.0,
            image_size: Size::new(0.0, 0.0),
            annotations: Vec::new(),
            in_progress: None,
            tool: Tool::Rect,
            color: PALETTE[0],
            stroke_width: 4.0,
            status: "Draw · Enter saves & closes · ESC cancels · 👁 reveals watermark".into(),
            source_path: None,
            watermark_input: String::new(),
            saving: false,
            drawing: false,
            reveal_mode: false,
            reveal_text: None,
            reveal_handle: None,
            reveal_bytes: None,
            pending_text_select: None,
        }
    }

    /// Region dragged with the Select tool, ready for OCR.
    pub fn take_text_selection(&mut self) -> Option<(Point, Point)> {
        self.pending_text_select.take()
    }

    /// Append pasted text to the text annotation being edited.
    pub fn insert_text(&mut self, s: &str) {
        if let Some(idx) = self.text_editing {
            self.text_buffer.push_str(s);
            if let Some(a) = self.annotations.get_mut(idx) {
                a.text = self.text_buffer.clone();
            }
        }
    }

    pub fn load_image(&mut self, path: PathBuf, bytes: Vec<u8>) {
        // Cap raw bytes and dimensions pre-decode to avoid decompression-bomb OOM.
        const MAX_RAW: usize = 100 * 1024 * 1024;
        const MAX_DIM: u32 = 16384;
        if bytes.len() > MAX_RAW {
            self.status = format!(
                "image too large to load ({} MB exceeds {} MB cap)",
                bytes.len() / (1024 * 1024),
                MAX_RAW / (1024 * 1024)
            );
            return;
        }
        register_jxl_decoder();
        let dims = ::image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        match dims {
            Some((w, h)) if w <= MAX_DIM && h <= MAX_DIM => {}
            other => {
                self.status = format!(
                    "image rejected by dimension gate {:?} (cap {}×{})",
                    other, MAX_DIM, MAX_DIM
                );
                return;
            }
        }
        // Bound decoded pixel buffer memory directly via image::Limits.
        let mut limits = ::image::Limits::default();
        limits.max_image_width = Some(MAX_DIM);
        limits.max_image_height = Some(MAX_DIM);
        limits.max_alloc = Some(512 * 1024 * 1024);
        let decoded = ::image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| {
                let mut r = r;
                r.limits(limits);
                r.decode().ok()
            });
        match decoded {
            Some(img) => {
                self.image_size = Size::new(img.width() as f32, img.height() as f32);
                self.handle = Some(iced::widget::image::Handle::from_bytes(bytes));
                self.source_path = Some(path);
                self.pending_text_select = None;
                self.status = format!(
                    "{}×{} · draw · Enter saves & closes",
                    img.width(),
                    img.height()
                );
            }
            None => self.status = "decode failed (rejected by size limits)".to_string(),
        }
    }

    pub fn update(&mut self, msg: AnnotatorMessage) {
        match msg {
            AnnotatorMessage::Pressed(p) if !self.reveal_mode => self.on_press(p),
            AnnotatorMessage::Moved(p) if !self.reveal_mode => self.on_move(p),
            AnnotatorMessage::Released(p) if !self.reveal_mode => self.on_release(p),
            AnnotatorMessage::SetTool(t) => {
                self.tool = t;
                if t == Tool::SelectText {
                    self.status =
                        "Copy text: drag a box over text to copy it · Ctrl+V pastes into Text"
                            .into();
                }
            }
            AnnotatorMessage::SetColor(c) => self.color = c,
            AnnotatorMessage::Undo => {
                self.annotations.pop();
            }
            AnnotatorMessage::ClearAll => self.annotations.clear(),
            AnnotatorMessage::WatermarkInputChanged(s) => self.watermark_input = s,

            AnnotatorMessage::CharacterInput(s) => {
                if let Some(idx) = self.text_editing {
                    self.text_buffer.push_str(&s);
                    if let Some(a) = self.annotations.get_mut(idx) {
                        a.text = self.text_buffer.clone();
                    }
                }
            }
            AnnotatorMessage::BackspacePressed => {
                if let Some(idx) = self.text_editing {
                    self.text_buffer.pop();
                    if let Some(a) = self.annotations.get_mut(idx) {
                        a.text = self.text_buffer.clone();
                    }
                }
            }
            AnnotatorMessage::NewLinePressed => {
                if let Some(idx) = self.text_editing {
                    self.text_buffer.push('\n');
                    if let Some(a) = self.annotations.get_mut(idx) {
                        a.text = self.text_buffer.clone();
                    }
                }
            }
            AnnotatorMessage::CancelText => {
                if let Some(idx) = self.text_editing.take() {
                    match self.text_edit_original.take() {
                        Some(original) => {
                            // Resume-cancel: restore original text
                            if let Some(a) = self.annotations.get_mut(idx) {
                                a.text = original;
                            }
                        }
                        None => {
                            // New-cancel: remove the empty annotation
                            self.annotations.remove(idx);
                        }
                    }
                }
                self.text_buffer.clear();
            }
            AnnotatorMessage::FontSizeUp => {
                self.text_font_size = (self.text_font_size + 2.0).min(96.0);
                if let Some(idx) = self.text_editing {
                    if let Some(a) = self.annotations.get_mut(idx) {
                        a.font_size = self.text_font_size;
                    }
                }
            }
            AnnotatorMessage::FontSizeDown => {
                self.text_font_size = (self.text_font_size - 2.0).max(10.0);
                if let Some(idx) = self.text_editing {
                    if let Some(a) = self.annotations.get_mut(idx) {
                        a.font_size = self.text_font_size;
                    }
                }
            }
            _ => {}
        }
    }

    fn hit_test_text(a: &Annotation, p: Point) -> bool {
        let font_size = a.font_size.max(10.0);
        let line_height = font_size * 1.2;
        let max_chars = a
            .text
            .lines()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0)
            .max(4);
        let pad = 24.0;
        let bw = (max_chars as f32 * font_size * 0.55) + pad * 2.0;
        let bh = (a.text.lines().count() as f32).max(1.0) * line_height + pad * 2.0;
        let bx = a.start.x - pad;
        let by = a.start.y - pad;
        p.x >= bx && p.x <= bx + bw && p.y >= by && p.y <= by + bh
    }

    fn on_press(&mut self, p: Point) {
        crate::dbg_log!(
            "[mbs-child] on_press ({:.0},{:.0}) tool={:?}",
            p.x,
            p.y,
            self.tool
        );

        // If already editing text, check if click is inside the box (for drag)
        if let Some(idx) = self.text_editing {
            let in_box = self
                .annotations
                .get(idx)
                .is_some_and(|a| Self::hit_test_text(a, p));

            if in_box {
                self.text_dragging = true;
                if let Some(a) = self.annotations.get(idx) {
                    self.text_drag_offset = Point::new(p.x - a.start.x, p.y - a.start.y);
                }
                crate::dbg_log!(
                    "[mbs-child] Text drag started, offset=({:.0},{:.0})",
                    self.text_drag_offset.x,
                    self.text_drag_offset.y
                );
                return;
            }

            // Click outside → commit current text and start new
            if let Some(a) = self.annotations.get(idx) {
                if a.text.trim().is_empty() {
                    self.annotations.remove(idx);
                }
            }
            self.text_editing = None;
            self.text_buffer.clear();
            self.text_edit_original = None;
        }

        // Text tool doesn't use drag; it opens a multiline editor at the click position
        if self.tool == Tool::Text {
            crate::dbg_log!("[mbs-child] Text tool pressed at ({:.0},{:.0})", p.x, p.y);
            // Hit-test existing text annotations (newest first = topmost)
            for idx in (0..self.annotations.len()).rev() {
                let a = &self.annotations[idx];
                if a.tool != Tool::Text {
                    continue;
                }
                if Self::hit_test_text(a, p) {
                    crate::dbg_log!("[mbs-child] Resuming text annotation idx={}", idx);
                    self.text_buffer = a.text.clone();
                    self.text_font_size = a.font_size;
                    self.text_edit_original = Some(a.text.clone());
                    self.text_editing = Some(idx);
                    return;
                }
            }

            // No existing hit — start a new text annotation
            self.text_edit_original = None;
            self.text_buffer = String::new();
            self.text_font_size = 20.0;
            let idx = self.annotations.len();
            self.annotations.push(Annotation {
                tool: Tool::Text,
                start: p,
                end: p,
                points: Vec::new(),
                color: self.color,
                width: self.stroke_width,
                number: 0,
                text: String::new(),
                font_size: self.text_font_size,
            });
            self.text_editing = Some(idx);
            crate::dbg_log!("[mbs-child] Text editing started, idx={}", idx);
            return;
        }

        self.drawing = true;
        let counter_num = self
            .annotations
            .iter()
            .filter(|a| a.tool == Tool::Counter)
            .count() as u32
            + 1;
        self.in_progress = Some(Annotation {
            tool: self.tool,
            start: p,
            end: p,
            points: if self.tool == Tool::Pen {
                vec![p]
            } else {
                Vec::new()
            },
            color: self.color,
            width: self.stroke_width,
            number: if self.tool == Tool::Counter {
                counter_num
            } else {
                0
            },
            text: String::new(),
            font_size: 0.0, // only used by Text tool
        });
    }
    fn on_move(&mut self, p: Point) {
        if self.text_dragging {
            if let Some(idx) = self.text_editing {
                if let Some(a) = self.annotations.get_mut(idx) {
                    a.start =
                        Point::new(p.x - self.text_drag_offset.x, p.y - self.text_drag_offset.y);
                }
            }
            return;
        }
        if !self.drawing {
            return;
        }
        if let Some(ref mut ann) = self.in_progress {
            if ann.tool == Tool::Pen {
                ann.points.push(p); // Accumulate points for pen
            } else {
                ann.end = p; // Update end point for shapes
            }
        }
    }
    fn on_release(&mut self, p: Point) {
        if self.text_dragging {
            self.text_dragging = false;
            return;
        }
        crate::dbg_log!(
            "[mbs-child] on_release ({:.0},{:.0}) in_progress={}",
            p.x,
            p.y,
            self.in_progress.is_some()
        );
        self.drawing = false;
        if let Some(mut a) = self.in_progress.take() {
            if a.tool != Tool::Pen {
                a.end = p;
            }
            let ok = match a.tool {
                Tool::Pen => a.points.len() > 2,
                Tool::Counter => true, // single-click is valid for counters
                _ => (a.end.x - a.start.x).abs() > 0.5 || (a.end.y - a.start.y).abs() > 0.5,
            };
            if a.tool == Tool::SelectText {
                // Copying text makes no mark: hand the box to the app instead
                // of keeping an annotation.
                if (a.end.x - a.start.x).abs() > 3.0 && (a.end.y - a.start.y).abs() > 3.0 {
                    self.pending_text_select = Some((a.start, a.end));
                    self.status = "Reading text...".into();
                } else {
                    self.status = "Copy text: drag a larger box over text".into();
                }
                return;
            }
            if ok {
                crate::dbg_log!(
                    "[mbs-child] annotation ACCEPTED: {} total",
                    self.annotations.len() + 1
                );
                self.annotations.push(a);
            } else {
                crate::dbg_log!(
                    "[mbs-child] annotation REJECTED (too small: dx={:.2} dy={:.2})",
                    (a.end.x - a.start.x).abs(),
                    (a.end.y - a.start.y).abs()
                );
            }
        }
    }

    pub fn view<'a>(&'a self) -> Element<'a, AnnotatorMessage> {
        let cut = box_cut(1.0);
        if self.handle.is_none() {
            return container(text(self.status.clone()).size(18).color(Color::WHITE))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(fill_box(Color::from_rgb(0.05, 0.02, 0.02), 0.0))
                .into();
        }

        // Image widget (below) + canvas overlay (above)
        let active_handle = if self.reveal_mode {
            self.reveal_handle.clone().or_else(|| self.handle.clone())
        } else {
            self.handle.clone()
        };

        // ContentFit::Contain preserves 1:1 pixel mapping so the auto-leveled
        // high-pass reveal isn't blurred by upsampling.
        let image_widget = iced::widget::image(active_handle.unwrap())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced::ContentFit::Contain);

        let canvas = Canvas::new(OverlayCanvas {
            image_size: self.image_size,
            annotations: if self.reveal_mode {
                Vec::new()
            } else {
                self.annotations.clone()
            },
            in_progress: if self.reveal_mode {
                None
            } else {
                self.in_progress.clone()
            },
            reveal_mode: self.reveal_mode,
            editing_idx: self.text_editing,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let reveal_banner: Element<'a, AnnotatorMessage> =
            if self.reveal_mode && self.reveal_text.is_some() {
                let txt = self.reveal_text.clone().unwrap_or_default();
                hex_box(
                    container(
                        text(txt)
                            .size(56)
                            .color(Color::from_rgb(0.2, 1.0, 0.3))
                            .font(iced::Font {
                                weight: iced::font::Weight::Bold,
                                ..Default::default()
                            }),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                    Color::from_rgba(0.0, 0.0, 0.0, 0.88),
                    Color::WHITE,
                    2.0,
                    cut,
                    iced::Padding::from([32.0, 20.0]),
                    Length::Fill,
                    Length::Shrink,
                )
            } else if self.reveal_mode {
                // Plate case: amplified image is the reveal. No banner.
                container(text(""))
                    .width(Length::Fill)
                    .height(Length::Fixed(0.0))
                    .into()
            } else {
                container(text(""))
                    .width(Length::Fill)
                    .height(Length::Fixed(0.0))
                    .into()
            };

        let canvas_stack = container(
            Stack::new().push(image_widget).push(canvas).push(
                container(reveal_banner)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 40.0,
                        left: 0.0,
                    }),
            ),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(fill_box(Color::from_rgb(0.02, 0.02, 0.03), 0.0));

        // Toolbar
        let mut tool_row = Row::new().spacing(6).align_y(Alignment::Center);
        for t in Tool::all() {
            let active = self.tool == t;
            tool_row = tool_row.push(
                hex_button(
                    text(t.glyph()).size(20).color(Color::WHITE),
                    Some(AnnotatorMessage::SetTool(t)),
                    if active {
                        Color::from_rgb(0.04, 0.52, 1.0)
                    } else {
                        Color::from_rgba(0.15, 0.15, 0.20, 0.9)
                    },
                    Color::WHITE,
                    1.0,
                    cut,
                    iced::Padding::from([6.0, 12.0]),
                    Length::Shrink,
                ),
            );
        }

        let mut color_row = Row::new().spacing(4).align_y(Alignment::Center);
        for c in PALETTE {
            let active = self.color == c;
            color_row = color_row.push(
                button(hex_box(
                    text(""),
                    c,
                    if active {
                        Color::WHITE
                    } else {
                        Color::from_rgb(0.3, 0.3, 0.4)
                    },
                    if active { 2.5 } else { 1.0 },
                    cut,
                    iced::Padding::from([0.0, 0.0]),
                    Length::Fixed(24.0),
                    Length::Fixed(24.0),
                ))
                .on_press(AnnotatorMessage::SetColor(c))
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(flat_btn),
            );
        }

        let wm_input = text_input("recipient(s) for LSB watermark", &self.watermark_input)
            .on_input(AnnotatorMessage::WatermarkInputChanged)
            .on_submit(AnnotatorMessage::Save)
            .padding([6, 10])
            .size(13)
            .width(Length::Fixed(220.0))
            .style(framed_input(
                Color::from_rgb(0.15, 0.15, 0.20),
                Color::from_rgb(0.3, 0.3, 0.4),
                Color::from_rgb(0.04, 0.52, 1.0),
                1.0,
                1.5,
                8.0,
                Color::from_rgb(0.7, 0.7, 0.75),
                Color::WHITE,
                Color::from_rgb(0.04, 0.52, 1.0),
            ));

        let reveal_label = if self.reveal_mode {
            "◀ Exit Reveal"
        } else {
            "👁 Reveal"
        };
        let reveal_btn = hex_button(
            text(reveal_label).size(13).color(Color::WHITE),
            Some(AnnotatorMessage::ToggleReveal),
            if self.reveal_mode {
                Color::from_rgb(0.45, 0.25, 0.85)
            } else {
                Color::from_rgb(0.04, 0.52, 1.0)
            },
            Color::WHITE,
            1.0,
            cut,
            iced::Padding::from([6.0, 12.0]),
            Length::Shrink,
        );

        let mk = |lbl: &'static str, msg: AnnotatorMessage| {
            hex_button(
                text(lbl).size(13).color(Color::WHITE),
                Some(msg),
                Color::from_rgba(0.15, 0.15, 0.20, 0.9),
                Color::WHITE,
                1.0,
                cut,
                iced::Padding::from([6.0, 12.0]),
                Length::Shrink,
            )
        };

        let mut font_controls = Row::new().spacing(6).align_y(Alignment::Center);
        if self.text_editing.is_some() {
            font_controls = font_controls
                .push(text(" | Font:").size(13).color(Color::WHITE))
                .push(hex_button(
                    text("-").size(16).color(Color::WHITE),
                    Some(AnnotatorMessage::FontSizeDown),
                    Color::from_rgba(0.15, 0.15, 0.20, 0.9),
                    Color::WHITE,
                    1.0,
                    cut,
                    iced::Padding::from([2.0, 8.0]),
                    Length::Shrink,
                ))
                .push(
                    text(format!("{:.0}px", self.text_font_size))
                        .size(14)
                        .color(Color::WHITE)
                        .width(Length::Fixed(45.0)),
                )
                .push(hex_button(
                    text("+").size(16).color(Color::WHITE),
                    Some(AnnotatorMessage::FontSizeUp),
                    Color::from_rgba(0.15, 0.15, 0.20, 0.9),
                    Color::WHITE,
                    1.0,
                    cut,
                    iced::Padding::from([2.0, 8.0]),
                    Length::Shrink,
                ));
        }

        let toolbar = container(
            Column::new()
                .push(
                    Row::new()
                        .push(text("Tools:").size(13).color(Color::WHITE))
                        .push(tool_row)
                        .push(text(" ").size(13))
                        .push(color_row)
                        .push(font_controls)
                        .spacing(10)
                        .align_y(Alignment::Center),
                )
                .push(
                    Row::new()
                        .push(text("Watermark:").size(13).color(Color::WHITE))
                        .push(wm_input)
                        .push(reveal_btn)
                        .push(mk("Undo", AnnotatorMessage::Undo))
                        .push(mk("Clear", AnnotatorMessage::ClearAll))
                        .push(mk("Cancel", AnnotatorMessage::Cancel))
                        .spacing(8)
                        .align_y(Alignment::Center),
                )
                .spacing(6),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(fill_box(Color::from_rgb(0.05, 0.05, 0.08), 0.0));

        let status_bar = if self.text_editing.is_some() {
            let hint = format!("[TEXT MODE] Drag the box to reposition · F2=place · Esc=cancel · [ ]=font ({:.0}px)", self.text_font_size);
            container(text(hint).size(12).color(Color::WHITE))
                .width(Length::Fill)
                .padding([6, 14])
                .style(fill_box(Color::from_rgb(0.2, 0.2, 0.25), 0.0))
        } else {
            container(
                text(self.status.clone())
                    .size(12)
                    .color(Color::from_rgb(0.7, 0.7, 0.75)),
            )
            .width(Length::Fill)
            .padding([6, 14])
            .style(fill_box(Color::from_rgb(0.05, 0.05, 0.08), 0.0))
        };

        Column::new()
            .push(toolbar)
            .push(canvas_stack)
            .push(status_bar)
            .into()
    }
}

// ── Canvas ─────────────────────────────────────────────────────────────

#[derive(Clone)]
struct OverlayCanvas {
    image_size: Size,
    annotations: Vec<Annotation>,
    in_progress: Option<Annotation>,
    reveal_mode: bool,
    editing_idx: Option<usize>,
}

fn compute_display_rect(bounds: Rectangle, image: Size) -> Option<Rectangle> {
    if image.width <= 0.0 || image.height <= 0.0 {
        return None;
    }
    let fit = (bounds.width / image.width).min(bounds.height / image.height);
    let scale = fit;
    let w = image.width * scale;
    let h = image.height * scale;
    Some(Rectangle::new(
        Point::new((bounds.width - w) / 2.0, (bounds.height - h) / 2.0),
        Size::new(w, h),
    ))
}

impl canvas::Program<AnnotatorMessage> for OverlayCanvas {
    type State = ();
    fn draw(
        &self,
        _s: &(),
        renderer: &iced::Renderer,
        _t: &iced::Theme,
        bounds: Rectangle,
        _c: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());

        let dr_opt = compute_display_rect(bounds, self.image_size);

        if let Some(dr) = dr_opt {
            if !self.reveal_mode {
                let scale = dr.width / self.image_size.width;
                let to_disp = |p: Point| Point::new(dr.x + p.x * scale, dr.y + p.y * scale);
                let redacts: Vec<(usize, Point, Point)> = self
                    .annotations
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.tool == Tool::Redact)
                    .map(|(i, a)| (i, to_disp(a.start), to_disp(a.end)))
                    .collect();
                for (idx, ann) in self.annotations.iter().enumerate() {
                    draw_ann(&mut frame, ann, &to_disp, scale, &redacts, idx);
                    if self.editing_idx == Some(idx) && ann.tool == Tool::Text {
                        let p = to_disp(ann.start);
                        let font_size = (ann.font_size * scale).max(8.0);
                        let line_height = font_size * 1.2;
                        let max_chars = ann
                            .text
                            .lines()
                            .map(|l| l.chars().count())
                            .max()
                            .unwrap_or(1);
                        let est_w = max_chars as f32 * font_size * 0.55 + 12.0;
                        let est_h = (ann.text.lines().count() as f32).max(1.0) * line_height + 8.0;
                        let bx = p.x - 6.0;
                        let by = p.y - 4.0;
                        let bc = Color::from_rgba(1.0, 1.0, 1.0, 0.6);
                        let sw = 1.5;
                        frame.fill_rectangle(Point::new(bx, by), Size::new(est_w, sw), bc);
                        frame.fill_rectangle(
                            Point::new(bx, by + est_h - sw),
                            Size::new(est_w, sw),
                            bc,
                        );
                        frame.fill_rectangle(Point::new(bx, by), Size::new(sw, est_h), bc);
                        frame.fill_rectangle(
                            Point::new(bx + est_w - sw, by),
                            Size::new(sw, est_h),
                            bc,
                        );
                    }
                }
                if let Some(a) = &self.in_progress {
                    draw_ann(
                        &mut frame,
                        a,
                        &to_disp,
                        scale,
                        &redacts,
                        self.annotations.len(),
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _s: &(),
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        mouse::Interaction::Crosshair
    }

    fn update(
        &self,
        _s: &mut (),
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<AnnotatorMessage>> {
        if self.reveal_mode {
            return None;
        }
        let dr = compute_display_rect(bounds, self.image_size)?;
        let scale = (dr.width / self.image_size.width).max(0.0001);
        let to_img = |p: Point| Point::new((p.x - dr.x) / scale, (p.y - dr.y) / scale);
        let clamp_img = |p: Point| {
            Point::new(
                p.x.clamp(0.0, self.image_size.width),
                p.y.clamp(0.0, self.image_size.height),
            )
        };
        let inside_img = |p: Point| {
            p.x >= 0.0
                && p.x <= self.image_size.width
                && p.y >= 0.0
                && p.y <= self.image_size.height
        };
        if let iced::Event::Mouse(m) = event {
            match m {
                mouse::Event::ButtonPressed(mouse::Button::Left) => {
                    if let Some(p) = cursor.position_in(bounds) {
                        let img = to_img(p);
                        if inside_img(img) {
                            return Some(iced::widget::Action::publish(AnnotatorMessage::Pressed(
                                img,
                            )));
                        }
                        return None;
                    }
                }
                mouse::Event::CursorMoved { .. } => {
                    if let Some(p) = cursor.position_in(bounds) {
                        return Some(iced::widget::Action::publish(AnnotatorMessage::Moved(
                            clamp_img(to_img(p)),
                        )));
                    }
                }
                mouse::Event::ButtonReleased(mouse::Button::Left) => {
                    if let Some(p) = cursor.position_in(bounds) {
                        return Some(iced::widget::Action::publish(AnnotatorMessage::Released(
                            clamp_img(to_img(p)),
                        )));
                    }
                }
                _ => {}
            }
        }
        None
    }
}

fn draw_ann<F: Fn(Point) -> Point>(
    frame: &mut Frame,
    a: &Annotation,
    to_disp: &F,
    scale: f32,
    redacts: &[(usize, Point, Point)],
    ann_idx: usize,
) {
    let sp = to_disp;
    let sw = (a.width * scale).max(3.0);
    let r = a.color;

    // Skip text/counter if a LATER redact covers its position.
    // (Text always renders on top of shapes in iced — so we manually
    //  hide it if a redact drawn afterward would have covered it.)
    if matches!(a.tool, Tool::Counter | Tool::Text) {
        let p = sp(a.start);
        let covered = redacts.iter().any(|&(ridx, ra, rb)| {
            ridx > ann_idx
                && p.x >= ra.x.min(rb.x)
                && p.x <= ra.x.max(rb.x)
                && p.y >= ra.y.min(rb.y)
                && p.y <= ra.y.max(rb.y)
        });
        if covered {
            return;
        }
    }

    match a.tool {
        Tool::Rect => {
            let p1 = sp(a.start);
            let p2 = sp(a.end);
            let x = p1.x.min(p2.x);
            let y = p1.y.min(p2.y);
            let w = (p2.x - p1.x).abs().max(6.0);
            let h = (p2.y - p1.y).abs().max(6.0);
            frame.fill_rectangle(Point::new(x, y), Size::new(w, sw), r);
            frame.fill_rectangle(Point::new(x, y + h - sw), Size::new(w, sw), r);
            frame.fill_rectangle(Point::new(x, y), Size::new(sw, h), r);
            frame.fill_rectangle(Point::new(x + w - sw, y), Size::new(sw, h), r);
        }
        Tool::SelectText => {
            let p1 = sp(a.start);
            let p2 = sp(a.end);
            let x = p1.x.min(p2.x);
            let y = p1.y.min(p2.y);
            let w = (p2.x - p1.x).abs().max(6.0);
            let h = (p2.y - p1.y).abs().max(6.0);
            frame.fill_rectangle(Point::new(x, y), Size::new(w, sw), r);
            frame.fill_rectangle(Point::new(x, y + h - sw), Size::new(w, sw), r);
            frame.fill_rectangle(Point::new(x, y), Size::new(sw, h), r);
            frame.fill_rectangle(Point::new(x + w - sw, y), Size::new(sw, h), r);
        }
        Tool::Redact => {
            let p1 = sp(a.start);
            let p2 = sp(a.end);
            let x = p1.x.min(p2.x);
            let y = p1.y.min(p2.y);
            let w = (p2.x - p1.x).abs().max(4.0);
            let h = (p2.y - p1.y).abs().max(4.0);
            // Draw redact as a massive black block. It covers other shapes.
            frame.fill_rectangle(Point::new(x, y), Size::new(w, h), Color::BLACK);
        }
        Tool::Arrow => {
            let p1 = sp(a.start);
            let p2 = sp(a.end);
            let dx = p2.x - p1.x;
            let dy = p2.y - p1.y;
            let ang = dy.atan2(dx);
            let hl = (sw * 4.0).max(14.0);
            let spread = 0.45;

            // Arrow shaft (stops slightly before the tip)
            let body_path = canvas::Path::new(|b| {
                b.move_to(p1);
                let bx = p2.x - hl * 0.6 * ang.cos();
                let by = p2.y - hl * 0.6 * ang.sin();
                b.line_to(Point::new(bx, by));
            });
            frame.stroke(
                &body_path,
                canvas::Stroke::default()
                    .with_color(r)
                    .with_width(sw)
                    .with_line_cap(canvas::LineCap::Round),
            );

            // Arrow head (triangle)
            let head_path = canvas::Path::new(|b| {
                b.move_to(p2);
                b.line_to(Point::new(
                    p2.x - hl * (ang - spread).cos(),
                    p2.y - hl * (ang - spread).sin(),
                ));
                b.line_to(Point::new(
                    p2.x - hl * (ang + spread).cos(),
                    p2.y - hl * (ang + spread).sin(),
                ));
                b.close();
            });
            frame.fill(&head_path, r);
        }
        Tool::Text => {
            if a.text.is_empty() {
                return;
            }
            let p = sp(a.start);
            let font_size = (a.font_size * scale).max(8.0);
            let line_height = font_size * 1.2;
            for (i, line) in a.text.lines().enumerate() {
                frame.fill_text(canvas::Text {
                    content: line.to_string(),
                    position: Point::new(p.x, p.y + i as f32 * line_height),
                    color: r,
                    size: iced::Pixels(font_size),
                    ..canvas::Text::default()
                });
            }
        }
        Tool::Counter => {
            let p = sp(a.start);
            let radius = (sw * 3.0).max(14.0);
            let path = canvas::Path::new(|b| {
                b.circle(p, radius);
            });
            frame.fill(&path, r);
            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(Color::WHITE)
                    .with_width(2.5),
            );

            frame.fill_text(canvas::Text {
                content: a.number.to_string(),
                position: p, // Center of the circle
                color: Color::WHITE,
                size: iced::Pixels(radius * 1.2),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        Tool::Ellipse => {
            let p1 = sp(a.start);
            let p2 = sp(a.end);
            let cx = (p1.x + p2.x) / 2.0;
            let cy = (p1.y + p2.y) / 2.0;
            let rx = ((p2.x - p1.x).abs() / 2.0).max(3.0);
            let ry = ((p2.y - p1.y).abs() / 2.0).max(3.0);
            let segments = 32;
            let path = canvas::Path::new(|b| {
                for i in 0..=segments {
                    let theta = (i as f32 / segments as f32) * std::f32::consts::TAU;
                    let x = cx + rx * theta.cos();
                    let y = cy + ry * theta.sin();
                    if i == 0 {
                        b.move_to(Point::new(x, y));
                    } else {
                        b.line_to(Point::new(x, y));
                    }
                }
            });
            frame.stroke(
                &path,
                canvas::Stroke::default().with_color(r).with_width(sw),
            );
        }
        Tool::Pen => {
            if a.points.len() < 2 {
                return;
            }
            let path = canvas::Path::new(|b| {
                b.move_to(sp(a.points[0]));
                for p in &a.points[1..] {
                    b.line_to(sp(*p));
                }
            });
            frame.stroke(
                &path,
                canvas::Stroke::default().with_color(r).with_width(sw),
            );
        }
    }
}

// ── ImageMagick annotation compose ────────────────────────────────────

/// Register the JPEG XL decoder with the `image` crate so that
/// `image::load_from_memory` (and `ImageReader`) can transparently
/// handle `.jxl` input. Safe to call multiple times.
pub fn register_jxl_decoder() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        jxl_image_rs_integration::register_image_decoding_hook();
    });
}

/// Encode PNG to JXL with parametrized effort (cjxl `-e N`).
///
/// Higher effort = smaller file, slower encode:
///   -e 3 → ~2-4s for 4K, ~4MB
///   -e 7 → ~15-30s for 4K, ~3MB
pub fn png_to_jxl_with_effort(input: &Path, output: &Path, effort: u8) -> Result<(), String> {
    let effort_str = effort.to_string();
    if let Ok(status) = std::process::Command::new("cjxl")
        .args(["-d", "0", "-e", &effort_str])
        .arg(input)
        .arg(output)
        .status()
    {
        if status.success() {
            return Ok(());
        }
        eprintln!("[jxl] cjxl -e{} failed; trying magick (lossless)", effort);
    } else {
        crate::dbg_log!("[jxl] cjxl not installed; trying magick (lossless)");
    }
    if let Some(bin) = magick_or_convert() {
        let status = std::process::Command::new(bin)
            .args(crate::overlays::screenshot::MAGICK_LIMITS)
            .args([
                "-quality",
                "100",
                "-define",
                "jxl:lossless=true",
                "-define",
                "jxl:effort=7",
            ])
            .arg(input)
            .arg(output)
            .status()
            .map_err(|e| format!("spawn {bin}: {e}"))?;
        if status.success() {
            return Ok(());
        }
    }
    Err("JXL encode failed (cjxl and magick both failed)".into())
}

/// Encode PNG to JXL at max effort (`-e 7`) — backwards-compat wrapper.
pub fn png_to_jxl(input: &Path, output: &Path) -> Result<(), String> {
    png_to_jxl_with_effort(input, output, 7)
}

fn find_annotation_font() -> Option<String> {
    // Try fc-match first (works on NixOS, Arch, Debian, etc.)
    if let Ok(out) = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", "sans-serif:bold"])
        .output()
    {
        if out.status.success() {
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !path.is_empty() && std::path::Path::new(&path).exists() {
                return Some(path);
            }
        }
    }
    // Fallback: check common font paths
    for p in [
        "/run/current-system/sw/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/run/current-system/sw/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    ] {
        if std::path::Path::new(p).exists() {
            return Some(p.to_string());
        }
    }
    None
}

/// The dragged box of an annotation, as `(left, top, right, bottom)` pixels.
fn ann_bounds(a: &Annotation) -> (i32, i32, i32, i32) {
    let (x1, y1) = (a.start.x as i32, a.start.y as i32);
    let (x2, y2) = (a.end.x as i32, a.end.y as i32);
    (x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2))
}

/// Outline a shape: `-stroke` in `color` at `width`, no fill, then `-draw`
/// the shape.
fn push_outline(args: &mut Vec<String>, color: &str, width: f32, shape: String) {
    args.extend([
        "-stroke".into(),
        color.to_string(),
        "-strokewidth".into(),
        format!("{}", width as i32),
        "-fill".into(),
        "none".into(),
        "-draw".into(),
        shape,
    ]);
}

pub fn compose_annotations(
    source: &Path,
    annotations: &[Annotation],
    out: &Path,
) -> Result<(), String> {
    let Some(bin) = magick_or_convert() else {
        return Err("ImageMagick not installed".into());
    };
    let font_path = find_annotation_font();
    let mut args: Vec<String> = vec![source.to_str().unwrap_or("").into()];
    let color_arg = |c: Color| {
        format!(
            "rgba({},{},{},{})",
            (c.r * 255.0) as u8,
            (c.g * 255.0) as u8,
            (c.b * 255.0) as u8,
            c.a
        )
    };

    for a in annotations {
        match a.tool {
            // SelectText never becomes an annotation; skip it if one is present.
            Tool::SelectText => continue,
            Tool::Rect => {
                let (lx, ty, rx, by) = ann_bounds(a);
                push_outline(
                    &mut args,
                    &color_arg(a.color),
                    a.width,
                    format!("rectangle {},{} {},{}", lx, ty, rx, by),
                );
            }
            Tool::Redact => {
                let (lx, ty, rx, by) = ann_bounds(a);
                args.extend([
                    "-fill".into(),
                    "black".into(),
                    "-stroke".into(),
                    "none".into(),
                    "-draw".into(),
                    format!("rectangle {},{} {},{}", lx, ty, rx, by),
                ]);
            }
            Tool::Arrow => {
                let (x1, y1) = (a.start.x as i32, a.start.y as i32);
                let (x2, y2) = (a.end.x as i32, a.end.y as i32);
                args.extend([
                    "-stroke".into(),
                    color_arg(a.color),
                    "-strokewidth".into(),
                    format!("{}", a.width as i32),
                    "-draw".into(),
                    format!("line {},{} {},{}", x1, y1, x2, y2),
                ]);
                let ang = ((y2 - y1) as f32).atan2((x2 - x1) as f32);
                let hl = (a.width * 4.0).max(12.0);
                let p1x = (x2 as f32 - hl * (ang - 0.5).cos()) as i32;
                let p1y = (y2 as f32 - hl * (ang - 0.5).sin()) as i32;
                let p2x = (x2 as f32 - hl * (ang + 0.5).cos()) as i32;
                let p2y = (y2 as f32 - hl * (ang + 0.5).sin()) as i32;
                args.extend([
                    "-fill".into(),
                    color_arg(a.color),
                    "-stroke".into(),
                    "none".into(),
                    "-draw".into(),
                    format!("polygon {},{} {},{} {},{}", x2, y2, p1x, p1y, p2x, p2y),
                ]);
            }
            Tool::Text => {
                if a.text.is_empty() {
                    continue;
                }
                if let Some(ref fp) = font_path {
                    args.extend(["-font".into(), fp.clone()]);
                }
                args.extend([
                    "-fill".into(),
                    color_arg(a.color),
                    "-stroke".into(),
                    "none".into(),
                    "-pointsize".into(),
                    format!("{}", a.font_size as i32),
                    "-gravity".into(),
                    "NorthWest".into(),
                    "-annotate".into(),
                    format!("+{}+{}", a.start.x as i32, a.start.y as i32),
                    a.text.clone(),
                ]);
            }
            Tool::Counter => {
                let (x, y) = (a.start.x as i32, a.start.y as i32);
                let r = (a.width * 3.0).max(14.0) as i32;
                args.extend([
                    "-fill".into(),
                    color_arg(a.color),
                    "-stroke".into(),
                    "white".into(),
                    "-strokewidth".into(),
                    "2".into(),
                    "-draw".into(),
                    format!("circle {},{} {},{}", x, y, x + r, y),
                ]);
                let font_size = (r as f32 * 1.2).max(12.0);
                let text = a.number.to_string();
                let char_offset_x = (text.len() as f32 * font_size * 0.25) as i32;
                let char_offset_y = (font_size * 0.4) as i32;
                if let Some(ref fp) = font_path {
                    args.extend(["-font".into(), fp.clone()]);
                }
                args.extend([
                    "-fill".into(),
                    "white".into(),
                    "-stroke".into(),
                    "none".into(),
                    "-pointsize".into(),
                    format!("{}", font_size as i32),
                    "-gravity".into(),
                    "NorthWest".into(),
                    "-annotate".into(),
                    format!("+{}+{}", x - char_offset_x, y - char_offset_y),
                    text,
                ]);
            }
            Tool::Ellipse => {
                let (lx, ty, rx, by) = ann_bounds(a);
                push_outline(
                    &mut args,
                    &color_arg(a.color),
                    a.width,
                    format!(
                        "ellipse {},{} {},{} 0,360",
                        (lx + rx) / 2,
                        (ty + by) / 2,
                        (rx - lx) / 2,
                        (by - ty) / 2
                    ),
                );
            }
            Tool::Pen => {
                if a.points.len() < 2 {
                    continue;
                }
                let pts: Vec<String> = a
                    .points
                    .iter()
                    .map(|p| format!("{},{}", p.x as i32, p.y as i32))
                    .collect();
                push_outline(
                    &mut args,
                    &color_arg(a.color),
                    a.width,
                    format!("polyline {}", pts.join(" ")),
                );
            }
        }
    }
    args.push(out.to_str().unwrap_or("").into());
    // Bound ImageMagick resource use against decompression bombs.
    let ok = std::process::Command::new(bin)
        .args(crate::overlays::screenshot::MAGICK_LIMITS)
        .args(&args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return Err(format!("{bin} failed"));
    }
    Ok(())
}

/// PNG bytes for `bytes`, converting with ImageMagick when the source is not
/// PNG. The annotator can open any image, and the save path names files by
/// their format.
fn as_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(bytes.to_vec());
    }
    let bin = magick_or_convert().ok_or("ImageMagick not installed")?;
    let dir = crate::libraries::process::mbs_subdir("mbs-annotator");
    let stamp = crate::libraries::process::random_token();
    let tmp_in = dir.join(format!("mbs-src-{stamp}"));
    let tmp_out = dir.join(format!("mbs-src-{stamp}.png"));
    std::fs::write(&tmp_in, bytes).map_err(|e| format!("write: {e}"))?;
    let ok = std::process::Command::new(bin)
        .args(crate::overlays::screenshot::MAGICK_LIMITS)
        .arg(&tmp_in)
        .arg(&tmp_out)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_file(&tmp_in);
    if !ok {
        let _ = std::fs::remove_file(&tmp_out);
        return Err("magick convert failed".into());
    }
    let out = std::fs::read(&tmp_out).map_err(|e| format!("read: {e}"))?;
    let _ = std::fs::remove_file(&tmp_out);
    Ok(out)
}

/// `~/Pictures/Screenshots`, created when missing.
fn screenshots_dir() -> Result<PathBuf, String> {
    let dir = dirs::picture_dir()
        .unwrap_or_else(|| crate::libraries::process::home_dir().join("Pictures"))
        .join("Screenshots");
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir: {e}"))?;
    Ok(dir)
}

/// `dir/stem.ext`, with `-2`, `-3`, … while the path is taken, so two saves in
/// the same minute keep separate files.
fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut out = dir.join(format!("{stem}.{ext}"));
    let mut dup = 2;
    while out.exists() {
        out = dir.join(format!("{stem}-{dup}.{ext}"));
        dup += 1;
    }
    out
}

/// Put a saved file in the clipboard list under its own name.
fn index_entry(path: &Path) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let _ =
        crate::overlays::clipboard::ClipboardOverlay::add_entry(path, Some(format!("📸 {name}")));
}

/// Save the revealed watermark proof. `reveal` gives PNG bytes; the file is
/// JXL. The proof also goes in the clipboard list and the paste target.
pub fn save_revealed_proof(bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = screenshots_dir()?;
    let stem = format!(
        "Revealed {}",
        chrono::Local::now().format("%Y-%m-%d %H-%M-%S")
    );
    let out = unique_path(&dir, &stem, "jxl");
    let tmp = dir.join(format!(".mbs-reveal-{}.png", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("write: {e}"))?;
    let res = png_to_jxl(&tmp, &out);
    let _ = std::fs::remove_file(&tmp);
    res.map_err(|_| "JXL encode".to_string())?;
    index_entry(&out);
    crate::overlays::clipboard::serve_uri_list(std::slice::from_ref(&out));
    Ok(out)
}

pub fn save_annotated_image(
    source: PathBuf,
    annotations: Vec<Annotation>,
    watermark: Option<String>,
    save_format: ScreenshotSaveFormat,
) -> Result<Vec<PathBuf>, String> {
    let save_dir = screenshots_dir()?;

    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    let time_str = chrono::Local::now().format("%H-%M").to_string();

    let composed_bytes = if annotations.is_empty() {
        std::fs::read(&source).map_err(|e| format!("read source: {e}"))?
    } else {
        let composed_tmp = crate::libraries::process::mbs_subdir("mbs-annotator")
            .join(format!("mbs-composed-{}.png", stamp));
        compose_annotations(&source, &annotations, &composed_tmp)?;
        let bytes = std::fs::read(&composed_tmp).map_err(|e| format!("read composed: {e}"))?;
        let _ = std::fs::remove_file(&composed_tmp);
        bytes
    };

    let mut produced = Vec::new();

    let date_str = chrono::Local::now().format("%Y-%m-%d").to_string();
    let names: Vec<String> = watermark
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            if !s.contains(&date_str) {
                format!("{} {}", s, date_str)
            } else {
                s.to_string()
            }
        })
        .collect();

    // The plate carries the label text. With no label there is nothing to
    // stamp, so the save skips ImageMagick and writes the bytes as they are.
    let plate = !names.is_empty();
    let final_names = if names.is_empty() {
        vec!["Screenshot".to_string()]
    } else {
        names
    };

    for (i, name) in final_names.iter().enumerate() {
        // Stagger multiple saves so cliphist/wl-copy have time to register them
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let safe_name: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();

        let (out_ext, do_jxl, effort) = match save_format {
            ScreenshotSaveFormat::Png => ("png", false, 0u8),
            ScreenshotSaveFormat::JxlFast => ("jxl", true, 3u8),
            ScreenshotSaveFormat::JxlBest => ("jxl", true, 7u8),
        };
        // The label may already carry the date; do not print it twice.
        let stem = if safe_name.contains(&date_str) {
            format!("{} {}", safe_name, time_str)
        } else {
            format!("{} {} {}", safe_name, date_str, time_str)
        };
        let out = unique_path(&save_dir, &stem, out_ext);

        let png_bytes = if plate {
            match crate::overlays::screenshot::watermark::add_plate_watermark(&composed_bytes, name)
            {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("[save] plate FAILED: {e}");
                    continue;
                }
            }
        } else {
            match as_png(&composed_bytes) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("[save] convert FAILED: {e}");
                    continue;
                }
            }
        };

        // Plate output and converted sources are PNG (libjxl isn't an `image`
        // crate feature). Encode to JXL on the way to disk.
        if do_jxl {
            let tmp_png = save_dir.join(format!(".mbs-jxl-{}-{}.png", stamp, i));
            std::fs::write(&tmp_png, &png_bytes).map_err(|e| format!("write tmp png: {e}"))?;
            png_to_jxl_with_effort(&tmp_png, &out, effort)?;
            let jxl_bytes = std::fs::read(&out).map_err(|e| format!("read jxl: {e}"))?;
            let _ = std::fs::remove_file(&tmp_png);
            crate::dbg_log!(
                "[save] {} bytes PNG -> {} bytes JXL (e{}) -> {:?}",
                png_bytes.len(),
                jxl_bytes.len(),
                effort,
                out
            );
        } else {
            std::fs::write(&out, &png_bytes).map_err(|e| format!("write png: {e}"))?;
            crate::dbg_log!("[save] {} bytes PNG -> {:?}", png_bytes.len(), out);
        }

        // Index by reference; URI-list is served once at the end of the loop.
        index_entry(&out);
        crate::dbg_log!("[save] indexed {}", out.display());
        produced.push(out);
    }

    crate::overlays::clipboard::serve_uri_list(&produced);
    Ok(produced)
}
