use super::*;
use crate::libraries::style::opt_btn;
use iced::widget::column;

impl SettingsOverlay {
    pub(super) fn view_overlays_windows<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let base_sz = theme.font_size_overlay;
        let scale_sz = |factor: f32| -> u16 { ((base_sz as f32) * factor).round().max(9.0) as u16 };

        if matches!(self.browse_mode, Some(BrowseMode::MusicDir)) {
            if let Some(browser) = self.view_in_app_browser(settings, theme) {
                return browser;
            }
        }
        let mut col = column![
            text("🪟 OVERLAY WINDOW SIZING & GEOMETRY")
                .size(base_sz as f32)
                .bold()
                .color(theme.success),
            text("Global dimensions apply to all overlays (unless individually overridden).")
                .size(scale_sz(0.82) as f32)
                .color(theme.text),
        ]
        .spacing(8.0 * theme.scale);

        col = col.push(settings_card(
            labeled_slider(
                "Overlay Window Font Size",
                format!("{}px", settings.bar.overlay_font_size),
                theme,
                0.8,
                slider(11..=32, settings.bar.overlay_font_size as u32, |v| {
                    SettingsMessage::OverlayFontSize(v as u16)
                })
                .width(Length::Fill),
            ),
            theme.border,
        ));

        col = col.push(settings_card(
            column![
                text("⬡ Global Overlay Hexagon Geometry")
                    .size(scale_sz(0.8) as f32)
                    .bold()
                    .color(theme.success),
                row![
                    text("Cut:")
                        .size(scale_sz(0.85) as f32)
                        .bold()
                        .color(theme.text),
                    slider(
                        0..=200,
                        settings.overlay.overlay_cut,
                        SettingsMessage::OverlayCut
                    )
                    .width(Length::Fill),
                    text(format!("{}px", settings.overlay.overlay_cut))
                        .size(scale_sz(0.85) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(56.0 * theme.scale)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
                row![
                    text("Angle:")
                        .size(scale_sz(0.85) as f32)
                        .bold()
                        .color(theme.text),
                    slider(
                        5..=85,
                        settings.overlay.overlay_angle,
                        SettingsMessage::OverlayAngle
                    )
                    .width(Length::Fill),
                    text(format!("{}°", settings.overlay.overlay_angle))
                        .size(scale_sz(0.85) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(42.0 * theme.scale)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
                row![
                    button(text("30°").size(scale_sz(0.85) as f32).bold().color(
                        if settings.overlay.overlay_angle == 30 {
                            theme.success
                        } else {
                            theme.text
                        }
                    ))
                    .on_press(SettingsMessage::OverlayAngle(30))
                    .padding([2.0 * theme.scale, 6.0 * theme.scale])
                    .style(opt_btn(
                        Some(theme.surface_alt),
                        if settings.overlay.overlay_angle == 30 {
                            theme.focus
                        } else {
                            theme.border
                        },
                        1.0,
                        4.0
                    )),
                    button(text("45°").size(scale_sz(0.85) as f32).bold().color(
                        if settings.overlay.overlay_angle == 45 {
                            theme.success
                        } else {
                            theme.text
                        }
                    ))
                    .on_press(SettingsMessage::OverlayAngle(45))
                    .padding([2.0 * theme.scale, 6.0 * theme.scale])
                    .style(opt_btn(
                        Some(theme.surface_alt),
                        if settings.overlay.overlay_angle == 45 {
                            theme.focus
                        } else {
                            theme.border
                        },
                        1.0,
                        4.0
                    )),
                    button(text("60°").size(scale_sz(0.85) as f32).bold().color(
                        if settings.overlay.overlay_angle == 60 {
                            theme.success
                        } else {
                            theme.text
                        }
                    ))
                    .on_press(SettingsMessage::OverlayAngle(60))
                    .padding([2.0 * theme.scale, 6.0 * theme.scale])
                    .style(opt_btn(
                        Some(theme.surface_alt),
                        if settings.overlay.overlay_angle == 60 {
                            theme.focus
                        } else {
                            theme.border
                        },
                        1.0,
                        4.0
                    )),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center)
                .wrap(),
            ]
            .spacing(6.0 * theme.scale),
            theme.border,
        ));

        col = col.push(settings_card(
            column![
                text("📁 Attachment Download Directory")
                    .size(scale_sz(0.8) as f32)
                    .bold()
                    .color(theme.success),
                text("Leave blank for default (~/Downloads).")
                    .size(scale_sz(0.85) as f32)
                    .color(theme.text),
                text_input(
                    "Default (~/Downloads)",
                    &settings.email.attachment_download_dir
                )
                .on_input(SettingsMessage::AttachmentDownloadDirChanged)
                .padding(8.0 * theme.scale)
                .size(scale_sz(0.85) as f32)
                .width(Length::Fill),
            ]
            .spacing(8.0 * theme.scale),
            theme.border,
        ));

        let mut music_dirs_col = column![
            row![
                text("🎵 Music Library Folders")
                    .size(scale_sz(0.8) as f32)
                    .bold()
                    .color(theme.success),
                button(text("📁 Browse…").size(scale_sz(0.85) as f32).bold().color(theme.background))
                    .on_press(SettingsMessage::PickMusicDir)
                    .padding([3.0 * theme.scale, 8.0 * theme.scale])
                    .style(opt_btn(Some(theme.text), theme.text, 1.0, 4.0)),
                button(text("+ Add").size(scale_sz(0.85) as f32).bold().color(theme.success))
                    .on_press(SettingsMessage::AddMusicDir)
                    .padding([3.0 * theme.scale, 8.0 * theme.scale])
                    .style(opt_btn(Some(theme.surface_alt), theme.success, 1.0, 4.0)),
                button(text("↻ Rescan").size(scale_sz(0.85) as f32).bold().color(theme.text))
                    .on_press(SettingsMessage::RescanMusicLibrary)
                    .padding([3.0 * theme.scale, 8.0 * theme.scale])
                    .style(opt_btn(Some(theme.surface_alt), theme.border, 1.0, 4.0)),
            ]
            .spacing(6.0 * theme.scale)
            .align_y(Alignment::Center)
            .wrap(),
            text("Leave empty for default (~/Music). Supports ~/ paths; subdirectories are scanned recursively.")
                .size(scale_sz(0.85) as f32)
                .color(theme.text),
        ]
        .spacing(8.0 * theme.scale);

        if settings.media.music_dirs.is_empty() {
            music_dirs_col = music_dirs_col.push(
                text("Using default: ~/Music")
                    .size(scale_sz(0.85) as f32)
                    .color(theme.text),
            );
        } else {
            for (idx, dir) in settings.media.music_dirs.iter().enumerate() {
                music_dirs_col = music_dirs_col.push(
                    row![
                        text_input("/path/to/music", dir)
                            .on_input(move |v| SettingsMessage::MusicDirChanged(idx, v))
                            .padding(6.0 * theme.scale)
                            .size(scale_sz(0.85) as f32)
                            .width(Length::Fill),
                        button(
                            text("✕")
                                .size(scale_sz(0.85) as f32)
                                .bold()
                                .color(theme.danger)
                        )
                        .on_press(SettingsMessage::RemoveMusicDir(idx))
                        .padding([4.0 * theme.scale, 8.0 * theme.scale])
                        .style(opt_btn(
                            Some(theme.surface_alt),
                            theme.danger,
                            1.0,
                            4.0
                        )),
                    ]
                    .spacing(6.0 * theme.scale)
                    .align_y(Alignment::Center),
                );
            }
        }

        col = col.push(settings_card(music_dirs_col, theme.border));

        col = col.push(settings_card(
            column![
                text("⬜ Global Overlay Dimensions")
                    .size(scale_sz(0.8) as f32)
                    .bold()
                    .color(theme.success),
                row![
                    text("Width:")
                        .size(scale_sz(0.85) as f32)
                        .bold()
                        .color(theme.text),
                    slider(
                        500..=2000,
                        settings.overlay.overlay_width.clamp(500, 2000),
                        SettingsMessage::OverlayWidth
                    )
                    .step(25u32)
                    .width(Length::Fill),
                    text(format!("{}px", settings.overlay.overlay_width))
                        .size(scale_sz(0.85) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(62.0 * theme.scale)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
                row![
                    text("Height:")
                        .size(scale_sz(0.85) as f32)
                        .bold()
                        .color(theme.text),
                    slider(
                        500..=1500,
                        settings.overlay.overlay_height.clamp(500, 1500),
                        SettingsMessage::OverlayHeight
                    )
                    .step(25u32)
                    .width(Length::Fill),
                    text(format!("{}px", settings.overlay.overlay_height))
                        .size(scale_sz(0.85) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(62.0 * theme.scale)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
                row![
                    text("Icon Size:")
                        .size(scale_sz(0.85) as f32)
                        .bold()
                        .color(theme.text),
                    slider(
                        48..=160,
                        settings.bar.launcher_icon_size,
                        SettingsMessage::LauncherIconSize
                    )
                    .width(Length::Fill),
                    text(format!("{}px", settings.bar.launcher_icon_size))
                        .size(scale_sz(0.85) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(62.0 * theme.scale)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
            ]
            .spacing(8.0 * theme.scale),
            theme.border,
        ));

        // ── Screenshot Save Format ─────────────────────────────
        let fmt_btn = |fmt: ScreenshotSaveFormat, label: &'static str| {
            select_pill(
                label,
                settings.media.screenshot_save_format == fmt,
                scale_sz(0.85) as f32,
                [3, 8],
                theme,
                SettingsMessage::ScreenshotSaveFormat(fmt),
            )
        };

        col = col.push(settings_card(
            column![
                text("🖼 Screenshot Save Format")
                    .size(scale_sz(0.8) as f32)
                    .bold()
                    .color(theme.success),
                text("PNG saves in ~0.5s for 4K. JXL is 4-20x slower but 4-5x smaller.")
                    .size(scale_sz(0.85) as f32)
                    .color(theme.text),
                row![
                    text("Format:")
                        .size(scale_sz(0.85) as f32)
                        .bold()
                        .color(theme.text),
                    fmt_btn(ScreenshotSaveFormat::Png, "PNG (fast, large)"),
                    fmt_btn(ScreenshotSaveFormat::JxlFast, "JXL (balanced)"),
                    fmt_btn(ScreenshotSaveFormat::JxlBest, "JXL (smallest)"),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center)
                .wrap(),
            ]
            .spacing(8.0 * theme.scale),
            theme.border,
        ));

        tab_scroll(col, settings)
    }
}
