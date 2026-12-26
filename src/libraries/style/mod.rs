pub mod shape_box;
pub mod slant;

pub use shape_box::{
    angled_hex_card, hex_insets, hex_search_insets, themed_hex_card, AngledHexGeometry, ShapeBox,
    ShapeType, SlantSide,
};
pub use slant::{
    draw_capsule_item, slant_corners, slanted_path, CapsuleItem, SlantAngle, SlantCorners,
};

/// A layer surface paints its own pixels, so it gets no background from iced
/// and white text as the default. Every standalone layer (bar, overlays, tray
/// menus) starts from this style.
pub fn clear_window<S, T>(_state: &S, _theme: &T) -> iced::theme::Style {
    iced::theme::Style {
        background_color: iced::Color::TRANSPARENT,
        text_color: iced::Color::WHITE,
    }
}

/// Scrollbar style shared by the overlays: stacked dark blocks as the track,
/// purple lit blocks as the thumb, and a yellow outline on the thumb.
pub fn overlay_scroll_style(
    theme: &crate::libraries::config::theme::ShellTheme,
) -> impl Fn(&iced::Theme, iced::widget::scrollable::Status) -> iced::widget::scrollable::Style + 'static
{
    let rail_col = iced::Color::from_rgb8(15, 15, 15);
    let edge = theme.border;
    let lit = crate::libraries::config::theme::hex_to_color(&theme.palette.base0d);
    let tip = theme.text;
    move |t, s| {
        let mut style = iced::widget::scrollable::default(t, s);
        let rail = iced::widget::scrollable::Rail {
            background: Some(iced::Background::Color(rail_col)),
            border: iced::Border {
                color: edge,
                width: 1.2,
                radius: 2.0.into(),
            },
            scroller: iced::widget::scrollable::Scroller {
                background: iced::Background::Color(lit),
                border: iced::Border {
                    color: tip,
                    width: 1.0,
                    radius: 2.0.into(),
                },
            },
        };
        style.vertical_rail = rail;
        style.horizontal_rail = rail;
        style
    }
}

/// No vertical padding, the same inset left and right. Overlay cards inset
/// their header, body and footer rows this way.
pub fn inset_x(inset: f32) -> iced::Padding {
    iced::Padding {
        top: 0.0,
        right: inset,
        bottom: 0.0,
        left: inset,
    }
}

/// No horizontal padding, a different inset top and bottom. Overlay cards use
/// this to keep their content clear of the angled top and bottom cuts.
pub fn inset_top_bottom(top: f32, bottom: f32) -> iced::Padding {
    iced::Padding {
        top,
        right: 0.0,
        bottom,
        left: 0.0,
    }
}

/// No horizontal padding, the same inset top and bottom.
pub fn inset_y(inset: f32) -> iced::Padding {
    iced::Padding {
        top: inset,
        right: 0.0,
        bottom: inset,
        left: 0.0,
    }
}

/// The same colour at `alpha` of its own opacity. A dropdown fades its whole
/// tree at once, so every row reads this instead of writing the closure out.
pub fn fade(alpha: f32) -> impl Fn(iced::Color) -> iced::Color + Copy {
    move |c: iced::Color| iced::Color {
        a: c.a * alpha,
        ..c
    }
}

/// Line height of a text row, as a multiple of the font size. Iced lays a line
/// out taller than its glyph size, and the row heights here have to match it or
/// a row is clipped by the one under it.
pub const LINE_HEIGHT: f32 = 1.32;

/// Height of `lines` lines of text at `size`.
pub fn line_h(size: f32, lines: usize) -> f32 {
    (size * LINE_HEIGHT).ceil() * lines as f32
}

/// Space above the first row of a dropdown and below its last one.
pub const V_PAD: f32 = 14.0;
/// Space between a dropdown's rows.
pub const GAP: f32 = 8.0;
/// Height of a dropdown's header row: one line of its title, plus its box.
pub fn header_h(fs: u16) -> f32 {
    fs as f32 + 16.0
}

/// Height of one line of text in a row: the line plus its box.
pub fn text_row_h(fs: u16) -> f32 {
    fs as f32 + 8.0
}

/// The dropdowns' small print size: two steps under the row text, but never
/// too small to read.
pub fn small_fs(fs: u16) -> u16 {
    fs.saturating_sub(2).max(10)
}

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

pub fn flat_btn(_t: &iced::Theme, _s: iced::widget::button::Status) -> iced::widget::button::Style {
    iced::widget::button::Style {
        background: None,
        ..Default::default()
    }
}

/// The small "✕" button that dismisses an overlay or removes a row.
/// Size, padding and colour stay per-call so headers and dense rows keep
/// their own rhythm while the glyph and the flat style stay in one place.
pub fn close_button<'a, M: Clone + 'a>(
    message: M,
    size: f32,
    padding: [f32; 2],
    color: iced::Color,
) -> iced::Element<'a, M> {
    iced::widget::button(iced::widget::text("✕").size(size).bold().color(color))
        .on_press(message)
        .padding(padding)
        .style(flat_btn)
        .into()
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

fn box_style(
    bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: bg.map(iced::Background::Color),
        border: iced::Border {
            color: border,
            width,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

/// Container with an optional fill, a border, and rounded corners.
pub fn opt_box(
    bg: Option<iced::Color>,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    move |_t| box_style(bg, border, width, radius)
}

pub fn bordered_box(
    bg: iced::Color,
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    opt_box(Some(bg), border, width, radius)
}

/// Borderless filled container; `radius` still rounds the fill.
pub fn fill_box(
    bg: iced::Color,
    radius: f32,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    opt_box(Some(bg), iced::Color::TRANSPARENT, 0.0, radius)
}

/// Transparent container with just a border outline.
pub fn border_box(
    border: iced::Color,
    width: f32,
    radius: f32,
) -> impl Fn(&iced::Theme) -> iced::widget::container::Style {
    opt_box(None, border, width, radius)
}

/// Text input with a border that thickens and takes the accent colour when focused.
pub fn framed_input(
    bg: iced::Color,
    border: iced::Color,
    focus: iced::Color,
    width: f32,
    focus_width: f32,
    radius: f32,
    muted: iced::Color,
    text: iced::Color,
    selection: iced::Color,
) -> impl Fn(&iced::Theme, iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    move |_t, status| {
        let focused = matches!(status, iced::widget::text_input::Status::Focused { .. });
        iced::widget::text_input::Style {
            background: iced::Background::Color(bg),
            border: iced::Border {
                color: if focused { focus } else { border },
                width: if focused { focus_width } else { width },
                radius: radius.into(),
            },
            icon: muted,
            placeholder: muted,
            value: text,
            selection,
        }
    }
}

/// Transparent, borderless text input meant to sit on a shaped background.
pub fn bare_input(
    icon: iced::Color,
    text: iced::Color,
    selection: iced::Color,
) -> impl Fn(&iced::Theme, iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    move |_t, _s| iced::widget::text_input::Style {
        background: iced::Background::Color(iced::Color::TRANSPARENT),
        border: iced::Border::default(),
        icon,
        placeholder: icon,
        value: text,
        selection,
    }
}

/// Square-handled slider: `fg` fills the played rail and handle, `bg` the rest.
/// `border`/`border_width` accent the rail and handle outline (width 0 = none).
pub fn slider_style(
    fg: iced::Color,
    bg: iced::Color,
    border: iced::Color,
    border_width: f32,
) -> impl Fn(&iced::Theme, iced::widget::slider::Status) -> iced::widget::slider::Style {
    move |_t, _s| iced::widget::slider::Style {
        rail: iced::widget::slider::Rail {
            backgrounds: (iced::Background::Color(fg), iced::Background::Color(bg)),
            width: 2.0,
            border: iced::Border {
                color: border,
                width: border_width,
                radius: 2.0.into(),
            },
        },
        handle: iced::widget::slider::Handle {
            shape: iced::widget::slider::HandleShape::Rectangle {
                width: 10,
                border_radius: 0.0.into(),
            },
            background: iced::Background::Color(fg),
            border_color: border,
            border_width,
        },
    }
}
