use iced::widget::{button, container, text, tooltip, MouseArea, Row, Stack};
use iced::{Alignment, Color, Element, Length};

use super::{label, CapsuleAction};
use crate::bar::tray::watcher::TrayIconHandle;
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{ShapeBox, ShapeType, SlantSide};
use crate::libraries::style::TextExt;
use crate::libraries::style::{bordered_box, hover_btn_text};

pub(super) fn render<'a, Message: 'a>(
    theme: &ShellTheme,
    region: &str,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let arrow = match region {
        "left" => "\u{25B6}",
        "right" => "\u{25C0}",
        _ => "\u{25BC}",
    };
    let elem = label::<Message>(
        vec![(arrow.to_string(), theme.text)],
        theme.font_size_normal,
    );
    (elem, CapsuleAction::ToggleTrayExpanded, theme.text)
}

pub(crate) fn render_expanded<'a, Message: 'static + Clone>(
    items: &[crate::bar::tray::TrayItem],
    theme: &ShellTheme,
    settings: &ShellSettings,
    slant_left: SlantSide,
    slant_right: SlantSide,
    region: &str,
    display_width: f32,
    on_action: impl Fn(CapsuleAction) -> Message + 'static + Copy,
) -> Element<'a, Message> {
    let icon_size = settings.bar.tray_icon_size.max(16) as f32;
    let fallback_bg = theme.surface_alt;
    let fallback_border = theme.border;
    let fallback_fg = theme.text;
    let icon_pad = 4.0_f32;
    let icon_slot = icon_size + icon_pad * 2.0;
    let close_slot = 24.0_f32;
    let spacing = 4.0_f32;

    let shown = items.len().min(8);
    // `display_width` already carries the slant allowance for its contents, so
    // the pill is drawn exactly as wide as the slot it gets: padding it again
    // here pushed the last capsule past the bar's right edge.
    let bounding_w = display_width;
    let show_icons = display_width > settings.bar.tray_width as f32 + 3.0;

    let hover_bg = theme.surface_alt;
    let fg = theme.text;

    let close_arrow = match region {
        "left" => "◀",
        "right" => "▶",
        _ => "▲",
    };
    let close_btn = button(text(close_arrow).size(16).color(theme.text))
        .on_press(on_action(CapsuleAction::ToggleTrayExpanded))
        .padding(0)
        .width(Length::Fixed(close_slot))
        .height(Length::Fixed(close_slot))
        .style(hover_btn_text(
            None,
            Some(hover_bg),
            iced::Color::TRANSPARENT,
            0.0,
            4.0,
            fg,
            fg,
        ));

    let mk_fallback = |item: &crate::bar::tray::TrayItem| -> Element<'a, Message> {
        let initial = item
            .title
            .chars()
            .next()
            .or_else(|| item.id.chars().next())
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        container(
            text(initial)
                .size(icon_size * 0.6)
                .color(fallback_fg)
                .bold(),
        )
        .width(Length::Fixed(icon_size))
        .height(Length::Fixed(icon_size))
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(bordered_box(fallback_bg, fallback_border, 1.0, 4.0))
        .into()
    };

    let mut icons_row = Row::new().spacing(spacing).align_y(Alignment::Center);
    for item in items.iter().take(shown) {
        let icon_elem: Element<'a, Message> = match &item.icon_handle {
            Some(TrayIconHandle::Svg(handle)) => iced::widget::svg(handle.clone())
                .width(Length::Fixed(icon_size))
                .height(Length::Fixed(icon_size))
                .into(),
            Some(TrayIconHandle::Rgba(handle)) => iced::widget::image(handle.clone())
                .width(Length::Fixed(icon_size))
                .height(Length::Fixed(icon_size))
                .into(),
            None => mk_fallback(item),
        };

        let activate_item = item.clone();
        let ctx_item = item.clone();

        let icon_box = container(icon_elem)
            .padding(icon_pad)
            .center_x(Length::Fixed(icon_slot))
            .center_y(Length::Fixed(icon_slot));

        let clickable = MouseArea::new(icon_box)
            .on_press(on_action(CapsuleAction::TrayActivate(activate_item)))
            .on_right_press(on_action(CapsuleAction::TrayContextMenu(ctx_item)));

        let interactive: Element<'a, Message> = if !item.tooltip.is_empty() {
            let tt_text = item.tooltip.clone();
            let tt_bg = theme.surface_alt;
            let tt_fg = theme.text;
            let tt_border = theme.border;
            tooltip(
                clickable,
                container(text(tt_text).size(11).color(tt_fg))
                    .padding(6)
                    .style(bordered_box(tt_bg, tt_border, 1.0, 4.0)),
                tooltip::Position::Bottom,
            )
            .into()
        } else {
            clickable.into()
        };

        icons_row = icons_row.push(interactive);
    }

    let pad_x = theme.slant_width.round() as u16;
    let mut content = if region == "right" {
        let mut r = Row::new().spacing(spacing).align_y(Alignment::Center);
        if show_icons {
            r = r.push(icons_row);
        }
        r = r.push(close_btn);
        r
    } else {
        let mut r = Row::new().spacing(spacing).align_y(Alignment::Center);
        r = r.push(close_btn);
        if show_icons {
            r = r.push(icons_row);
        }
        r
    }
    .padding([0, pad_x]);
    if items.is_empty() {
        content = content.push(
            container(text("Empty").size(11).color(theme.muted))
                .width(Length::Fixed(bounding_w - pad_x as f32 * 2.0))
                .center_x(Length::Fill)
                .clip(true),
        );
    }

    let shape_type = ShapeType::Slant {
        left: slant_left,
        right: slant_right,
    };

    let background_shape = ShapeBox::new()
        .shape(shape_type)
        .background(if crate::bar::background::enabled(settings) {
            crate::bar::background::capsule_fill(theme)
        } else {
            theme.background
        })
        .border(theme.text, theme.control_border_width)
        .slant_width(theme.slant_width)
        .size(Length::Fixed(bounding_w), Length::Fill);

    container(
        Stack::new().push(background_shape.view()).push(
            container(content)
                .width(Length::Fixed(bounding_w))
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        ),
    )
    .width(Length::Fixed(bounding_w))
    .clip(true)
    .into()
}
