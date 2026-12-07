pub mod shape_box;

pub use shape_box::{angled_hex_card, AngledHexGeometry, ShapeBox, ShapeType, SlantSide};

/// Shell font family. Matches `fontFamily` in the QML build (Shapes.qml / Theme.qml).
pub const SHELL_FAMILY: &str = "Fira Code";

/// Build a `Font` using the shell family at the given weight.
pub fn shell_font(weight: iced::font::Weight) -> iced::Font {
    iced::Font {
        family: iced::font::Family::Name(SHELL_FAMILY),
        weight,
        ..Default::default()
    }
}

pub trait TextExt {
    fn bold(self) -> Self;
    fn shell(self) -> Self;
}

impl<'a, Theme, Renderer> TextExt for iced::widget::Text<'a, Theme, Renderer>
where
    Theme: iced::widget::text::Catalog + 'a,
    Renderer: iced::advanced::text::Renderer,
    Renderer::Font: From<iced::Font>,
{
    fn bold(self) -> Self {
        self.font(shell_font(iced::font::Weight::Bold))
    }
    fn shell(self) -> Self {
        self.font(shell_font(iced::font::Weight::Normal))
    }
}

pub fn flat_btn(
    _t: &iced::Theme,
    _s: iced::widget::button::Status,
) -> iced::widget::button::Style {
    iced::widget::button::Style {
        background: None,
        ..Default::default()
    }
}

fn btn_style(
    bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
    text: Option<iced::Color>,
) -> iced::widget::button::Style {
    let mut style = iced::widget::button::Style {
        background: bg.map(iced::Background::Color),
        border: iced::Border {
            color: border,
            width,
            radius: radius.into(),
        },
        ..Default::default()
    };
    if let Some(text) = text {
        style.text_color = text;
    }
    style
}

pub fn opt_btn(
    bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_t, _s| btn_style(bg, border, width, radius, None)
}

/// Like [`opt_btn`], but also sets the button's text colour.
pub fn opt_btn_text(
    bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
    text: iced::Color,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_t, _s| btn_style(bg, border, width, radius, Some(text))
}

fn status_style(
    bg: Option<iced::Color>,
    hover_bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
    text: Option<iced::Color>,
    hover_text: Option<iced::Color>,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let hovered = matches!(
        status,
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
    );
    let (bg, text) = if hovered {
        (hover_bg, hover_text)
    } else {
        (bg, text)
    };
    btn_style(bg, border, width, radius, text)
}

/// Button whose background changes while hovered or pressed.
pub fn hover_btn(
    bg: Option<iced::Color>,
    hover_bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_t, status| status_style(bg, hover_bg, border, width, radius, None, None, status)
}

/// Like [`hover_btn`], but also switches the text colour while hovered or pressed.
pub fn hover_btn_text(
    bg: Option<iced::Color>,
    hover_bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
    text: iced::Color,
    hover_text: iced::Color,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_t, status| {
        status_style(
            bg,
            hover_bg,
            border,
            width,
            radius,
            Some(text),
            Some(hover_text),
            status,
        )
    }
}

pub fn solid_btn(
    bg: iced::Color,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    opt_btn(Some(bg), border, width, radius)
}

pub fn bordered_box(
    bg: iced::Color,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_t| iced::widget::container::Style {
        background: Some(iced::Background::Color(bg)),
        border: iced::Border {
            color: border,
            width,
            radius: radius.into(),
        },
        ..Default::default()
    }
}
