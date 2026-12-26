//! Shared chrome for the search-and-row overlays. `pass` and `dictionary`
//! both render the same frame: a themed search field, a scrollable column of
//! slanted rows, and a muted footer, all inside the angled hex card.

use iced::widget::{button, column, container, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length, Padding};

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    hex_search_insets, themed_hex_card, ShapeBox, ShapeType, SlantSide,
};
use crate::libraries::style::{
    flat_btn, framed_input, inset_top_bottom, inset_x, overlay_scroll_style,
};

/// Window geometry and edge insets for one list overlay.
pub struct ListFrame {
    win_w: f32,
    win_h: f32,
    cut: f32,
    angle: f32,
    search_inset: f32,
    list_top: f32,
    list_bottom: f32,
    list_side: f32,
}

impl ListFrame {
    pub fn new(settings: &ShellSettings, theme: &ShellTheme, id: &str, w: u32, h: u32) -> Self {
        let (win_w, win_h) = settings.get_window_size(id, w, h);
        let (cut, angle) = (theme.overlay_cut, theme.overlay_angle);
        let (search_inset, list_top, list_bottom, list_side) =
            hex_search_insets(cut, angle, win_w, win_h);
        Self {
            win_w,
            win_h,
            cut,
            angle,
            search_inset,
            list_top,
            list_bottom,
            list_side,
        }
    }
}

/// Search field state shared by both overlays.
pub struct SearchBar<'a, M> {
    pub id: &'static str,
    pub placeholder: &'a str,
    pub value: &'a str,
    pub on_submit: M,
}

/// One clickable slanted row.
pub struct RowItem<'a, M> {
    pub content: Element<'a, M>,
    pub on_press: M,
    pub height: f32,
}

impl ListFrame {
    /// Search field, slanted rows and footer inside the angled hex card.
    pub fn view<'a, M, F>(
        &self,
        theme: &'a ShellTheme,
        search: SearchBar<'a, M>,
        on_input: F,
        rows: Vec<RowItem<'a, M>>,
        footer: &'a str,
    ) -> Element<'a, M>
    where
        M: Clone + 'a + 'static,
        F: Fn(String) -> M + 'a,
    {
        let scale = theme.scale;

        let input = text_input(search.placeholder, search.value)
            .id(search.id)
            .on_input(on_input)
            .on_submit(search.on_submit)
            .padding(Padding {
                top: 12.0,
                right: 24.0,
                bottom: 12.0,
                left: 24.0,
            })
            .size(theme.font_size_overlay as f32)
            .width(Length::Fill)
            .style(framed_input(
                theme.surface_alt,
                theme.border,
                theme.focus,
                theme.control_border_width,
                theme.control_border_width,
                8.0,
                theme.muted,
                theme.text,
                theme.focus,
            ));

        let input_row = container(input)
            .width(Length::Fill)
            .padding(inset_x(self.search_inset));

        let mut list_col = column![].spacing(6.0 * scale).width(Length::Fill);
        for item in rows {
            let bg = ShapeBox::new()
                .shape(ShapeType::Slant {
                    left: SlantSide::Left,
                    right: SlantSide::Left,
                })
                .background(theme.background)
                .border(theme.border, theme.control_border_width)
                .slant_width(8.0)
                .size(Length::Fill, Length::Fixed(item.height));

            let content = container(item.content)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::Center);

            list_col = list_col.push(
                button(Stack::new().push(bg.view()).push(content))
                    .on_press(item.on_press)
                    .padding(0.0)
                    .width(Length::Fill)
                    .height(Length::Fixed(item.height))
                    .style(flat_btn),
            );
        }

        let list_container = container(
            scrollable(list_col)
                .style(overlay_scroll_style(theme))
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: self.list_top,
            right: self.list_side,
            bottom: self.list_bottom,
            left: self.list_side,
        });

        let footer = container(
            text(footer)
                .size(11.0 * scale)
                .color(theme.muted)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill);

        themed_hex_card(
            self.win_w,
            self.win_h,
            self.cut,
            self.angle,
            theme,
            column![input_row, list_container, footer]
                .spacing(12.0 * scale)
                .padding(inset_top_bottom(18.0, 16.0))
                .width(Length::Fill)
                .height(Length::Fill),
        )
    }
}
