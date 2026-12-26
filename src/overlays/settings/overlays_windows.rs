use super::*;
use crate::libraries::style::shape_box::{box_cut, hex_button};
use iced::widget::column;

impl SettingsOverlay {
    pub(super) fn view_overlays_windows<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, SettingsMessage> {
        let scale_sz = font_scaler(theme);
        let cut = box_cut(theme.scale);

        if matches!(self.browse_mode, Some(BrowseMode::MusicDir)) {
            if let Some(browser) = self.view_in_app_browser(settings, theme) {
                return browser;
            }
        }
        // One pill per preset angle; the active angle is highlighted.
        let preset_angle = |deg: u32| {
            let active = settings.overlay.overlay_angle == deg;
            hex_button(
                text(format!("{deg}°"))
                    .size(scale_sz(0.85) as f32)
                    .bold()
                    .color(if active { theme.success } else { theme.text }),
                Some(SettingsMessage::OverlayAngle(deg)),
                theme.surface_alt,
                if active { theme.focus } else { theme.border },
                1.0,
                cut,
                iced::Padding::from([2.0 * theme.scale, 6.0 * theme.scale]),
                Length::Shrink,
            )
        };

        let mut col = column![
            text("🪟 OVERLAY WINDOW SIZING & GEOMETRY")
                .size(theme.font_size_overlay as f32)
                .bold()
                .color(theme.success),
            text("Global dimensions apply to all overlays (unless individually overridden).")
                .size(scale_sz(0.82) as f32)
                .color(theme.text),
        ]
        .spacing(8.0 * theme.scale);

        col = col.push(settings_card(
            slider_row!(
                "Overlay Window Font Size",
                format!("{}px", settings.bar.overlay_font_size),
                theme,
                0.8,
                11..=32,
                settings.bar.overlay_font_size as u32,
                |v| SettingsMessage::OverlayFontSize(v as u16),
            ),
            theme,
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
                    segmented_slider(
                        theme,
                        0..=200,
                        settings.overlay.overlay_cut,
                        SettingsMessage::OverlayCut
                    )
                    .on_release(SettingsMessage::CommitLive)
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
                    segmented_slider(
                        theme,
                        5..=85,
                        settings.overlay.overlay_angle,
                        SettingsMessage::OverlayAngle
                    )
                    .on_release(SettingsMessage::CommitLive)
                    .width(Length::Fill),
                    text(format!("{}°", settings.overlay.overlay_angle))
                        .size(scale_sz(0.85) as f32)
                        .color(theme.text)
                        .width(Length::Fixed(42.0 * theme.scale)),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
                row![preset_angle(30), preset_angle(45), preset_angle(60),]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center)
                    .wrap(),
            ]
            .spacing(6.0 * theme.scale),
            theme,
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
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(SettingsMessage::AttachmentDownloadDirChanged)
                .padding(8.0 * theme.scale)
                .size(scale_sz(0.85) as f32)
                .width(Length::Fill)
                .style(overlay_input_style(theme)),
            ]
            .spacing(8.0 * theme.scale),
            theme,
        ));

        let mut music_dirs_col = column![
            row![
                text("🎵 Music Library Folders")
                    .size(scale_sz(0.8) as f32)
                    .bold()
                    .color(theme.success),
                hex_button(
                    text("📁 Browse…").size(scale_sz(0.85) as f32).bold().color(theme.background),
                    Some(SettingsMessage::PickMusicDir),
                    theme.text,
                    theme.text,
                    1.0,
                    cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Shrink,
                ),
                hex_button(
                    text("+ Add").size(scale_sz(0.85) as f32).bold().color(theme.success),
                    Some(SettingsMessage::AddMusicDir),
                    theme.surface_alt,
                    theme.success,
                    1.0,
                    cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Shrink,
                ),
                hex_button(
                    text("↻ Rescan").size(scale_sz(0.85) as f32).bold().color(theme.text),
                    Some(SettingsMessage::RescanMusicLibrary),
                    theme.surface_alt,
                    theme.border,
                    1.0,
                    cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Shrink,
                ),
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
                            .font(shell_font(iced::font::Weight::Normal))
                            .on_input(move |v| SettingsMessage::MusicDirChanged(idx, v))
                            .padding(6.0 * theme.scale)
                            .size(scale_sz(0.85) as f32)
                            .width(Length::Fill)
                            .style(overlay_input_style(theme)),
                        hex_button(
                            text("✕")
                                .size(scale_sz(0.85) as f32)
                                .bold()
                                .color(theme.danger),
                            Some(SettingsMessage::RemoveMusicDir(idx)),
                            theme.surface_alt,
                            theme.danger,
                            1.0,
                            cut,
                            iced::Padding::from([4.0 * theme.scale, 8.0 * theme.scale]),
                            Length::Shrink,
                        ),
                    ]
                    .spacing(6.0 * theme.scale)
                    .align_y(Alignment::Center),
                );
            }
        }

        col = col.push(settings_card(music_dirs_col, theme));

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
                    segmented_slider(
                        theme,
                        500..=2000,
                        settings.overlay.overlay_width.clamp(500, 2000),
                        SettingsMessage::OverlayWidth
                    )
                    .step(25u32)
                    .on_release(SettingsMessage::CommitLive)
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
                    segmented_slider(
                        theme,
                        500..=1500,
                        settings.overlay.overlay_height.clamp(500, 1500),
                        SettingsMessage::OverlayHeight
                    )
                    .step(25u32)
                    .on_release(SettingsMessage::CommitLive)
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
                    segmented_slider(
                        theme,
                        48..=160,
                        settings.bar.launcher_icon_size,
                        SettingsMessage::LauncherIconSize
                    )
                    .on_release(SettingsMessage::CommitLive)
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
            theme,
        ));

        // ── Magnifier lens ───────────────────────────────────
        let zoom = settings.overlay.magnifier_zoom.clamp(1.0, 8.0);
        let radius = settings.overlay.magnifier_radius.clamp(32, 1000);
        col = col.push(settings_card(
            column![
                text("🔍 Magnifier Lens (Super+M)")
                    .size(scale_sz(0.8) as f32)
                    .bold()
                    .color(theme.success),
                text("Changes apply to Sway's round lens right away.")
                    .size(scale_sz(0.85) as f32)
                    .color(theme.text),
                labeled_slider(
                    "Zoom Scale",
                    format!("{zoom:.2}x"),
                    theme,
                    0.8,
                    segmented_slider(theme, 1.0f32..=8.0f32, zoom, SettingsMessage::MagnifierZoom,)
                        .step(0.25f32)
                        .on_release(SettingsMessage::CommitLive)
                        .width(Length::Fill),
                ),
                labeled_slider(
                    "Lens Size",
                    format!("{radius}px"),
                    theme,
                    0.8,
                    segmented_slider(
                        theme,
                        32u32..=1000u32,
                        radius,
                        SettingsMessage::MagnifierRadius,
                    )
                    .step(8u32)
                    .on_release(SettingsMessage::CommitLive)
                    .width(Length::Fill),
                ),
                row![hex_button(
                    text("↺ Reset to 2.0x / 140px")
                        .size(scale_sz(0.85) as f32)
                        .bold()
                        .color(theme.text),
                    Some(SettingsMessage::ResetMagnifier),
                    theme.surface_alt,
                    theme.border,
                    1.0,
                    cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Shrink,
                ),]
                .spacing(8.0 * theme.scale)
                .align_y(Alignment::Center),
            ]
            .spacing(6.0 * theme.scale),
            theme,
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
            theme,
        ));

        tab_scroll(col, settings, theme)
    }
}
