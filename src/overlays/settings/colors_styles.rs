use super::*;
use crate::libraries::style::flat_btn;
use crate::libraries::style::shape_box::{box_cut, hex_box};
use iced::widget::column;

impl SettingsOverlay {
    pub(super) fn view_colors_styles<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let scale_sz = font_scaler(theme);
        let cut = box_cut(theme.scale);
        let slots = [
            (
                "base00",
                "Primary Background",
                &settings.overlay.palette.base00,
            ),
            (
                "base01",
                "Surface Alternate",
                &settings.overlay.palette.base01,
            ),
            (
                "base02",
                "Selection / Row Highlight",
                &settings.overlay.palette.base02,
            ),
            (
                "base03",
                "Outer Bar & Card Border",
                &settings.overlay.palette.base03,
            ),
            (
                "base05",
                "Primary Accent / Text",
                &settings.overlay.palette.base05,
            ),
            (
                "base08",
                "Danger / Alert Red",
                &settings.overlay.palette.base08,
            ),
            (
                "base09",
                "Warning / Orange",
                &settings.overlay.palette.base09,
            ),
            (
                "base0c",
                "Success / Green",
                &settings.overlay.palette.base0c,
            ),
            (
                "base0d",
                "Focus / Blue Accent",
                &settings.overlay.palette.base0d,
            ),
        ];

        let preset_colors = [
            "#0f0f0f", "#003399", "#f7f700", "#ff5555", "#04f100", "#675ddb", "#fabd2f", "#38fedc",
            "#ffffff",
        ];

        // ── Left column: palette row cards ───────────────────────────
        let mut palette_col = column![
            text("🎨 PALETTE & SYSTEM ACCENT COLORS")
                .size((scale_sz(0.95)) as f32)
                .bold()
                .color(theme.success),
            text("Click a swatch to edit its color on the right. Type any valid hex, or pick a preset.")
                .size((scale_sz(0.62)) as f32)
                .color(theme.muted),
        ]
        .spacing(6.0 * theme.scale)
        .width(Length::Fill);

        for (idx, (slot, name, current_hex)) in slots.iter().enumerate() {
            let slot = slot.to_string();
            let name = *name;
            let current_hex = *current_hex;
            let swatch_col = hex_to_color(current_hex);
            let is_active = idx == self.palette_picker_slot;
            let swatch_border = if is_active {
                theme.success
            } else {
                Color::WHITE
            };
            let swatch_width = if is_active { 2.5 } else { 1.5 };

            let swatch_box = button(hex_box(
                text(""),
                swatch_col,
                swatch_border,
                swatch_width,
                cut,
                iced::Padding::from([0.0, 0.0]),
                Length::Fixed(26.0 * theme.scale),
                Length::Fixed(26.0 * theme.scale),
            ))
            .on_press(SettingsMessage::PaletteSelect(idx))
            .padding(0.0)
            .style(flat_btn);

            let slot_for_input = slot.clone();
            let input_hex = self
                .palette_hex_draft
                .as_ref()
                .filter(|(draft_idx, _)| *draft_idx == idx)
                .map(|(_, draft)| draft.as_str())
                .unwrap_or(current_hex);
            let input = text_input("#ffffff", input_hex)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(move |h| SettingsMessage::ColorChanged(slot_for_input.clone(), h))
                .padding(5.0 * theme.scale)
                .size((scale_sz(0.68)) as f32)
                .width(Length::Fixed(110.0 * theme.scale))
                .style(overlay_input_style(theme));

            let mut swatches_row = row![].spacing(3.0 * theme.scale).align_y(Alignment::Center);
            for p_hex in preset_colors {
                let p_val = hex_to_color(p_hex);
                let p_str = p_hex.to_string();
                let s_clone = slot.clone();
                let p_btn = button(hex_box(
                    text(""),
                    p_val,
                    Color::TRANSPARENT,
                    0.0,
                    cut,
                    iced::Padding::from([0.0, 0.0]),
                    Length::Fixed(14.0 * theme.scale),
                    Length::Fixed(14.0 * theme.scale),
                ))
                .on_press(SettingsMessage::ColorChanged(s_clone, p_str))
                .padding(1.5 * theme.scale)
                .style(flat_btn);
                swatches_row = swatches_row.push(p_btn);
            }

            let row_content = row![
                swatch_box,
                input,
                swatches_row,
                text(name)
                    .size((scale_sz(0.72)) as f32)
                    .bold()
                    .color(theme.text),
                row![].width(Length::Fill),
                text(slot.clone())
                    .size((scale_sz(0.55)) as f32)
                    .color(theme.muted),
            ]
            .spacing(10.0 * theme.scale)
            .align_y(Alignment::Center);

            let row_card = hex_box(
                row_content,
                Color::from_rgb8(18, 20, 26),
                if is_active {
                    theme.success
                } else {
                    theme.border
                },
                if is_active { 2.5 } else { 1.5 },
                cut,
                Padding::from([6.0 * theme.scale, 10.0 * theme.scale]),
                Length::Fill,
                Length::Shrink,
            );

            palette_col = palette_col.push(row_card);
        }

        // ── Right column: selected color editor ───────────────────────
        let sel_idx = self.palette_picker_slot.min(slots.len().saturating_sub(1));
        let (sel_slot, sel_name, sel_hex) = slots[sel_idx];
        let sel_slot = sel_slot.to_string();
        let sel_col = hex_to_color(sel_hex);
        let (_, cur_sat, cur_val) = color_picker::hex_hsv(sel_hex);
        let picker = color_picker::ColorPicker {
            target: color_picker::PickerTarget::Palette(sel_idx),
            hue: self.palette_picker_hue,
            sat: cur_sat,
            val: cur_val,
            scale: theme.scale,
            border: theme.border,
        };

        let preview = hex_box(
            text(""),
            sel_col,
            theme.success,
            2.5,
            cut,
            iced::Padding::from([0.0, 0.0]),
            Length::Fixed(40.0 * theme.scale),
            Length::Fixed(40.0 * theme.scale),
        );

        let sel_slot_for_input = sel_slot.clone();
        let sel_input_hex = self
            .palette_hex_draft
            .as_ref()
            .filter(|(draft_idx, _)| *draft_idx == sel_idx)
            .map(|(_, draft)| draft.as_str())
            .unwrap_or(sel_hex);
        let sel_input = text_input("#ffffff", sel_input_hex)
            .font(shell_font(iced::font::Weight::Normal))
            .on_input(move |h| SettingsMessage::ColorChanged(sel_slot_for_input.clone(), h))
            .padding(5.0 * theme.scale)
            .size((scale_sz(0.72)) as f32)
            .width(Length::Fixed(140.0 * theme.scale))
            .style(overlay_input_style(theme));

        let mut sel_presets = column![text("Presets:")
            .size((scale_sz(0.65)) as f32)
            .bold()
            .color(theme.text)]
        .spacing(4.0 * theme.scale);
        let mut preset_grid: Vec<Element<'a, SettingsMessage>> = Vec::new();
        for chunk in preset_colors.chunks(2) {
            let mut r = row![].spacing(4.0 * theme.scale).align_y(Alignment::Center);
            for p_hex in chunk {
                let p_val = hex_to_color(p_hex);
                let p_str = p_hex.to_string();
                let s_clone = sel_slot.clone();
                let p_btn: Element<'a, SettingsMessage> = button(hex_box(
                    text(""),
                    p_val,
                    if p_hex.eq_ignore_ascii_case("#0f0f0f") {
                        Color::WHITE
                    } else {
                        Color::TRANSPARENT
                    },
                    if p_hex.eq_ignore_ascii_case("#0f0f0f") {
                        1.0
                    } else {
                        0.0
                    },
                    cut,
                    iced::Padding::from([0.0, 0.0]),
                    Length::Fixed(20.0 * theme.scale),
                    Length::Fixed(20.0 * theme.scale),
                ))
                .on_press(SettingsMessage::ColorChanged(s_clone, p_str))
                .padding(1.5 * theme.scale)
                .style(flat_btn)
                .into();
                r = r.push(p_btn);
            }
            preset_grid.push(r.into());
        }
        for r in preset_grid {
            sel_presets = sel_presets.push(r);
        }

        let picker_row = row![picker.view(), column![sel_presets].spacing(0.0),]
            .spacing(16.0 * theme.scale)
            .align_y(Alignment::Start);

        let selected_card = settings_card(
            column![
                row![
                    text("SELECTED COLOR")
                        .size((scale_sz(0.82)) as f32)
                        .bold()
                        .color(theme.success),
                    row![].width(Length::Fill),
                    text(sel_slot.clone())
                        .size((scale_sz(0.55)) as f32)
                        .color(theme.muted),
                ]
                .align_y(Alignment::Center),
                row![
                    preview,
                    sel_input,
                    text(sel_name)
                        .size((scale_sz(0.72)) as f32)
                        .bold()
                        .color(theme.text),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
                picker_row,
                text("Changes save live in real time.")
                    .size((scale_sz(0.55)) as f32)
                    .color(theme.muted),
            ]
            .spacing(8.0 * theme.scale)
            .width(Length::Fill),
            theme,
        );

        let border_card = settings_card(
            column![
                text("BORDER WIDTHS")
                    .size((scale_sz(0.82)) as f32)
                    .bold()
                    .color(theme.success),
                slider_row!(
                    "Window & Card Border Width",
                    format!("{}px", settings.bar.global_border_width as u32),
                    theme,
                    0.72,
                    1..=10,
                    settings.bar.global_border_width as u32,
                    SettingsMessage::BorderWidth,
                ),
                slider_row!(
                    "Control / Button Border Width",
                    format!("{}px", settings.bar.control_border_width as u32),
                    theme,
                    0.72,
                    1..=8,
                    settings.bar.control_border_width as u32,
                    SettingsMessage::ControlBorderWidth,
                ),
            ]
            .spacing(10.0 * theme.scale)
            .width(Length::Fill),
            theme,
        );

        let right_col = column![selected_card, border_card]
            .spacing(10.0 * theme.scale)
            .width(Length::FillPortion(3));

        let palette_col = palette_col.width(Length::FillPortion(4));

        tab_scroll(
            column![row![palette_col, right_col]
                .spacing(16.0 * theme.scale)
                .align_y(Alignment::Start)
                .width(Length::Fill)]
            .width(Length::Fill),
            settings,
            theme,
        )
    }
}
