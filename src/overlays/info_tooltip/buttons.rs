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
            .style(|_t, _s| button::Style {
                background: None,
                border: iced::Border::default(),
                ..Default::default()
            }),
        )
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


