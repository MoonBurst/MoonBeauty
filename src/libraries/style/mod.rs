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

pub fn opt_btn(
    bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_t, _s| iced::widget::button::Style {
        background: bg.map(iced::Background::Color),
        border: iced::Border {
            color: border,
            width,
            radius: radius.into(),
        },
        ..Default::default()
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
