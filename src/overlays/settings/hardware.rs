use super::*;
use crate::libraries::style::shape_box::{box_cut, hex_box};
use iced::widget::column;

/// Compact card used on the Hardware tab so every section fits one screen.
fn hw_card<'a>(
    content: impl Into<Element<'a, SettingsMessage>>,
    theme: &ShellTheme,
) -> Element<'a, SettingsMessage> {
    hex_box(
        content,
        Color::from_rgb8(18, 20, 26),
        theme.border,
        1.5,
        box_cut(theme.scale),
        iced::Padding::from([7.0 * theme.scale, 12.0 * theme.scale]),
        iced::Length::Fill,
        iced::Length::Shrink,
    )
}

impl SettingsOverlay {
    pub(super) fn view_hardware<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let scale_sz = font_scaler(theme);
        let sz = |f: f32| scale_sz(f) as f32;
        let gap = 16.0 * theme.scale;

        let mut gpu_col = column![text("🎮 GPU ALERT THRESHOLDS & MONITORING")
            .size(sz(0.92))
            .bold()
            .color(theme.success)]
        .spacing(7.0 * theme.scale)
        .width(Length::Fill);

        // ── Renderer card ─────────────────────────────────
        let mut renderer_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center)
            .push(text("Renderer:").size(sz(0.66)).bold().color(theme.text));
        for (value, label) in [("auto", "Auto (GPU)"), ("wgpu", "GPU only"), ("cpu", "CPU")] {
            renderer_row = renderer_row.push(select_pill(
                label,
                settings.overlay.render_mode == value,
                sz(0.58),
                [3, 10],
                theme,
                SettingsMessage::SelectRenderMode(value.to_string()),
            ));
        }

        let mut device_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center)
            .push(text("Render GPU:").size(sz(0.66)).bold().color(theme.text))
            .push(select_pill(
                "Auto",
                settings.overlay.render_gpu.is_empty(),
                sz(0.58),
                [3, 10],
                theme,
                SettingsMessage::SelectRenderGpu(String::new()),
            ));
        for gpu in &self.detected_gpus {
            let Some(key) = crate::libraries::backend::system::vulkan_device_key(&gpu.card_id)
            else {
                continue;
            };
            device_row = device_row.push(select_pill(
                gpu.name.clone(),
                settings.overlay.render_gpu == key,
                sz(0.58),
                [3, 10],
                theme,
                SettingsMessage::SelectRenderGpu(key),
            ));
        }

        let renderer_card = hw_card(
            column![
                text("RENDERER").size(sz(0.68)).bold().color(theme.success),
                renderer_row,
                device_row,
                text("Applies to the bar and its overlays after a restart; CPU uses tiny-skia.")
                    .size(sz(0.5))
                    .color(theme.muted),
            ]
            .spacing(5.0 * theme.scale)
            .width(Length::Fill),
            theme,
        );

        // ── Active GPU + polling interval card ────────────
        let mut selector_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center);

        if self.detected_gpus.is_empty() {
            selector_row =
                selector_row.push(text("No GPUs detected").size(sz(0.62)).color(theme.text));
        } else {
            for gpu in &self.detected_gpus {
                selector_row = selector_row.push(select_pill(
                    gpu.name.clone(),
                    settings.hardware.gpu_selected_id == gpu.card_id,
                    sz(0.58),
                    [3, 10],
                    theme,
                    SettingsMessage::SelectGpuId(gpu.card_id.clone()),
                ));
            }
        }

        // Poll interval steps in 250 ms. Round old values (e.g. 3007) to the
        // nearest step for the control and label.
        let poll_ms = ((settings.hardware.hardware_poll_interval_ms + 125) / 250) * 250;

        let active_card = hw_card(
            column![
                text("ACTIVE GPU (SHOWN IN TOP BAR)")
                    .size(sz(0.68))
                    .bold()
                    .color(theme.success),
                selector_row,
                labeled_slider(
                    "Hardware Polling Interval",
                    format!("{}ms", poll_ms),
                    theme,
                    0.62,
                    segmented_slider(theme, 500u32..=5000u32, poll_ms as u32, |v| {
                        SettingsMessage::HardwarePollInterval(v as u64)
                    },)
                    .step(250u32)
                    .on_release(SettingsMessage::CommitLive)
                    .width(Length::Fill),
                ),
            ]
            .spacing(5.0 * theme.scale)
            .width(Length::Fill),
            theme,
        );

        gpu_col = gpu_col.push(
            row![
                container(renderer_card).width(Length::FillPortion(2)),
                container(active_card).width(Length::FillPortion(1)),
            ]
            .spacing(gap)
            .width(Length::Fill),
        );

        // ── CPU & RAM warnings card ───────────────────────
        gpu_col = gpu_col.push(hw_card(
            column![
                text("CPU & RAM WARNINGS")
                    .size(sz(0.68))
                    .bold()
                    .color(theme.success),
                row![
                    slider_row!(
                        "CPU Temp Warning (°C)",
                        format!("{}°C", settings.hardware.cpu_temp_warn),
                        theme,
                        0.62,
                        40..=95,
                        settings.hardware.cpu_temp_warn,
                        SettingsMessage::CpuTempWarn,
                    )
                    .width(Length::FillPortion(1)),
                    slider_row!(
                        "CPU Temp Danger (°C)",
                        format!("{}°C", settings.hardware.cpu_temp_danger),
                        theme,
                        0.62,
                        50..=105,
                        settings.hardware.cpu_temp_danger,
                        SettingsMessage::CpuTempDanger,
                    )
                    .width(Length::FillPortion(1)),
                ]
                .spacing(gap),
                row![
                    slider_row!(
                        "CPU Usage Warning (%)",
                        format!("{}%", settings.hardware.cpu_usage_warn),
                        theme,
                        0.62,
                        10..=99,
                        settings.hardware.cpu_usage_warn,
                        SettingsMessage::CpuUsageWarn,
                    )
                    .width(Length::FillPortion(1)),
                    slider_row!(
                        "CPU Usage Danger (%)",
                        format!("{}%", settings.hardware.cpu_usage_danger),
                        theme,
                        0.62,
                        20..=100,
                        settings.hardware.cpu_usage_danger,
                        SettingsMessage::CpuUsageDanger,
                    )
                    .width(Length::FillPortion(1)),
                ]
                .spacing(gap),
                row![
                    slider_row!(
                        "RAM Remaining Warning (GiB)",
                        format!("{} GiB", settings.hardware.ram_warn_gib),
                        theme,
                        0.62,
                        1..=32,
                        settings.hardware.ram_warn_gib,
                        SettingsMessage::RamWarnGib,
                    )
                    .width(Length::FillPortion(1)),
                    slider_row!(
                        "RAM Remaining Danger (GiB)",
                        format!("{} GiB", settings.hardware.ram_danger_gib),
                        theme,
                        0.62,
                        1..=32,
                        settings.hardware.ram_danger_gib,
                        SettingsMessage::RamDangerGib,
                    )
                    .width(Length::FillPortion(1)),
                ]
                .spacing(gap),
            ]
            .spacing(6.0 * theme.scale)
            .width(Length::Fill),
            theme,
        ));

        // ── GPU 0 / GPU 1 cards ───────────────────────────
        for idx in 0usize..2 {
            let th = if idx == 0 {
                &settings.hardware.gpu0
            } else {
                &settings.hardware.gpu1
            };
            let section_label = match self.detected_gpus.get(idx).map(|g| g.name.as_str()) {
                Some(n) => format!("── GPU {}: {} ──", idx, n),
                None => format!("── GPU {} (not detected) ──", idx),
            };

            type WarnFns = (
                fn(u32) -> SettingsMessage,
                fn(u32) -> SettingsMessage,
                fn(u32) -> SettingsMessage,
                fn(u32) -> SettingsMessage,
            );
            let (tw_fn, td_fn, vw_fn, vd_fn): WarnFns = if idx == 0 {
                (
                    SettingsMessage::GpuTempWarn,
                    SettingsMessage::GpuTempDanger,
                    SettingsMessage::GpuVramWarn,
                    SettingsMessage::GpuVramDanger,
                )
            } else {
                (
                    SettingsMessage::Gpu1TempWarn,
                    SettingsMessage::Gpu1TempDanger,
                    SettingsMessage::Gpu1VramWarn,
                    SettingsMessage::Gpu1VramDanger,
                )
            };

            gpu_col = gpu_col.push(hw_card(
                column![
                    text(section_label)
                        .size(sz(0.68))
                        .bold()
                        .color(theme.success),
                    row![
                        slider_row!(
                            "Temp Warning (°C)",
                            format!("{}°C", th.temp_warn),
                            theme,
                            0.62,
                            40..=95,
                            th.temp_warn,
                            tw_fn,
                        )
                        .width(Length::FillPortion(1)),
                        slider_row!(
                            "Temp Danger (°C)",
                            format!("{}°C", th.temp_danger),
                            theme,
                            0.62,
                            50..=105,
                            th.temp_danger,
                            td_fn,
                        )
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(gap),
                    row![
                        slider_row!(
                            "Free VRAM Warning (GiB)",
                            format!("{} GiB", th.vram_warn),
                            theme,
                            0.62,
                            1..=16,
                            th.vram_warn,
                            vw_fn,
                        )
                        .width(Length::FillPortion(1)),
                        slider_row!(
                            "Free VRAM Danger (GiB)",
                            format!("{} GiB", th.vram_danger),
                            theme,
                            0.62,
                            0..=8,
                            th.vram_danger,
                            vd_fn,
                        )
                        .width(Length::FillPortion(1)),
                    ]
                    .spacing(gap),
                ]
                .spacing(6.0 * theme.scale)
                .width(Length::Fill),
                theme,
            ));
        }

        tab_scroll(gpu_col, settings, theme)
    }
}
