use super::*;
use iced::widget::column;

impl SettingsOverlay {
    pub(super) fn view_hardware<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let base_sz = theme.font_size_overlay;
        let scale_sz = |factor: f32| -> u16 { ((base_sz as f32) * factor).round().max(9.0) as u16 };
        let mut gpu_col = column![text("🎮 GPU ALERT THRESHOLDS & MONITORING")
            .size((scale_sz(0.95)) as f32)
            .bold()
            .color(theme.success),]
        .spacing(12.0 * theme.scale)
        .width(Length::Fill);

        // ── Renderer ──────────────────────────────────────
        // Which backend and GPU the shell draws with. Both are fixed when
        // the process starts, so a change here restarts the bar.
        let mut renderer_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center)
            .push(
                text("Renderer:")
                    .size((scale_sz(0.8)) as f32)
                    .bold()
                    .color(theme.text),
            );
        for (value, label) in [("auto", "Auto (GPU)"), ("wgpu", "GPU only"), ("cpu", "CPU")] {
            renderer_row = renderer_row.push(select_pill(
                label,
                settings.overlay.render_mode == value,
                scale_sz(0.68) as f32,
                [4, 12],
                theme,
                SettingsMessage::SelectRenderMode(value.to_string()),
            ));
        }
        gpu_col = gpu_col.push(renderer_row);

        let mut device_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center)
            .push(
                text("Render GPU:")
                    .size((scale_sz(0.8)) as f32)
                    .bold()
                    .color(theme.text),
            )
            .push(select_pill(
                "Auto",
                settings.overlay.render_gpu.is_empty(),
                scale_sz(0.68) as f32,
                [4, 12],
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
                scale_sz(0.68) as f32,
                [4, 12],
                theme,
                SettingsMessage::SelectRenderGpu(key),
            ));
        }
        gpu_col = gpu_col.push(device_row);
        gpu_col = gpu_col.push(
            text("Applies to the bar and its overlays after a restart; CPU uses tiny-skia.")
                .size((scale_sz(0.68)) as f32)
                .color(theme.muted),
        );

        gpu_col = gpu_col.push(
            text("CPU & RAM WARNINGS")
                .size((scale_sz(0.85)) as f32)
                .bold()
                .color(theme.success),
        );

        gpu_col = gpu_col.push(
            row![
                labeled_slider(
                    "CPU Temp Warning (°C)",
                    format!("{}°C", settings.hardware.cpu_temp_warn),
                    theme,
                    0.72,
                    slider(
                        40..=95,
                        settings.hardware.cpu_temp_warn,
                        SettingsMessage::CpuTempWarn
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "CPU Temp Danger (°C)",
                    format!("{}°C", settings.hardware.cpu_temp_danger),
                    theme,
                    0.72,
                    slider(
                        50..=105,
                        settings.hardware.cpu_temp_danger,
                        SettingsMessage::CpuTempDanger
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(16.0 * theme.scale),
        );

        gpu_col = gpu_col.push(
            row![
                labeled_slider(
                    "CPU Usage Warning (%)",
                    format!("{}%", settings.hardware.cpu_usage_warn),
                    theme,
                    0.72,
                    slider(
                        10..=99,
                        settings.hardware.cpu_usage_warn,
                        SettingsMessage::CpuUsageWarn
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "CPU Usage Danger (%)",
                    format!("{}%", settings.hardware.cpu_usage_danger),
                    theme,
                    0.72,
                    slider(
                        20..=100,
                        settings.hardware.cpu_usage_danger,
                        SettingsMessage::CpuUsageDanger
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(16.0 * theme.scale),
        );

        gpu_col = gpu_col.push(
            row![
                labeled_slider(
                    "RAM Remaining Warning (GiB)",
                    format!("{} GiB", settings.hardware.ram_warn_gib),
                    theme,
                    0.72,
                    slider(
                        1..=32,
                        settings.hardware.ram_warn_gib,
                        SettingsMessage::RamWarnGib
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
                labeled_slider(
                    "RAM Remaining Danger (GiB)",
                    format!("{} GiB", settings.hardware.ram_danger_gib),
                    theme,
                    0.72,
                    slider(
                        1..=32,
                        settings.hardware.ram_danger_gib,
                        SettingsMessage::RamDangerGib
                    )
                    .width(Length::Fill),
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(16.0 * theme.scale),
        );

        gpu_col = gpu_col.push(
            text("Active GPU (shown in top bar)")
                .size((scale_sz(0.8)) as f32)
                .bold()
                .color(theme.text),
        );

        let mut selector_row: iced::widget::Row<'a, SettingsMessage> = iced::widget::Row::new()
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center);

        if self.detected_gpus.is_empty() {
            selector_row = selector_row.push(
                text("No GPUs detected")
                    .size((scale_sz(0.72)) as f32)
                    .color(theme.text),
            );
        } else {
            for gpu in &self.detected_gpus {
                selector_row = selector_row.push(select_pill(
                    gpu.name.clone(),
                    settings.hardware.gpu_selected_id == gpu.card_id,
                    scale_sz(0.68) as f32,
                    [4, 12],
                    theme,
                    SettingsMessage::SelectGpuId(gpu.card_id.clone()),
                ));
            }
        }
        gpu_col = gpu_col.push(selector_row);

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
            gpu_col = gpu_col.push(
                text(section_label)
                    .size((scale_sz(0.85)) as f32)
                    .bold()
                    .color(theme.success),
            );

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

            gpu_col = gpu_col.push(
                row![
                    labeled_slider(
                        "Temp Warning (°C)",
                        format!("{}°C", th.temp_warn),
                        theme,
                        0.72,
                        slider(40..=95, th.temp_warn, tw_fn).width(Length::Fill),
                    )
                    .width(Length::FillPortion(1)),
                    labeled_slider(
                        "Temp Danger (°C)",
                        format!("{}°C", th.temp_danger),
                        theme,
                        0.72,
                        slider(50..=105, th.temp_danger, td_fn).width(Length::Fill),
                    )
                    .width(Length::FillPortion(1)),
                ]
                .spacing(16.0 * theme.scale),
            );

            gpu_col = gpu_col.push(
                row![
                    labeled_slider(
                        "Free VRAM Warning (GiB)",
                        format!("{} GiB", th.vram_warn),
                        theme,
                        0.72,
                        slider(1..=16, th.vram_warn, vw_fn).width(Length::Fill),
                    )
                    .width(Length::FillPortion(1)),
                    labeled_slider(
                        "Free VRAM Danger (GiB)",
                        format!("{} GiB", th.vram_danger),
                        theme,
                        0.72,
                        slider(0..=8, th.vram_danger, vd_fn).width(Length::Fill),
                    )
                    .width(Length::FillPortion(1)),
                ]
                .spacing(16.0 * theme.scale),
            );
        }

        gpu_col = gpu_col.push(labeled_slider(
            "Hardware Polling Interval (ms)",
            format!("{}ms", settings.hardware.hardware_poll_interval_ms),
            theme,
            0.72,
            slider(
                500..=5000,
                settings.hardware.hardware_poll_interval_ms as u32,
                |v| SettingsMessage::HardwarePollInterval(v as u64),
            )
            .width(Length::Fill),
        ));

        tab_scroll(gpu_col, settings)
    }
}
