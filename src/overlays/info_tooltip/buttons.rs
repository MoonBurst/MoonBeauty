use crate::libraries::style::flat_btn;
use super::*;

pub(super) fn make_slanted_button_styled(
    label: String,
    msg: Message,
    bg: Color,
    fg: Color,
    border: Color,
    border_width: f32,
    slant: f32,
    slant_side: SlantSide,
    fs: u16,
) -> Element<'static, Message> {
    let btn_bg = ShapeBox::new()
        .shape(ShapeType::Slant {
            left: slant_side,
            right: slant_side,
        })
        .background(bg)
        .border(border, border_width)
        .slant_width(slant)
        .size(Length::Fill, Length::Fill);
    Stack::new()
        .push(btn_bg.view())
        .push(
            button(
                container(
                    text(label)
                        .size((fs) as f32)
                        .bold()
                        .color(fg)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
            )
            .on_press(msg)
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(flat_btn),
        )
        .into()
}

/// The row geometry an action button is laid out in.
pub(super) struct ActionRow {
    pub row_h: f32,
    pub total_h: f32,
    pub slant_h: f32,
    pub slant_side: SlantSide,
    pub fs: u16,
}

/// A slanted action button sized to its label: height from the row, width from
/// the glyph count plus the slant, themed colours applied at the tooltip's fade
/// opacity. Shared by the unified and custom tooltips' action rows.
pub(super) fn action_button<'a>(
    label: &str,
    msg: Message,
    t: &ShellTheme,
    alpha: f32,
    row: &ActionRow,
) -> Element<'a, Message> {
    let fade = |color: Color| Color {
        a: color.a * alpha,
        ..color
    };
    let btn_h = (row.row_h - 2.0).max(18.0);
    let btn_slant = row.slant_h * (btn_h / row.total_h.max(1.0));
    let btn_w = ((label.chars().count() as f32) * (row.fs as f32 * 0.58) + btn_slant * 2.0 + 16.0)
        .clamp(48.0, 160.0);
    container(make_slanted_button_styled(
        label.to_string(),
        msg,
        fade(t.background),
        fade(t.text),
        fade(t.text),
        t.control_border_width,
        btn_slant,
        row.slant_side,
        row.fs.saturating_sub(3),
    ))
    .width(Length::Fixed(btn_w))
    .height(Length::Fixed(btn_h))
    .into()
}

pub(super) fn make_slanted_button(
    label: String,
    msg: Message,
    bg: Color,
    fg: Color,
    border: Color,
    slant: f32,
    fs: u16,
) -> Element<'static, Message> {
    make_slanted_button_styled(label, msg, bg, fg, border, 1.0, slant, SlantSide::Left, fs)
}


