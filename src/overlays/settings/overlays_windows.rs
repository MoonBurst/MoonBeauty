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
            crate::hex_btn! {
                text(format!("{deg}°")).heading(scale_sz(0.85) as f32, if active { theme.success } else { theme.text }),
                Some(SettingsMessage::OverlayAngle(deg)), theme.surface_alt,
                if active { theme.focus } else { theme.border }, 1.0, cut,
                iced::Padding::from([2.0 * theme.scale, 6.0 * theme.scale]), Length::Shrink,
            }
        };

        let mut col = column![
            text("🪟 OVERLAY WINDOW SIZING & GEOMETRY")
                .heading(theme.font_size_overlay as f32, theme.success),
            text("Global dimensions apply to all overlays (unless individually overridden).")
                .styled(scale_sz(0.82) as f32, theme.text),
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
                    .heading(scale_sz(0.8) as f32, theme.success),
                slider_readout!(
                    "Cut:",
                    live_slider! { theme, 0..=200, settings.overlay.overlay_cut, SettingsMessage::OverlayCut },
                    format!("{}px", settings.overlay.overlay_cut),
                    56.0,
                    theme,
                ),
                slider_readout!(
                    "Angle:",
                    live_slider! {
                        theme, 5..=85, settings.overlay.overlay_angle,
                        SettingsMessage::OverlayAngle,
                    },
                    format!("{}°", settings.overlay.overlay_angle),
                    42.0,
                    theme,
                ),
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
                    .heading(scale_sz(0.8) as f32, theme.success),
                text("Leave blank for default (~/Downloads).")
                    .styled(scale_sz(0.85) as f32, theme.text),
                crate::overlay_input! {
                    "Default (~/Downloads)", &settings.email.attachment_download_dir,
                    8.0 * theme.scale, theme,
                }
                .on_input(SettingsMessage::AttachmentDownloadDirChanged)
                .size(scale_sz(0.85) as f32)
                .width(Length::Fill),
            ]
            .spacing(8.0 * theme.scale),
            theme,
        ));

        let mut music_dirs_col = column![
            row![
                text("🎵 Music Library Folders").heading(scale_sz(0.8) as f32, theme.success),
                crate::hex_btn! {
                    text("📁 Browse…").heading(scale_sz(0.85) as f32, theme.background),
                    Some(SettingsMessage::PickMusicDir), theme.text, theme.text, 1.0, cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]), Length::Shrink,
                },
                crate::hex_btn! {
                    text("+ Add").heading(scale_sz(0.85) as f32, theme.success),
                    Some(SettingsMessage::AddMusicDir), theme.surface_alt, theme.success, 1.0, cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]), Length::Shrink,
                },
                crate::hex_btn! {
                    text("↻ Rescan").heading(scale_sz(0.85) as f32, theme.text),
                    Some(SettingsMessage::RescanMusicLibrary), theme.surface_alt, theme.border, 1.0, cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]), Length::Shrink,
                },
            ]
            .spacing(6.0 * theme.scale)
            .align_y(Alignment::Center)
            .wrap(),
            text("Leave empty for default (~/Music). Supports ~/ paths; subdirectories are scanned recursively.").styled(scale_sz(0.85) as f32, theme.text),
        ]
        .spacing(8.0 * theme.scale);

        if settings.media.music_dirs.is_empty() {
            music_dirs_col = music_dirs_col
                .push(text("Using default: ~/Music").styled(scale_sz(0.85) as f32, theme.text));
        } else {
            for (idx, dir) in settings.media.music_dirs.iter().enumerate() {
                music_dirs_col = music_dirs_col.push(
                    row![
                        crate::overlay_input! { "/path/to/music", dir, 6.0 * theme.scale, theme }
                            .on_input(move |v| SettingsMessage::MusicDirChanged(idx, v))
                            .size(scale_sz(0.85) as f32)
                            .width(Length::Fill),
                        crate::hex_btn! {
                            text("✕").heading(scale_sz(0.85) as f32, theme.danger),
                            Some(SettingsMessage::RemoveMusicDir(idx)), theme.surface_alt, theme.danger, 1.0, cut,
                            iced::Padding::from([4.0 * theme.scale, 8.0 * theme.scale]), Length::Shrink,
                        },
                    ]
                    .spacing(6.0 * theme.scale)
                    .align_y(Alignment::Center),
                );
            }
        }

        col = col.push(settings_card(music_dirs_col, theme));

        col = col.push(settings_card(
            column![
                text("⬜ Global Overlay Dimensions").heading(scale_sz(0.8) as f32, theme.success),
                slider_readout!(
                    "Width:",
                    live_slider! {
                        theme, 500..=2000, settings.overlay.overlay_width.clamp(500, 2000),
                        SettingsMessage::OverlayWidth, step 25u32,
                    },
                    format!("{}px", settings.overlay.overlay_width),
                    62.0,
                    theme,
                ),
                slider_readout!(
                    "Height:",
                    live_slider! {
                        theme, 500..=1500, settings.overlay.overlay_height.clamp(500, 1500),
                        SettingsMessage::OverlayHeight, step 25u32,
                    },
                    format!("{}px", settings.overlay.overlay_height),
                    62.0,
                    theme,
                ),
                slider_readout!(
                    "Icon Size:",
                    live_slider! {
                        theme, 48..=160, settings.bar.launcher_icon_size,
                        SettingsMessage::LauncherIconSize,
                    },
                    format!("{}px", settings.bar.launcher_icon_size),
                    62.0,
                    theme,
                ),
            ]
            .spacing(8.0 * theme.scale),
            theme,
        ));

        // ── Magnifier lens ───────────────────────────────────
        let zoom = settings.overlay.magnifier_zoom.clamp(1.0, 8.0);
        let radius = settings.overlay.magnifier_radius.clamp(32, 1000);
        col = col.push(settings_card(
            column![
                text("🔍 Magnifier Lens (Super+M)").heading(scale_sz(0.8) as f32, theme.success),
                text("Changes apply to Sway's round lens right away.").styled(scale_sz(0.85) as f32, theme.text),
                labeled_slider(
                    "Zoom Scale",
                    format!("{zoom:.2}x"),
                    theme,
                    0.8,
                    live_slider! {
                        theme, 1.0f32..=8.0f32, zoom, SettingsMessage::MagnifierZoom, step 0.25f32,
                    },
                ),
                labeled_slider(
                    "Lens Size",
                    format!("{radius}px"),
                    theme,
                    0.8,
                    live_slider! {
                        theme, 32u32..=1000u32, radius, SettingsMessage::MagnifierRadius, step 8u32,
                    },
                ),
                row![crate::hex_btn! {
                    text("↺ Reset to 2.0x / 140px").heading(scale_sz(0.85) as f32, theme.text),
                    Some(SettingsMessage::ResetMagnifier), theme.surface_alt, theme.border, 1.0, cut,
                    iced::Padding::from([3.0 * theme.scale, 8.0 * theme.scale]), Length::Shrink,
                },]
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
                text("🖼 Screenshot Save Format").heading(scale_sz(0.8) as f32, theme.success),
                text("PNG saves in ~0.5s for 4K. JXL is 4-20x slower but 4-5x smaller.")
                    .styled(scale_sz(0.85) as f32, theme.text),
                row![
                    text("Format:").heading(scale_sz(0.85) as f32, theme.text),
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
