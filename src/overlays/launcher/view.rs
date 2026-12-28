//! The launcher window: the search field, the result list and the footer.

use super::*;
// The glob brings `column` in twice, as a function and as a macro; name it
// once so `column![...]` resolves.
use iced::widget::column;

impl AppLauncher {
    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, LauncherMessage> {
        let (win_w, win_h) = settings.get_window_size("launcher", 840, 650);
        let us = Self::music_ui_scale(win_h);

        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 18.0_f32 * us;
        let pad_bottom = 16.0_f32 * us;
        let hex = AngledHexGeometry::new(win_w, win_h, cut_f, angle_deg);
        let (search_inward, _list_top_inset, _list_bottom_inset, list_side_inset) =
            hex.search_list_insets();
        let footer_inward = hex.inset_at(pad_bottom + 8.0, 16.0);

        let input = text_input(
            "Search apps, settings or the web — a URL opens in your browser",
            &self.search_query,
        )
        .id(LAUNCHER_SEARCH_ID)
        .font(shell_font(iced::font::Weight::Normal))
        .on_input(LauncherMessage::SearchChanged)
        .on_submit(LauncherMessage::EnterPressed)
        .padding(overlay_input_padding(theme))
        .size((theme.font_size_overlay) as f32)
        .width(Length::Fill)
        .style(overlay_input_style(theme));

        let input_row = container(input)
            .width(Length::Fill)
            .padding(inset_x(search_inward));

        let bottom_footer = inset_row(
            text("↑↓ Select  •  Tab Focus  •  Enter Activate  •  ESC Dismiss")
                .size(us * 11.0)
                .shell()
                .color(theme.muted)
                .align_x(Alignment::Center),
            footer_inward,
        );

        if self.is_music_query() {
            let music_ui: Element<'_, LauncherMessage> = if let Some(m) = &self.music_state {
                let title = if m.title.is_empty() {
                    "No Track"
                } else {
                    &m.title
                };
                let artist = if m.artist.is_empty() {
                    "No Artist"
                } else {
                    &m.artist
                };
                let playing_btn = if m.is_playing { "Pause" } else { "Play" };

                let focus_border = |idx: usize| {
                    if self.music_focus_idx == idx {
                        theme.focus
                    } else {
                        theme.border
                    }
                };
                let focus_bg = |idx: usize| {
                    if self.music_focus_idx == idx {
                        theme.surface_alt
                    } else {
                        theme.background
                    }
                };

                let seek_bar = iced::widget::slider(
                    0.0..=m.length_sec.max(1.0),
                    m.position_sec,
                    LauncherMessage::MusicSeek,
                )
                .style(slider_style(
                    theme.text,
                    theme.surface_alt,
                    focus_border(1),
                    2.0,
                ));

                let vol_bar =
                    iced::widget::slider(0..=100, m.volume_pct, LauncherMessage::MusicSetVolume)
                        .style(slider_style(
                            theme.text,
                            theme.surface_alt,
                            focus_border(2),
                            2.0,
                        ));

                let chip_cut = box_cut(us);
                let btn = |label: String,
                           msg: LauncherMessage,
                           idx: usize|
                 -> Element<'_, LauncherMessage> {
                    hex_button(
                        text(label).size(us * 14.0).color(theme.text),
                        Some(msg),
                        focus_bg(idx),
                        focus_border(idx),
                        2.0,
                        chip_cut,
                        Padding::from([6.0, 12.0]),
                        Length::Fill,
                    )
                };

                let controls = row![
                    btn("< Prev".to_string(), LauncherMessage::MusicPrev, 3),
                    btn(playing_btn.to_string(), LauncherMessage::MusicPlayPause, 4),
                    btn("Next >".to_string(), LauncherMessage::MusicNext, 5),
                    btn("Cycle".to_string(), LauncherMessage::MusicCycle, 6),
                ]
                .spacing(10)
                .width(Length::Fill);

                let trash_label = if self.trash_confirm {
                    "Confirm?"
                } else {
                    "Trash"
                };
                let trash_col = if self.trash_confirm {
                    theme.danger
                } else {
                    theme.text
                };
                let trash_msg = if self.trash_confirm {
                    LauncherMessage::MusicTrashExecute(m.url.clone())
                } else {
                    LauncherMessage::MusicTrashConfirm
                };
                let act_row = row![
                    hex_button(
                        text("Folder").size(us * 14.0).color(theme.text),
                        Some(LauncherMessage::MusicOpenFolder(m.url.clone())),
                        focus_bg(7),
                        focus_border(7),
                        2.0,
                        chip_cut,
                        Padding::from([6.0, 12.0]),
                        Length::Fill,
                    ),
                    hex_button(
                        text(trash_label).size(us * 14.0).color(trash_col),
                        Some(trash_msg),
                        focus_bg(8),
                        focus_border(8),
                        2.0,
                        chip_cut,
                        Padding::from([6.0, 12.0]),
                        Length::Fill,
                    ),
                ]
                .spacing(10)
                .width(Length::Fill);

                let src_btn = |label: &'static str, idx: usize| -> Element<'_, LauncherMessage> {
                    let active = match idx {
                        0 => self.music_sources.local,
                        1 => self.music_sources.spotify,
                        2 => self.music_sources.browser,
                        _ => false,
                    };
                    let focused = self.music_focus_idx == 9 + idx;

                    let bg = if focused {
                        theme.surface_alt // Focused background overrides active state
                    } else if active {
                        theme.text // Active background
                    } else {
                        theme.background // Inactive background
                    };
                    let fg = if focused {
                        theme.text
                    } else if active {
                        theme.background
                    } else {
                        theme.text
                    };

                    hex_button(
                        text(label).size(us * 12.0).bold().color(fg),
                        Some(LauncherMessage::MusicToggleSource(idx)),
                        bg,
                        if focused { theme.focus } else { theme.border },
                        if focused { 3.0 } else { 1.0 },
                        chip_cut,
                        Padding::from([4.0, 10.0]),
                        Length::Fill,
                    )
                };

                let src_row = row![
                    text("Sources:").size(us * 12.0).bold().color(theme.text),
                    iced::widget::space::horizontal(),
                    src_btn("Local", 0),
                    src_btn("Spotify", 1),
                    src_btn("Browser", 2)
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                let search_input = text_input("Search local music...", &self.music_search_query)
                    .id(MUSIC_SEARCH_ID)
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(LauncherMessage::MusicSearchChanged)
                    .on_submit(LauncherMessage::MusicSearchSubmit)
                    .padding(overlay_input_padding(theme))
                    .size(theme.font_size_overlay as f32)
                    .width(Length::Fill)
                    .style(overlay_input_style(theme));

                let mut results_col = column![].spacing(2);
                for (i, (title, url)) in self.music_search_results.iter().enumerate() {
                    let url_clone = url.clone();
                    let is_sel = i == self.music_selected_idx;
                    let bg = if is_sel { theme.text } else { theme.background };
                    let fg = if is_sel { theme.background } else { theme.text };

                    let border_c = if is_sel && self.music_focus_idx == 12 {
                        theme.focus
                    } else {
                        theme.text
                    };
                    let border_w = if is_sel && self.music_focus_idx == 12 {
                        2.0
                    } else {
                        1.0
                    };
                    let row_shape = ShapeBox::new()
                        .shape(ShapeType::Hexagon { cut: chip_cut })
                        .background(bg)
                        .border(border_c, border_w)
                        .size(Length::Fill, Length::Fill);
                    let btn = button(
                        Stack::new()
                            .push(
                                container(text(title).size(us * 12.0).color(fg))
                                    .padding(6)
                                    .width(Length::Fill),
                            )
                            .push_under(row_shape.view()),
                    )
                    .on_press(LauncherMessage::MusicPlaySong(url_clone))
                    .padding(0)
                    .width(Length::Fill)
                    .style(flat_btn);
                    results_col = results_col.push(btn);
                }

                let scroll_results = scrollable(results_col)
                    .id(iced::widget::Id::new("music_scroll"))
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::new(),
                    ))
                    .spacing(8.0)
                    .style(overlay_scroll_style(theme))
                    .width(Length::Fill)
                    .height(Length::Fill);

                container(
                    column![
                        search_input,
                        scroll_results,
                        text(format!("{} - {}", title, artist))
                            .size(us * 18.0)
                            .bold()
                            .color(theme.text)
                            .align_x(Alignment::Center),
                        column![
                            row![
                                text("0:00").size(us * 12.0).color(theme.text),
                                seek_bar,
                                text(format!(
                                    "{}:{:02}",
                                    (m.length_sec as u32) / 60,
                                    (m.length_sec as u32) % 60
                                ))
                                .size(us * 12.0)
                                .color(theme.text)
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                            row![
                                text("VOL").size(us * 12.0).bold().color(theme.text),
                                vol_bar,
                                text(format!("{}%", m.volume_pct))
                                    .size(us * 12.0)
                                    .color(theme.text)
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(10),
                        controls,
                        act_row,
                        src_row,
                        text_input("", "")
                            .id(FOCUS_DUMMY_ID)
                            .width(Length::Fixed(0.0)),
                    ]
                    .spacing(14)
                    .align_x(Alignment::Center)
                    .width(Length::Fill)
                    .height(Length::Fill),
                )
                .padding(20)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            } else {
                container(text("Loading music...").size(us * 20.0).color(theme.muted))
                    .center_x(Length::Fill)
                    .padding(40)
                    .into()
            };

            let music_list = container(music_ui)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 10.0,
                    right: list_side_inset,
                    bottom: 0.0,
                    left: list_side_inset,
                });

            return themed_hex_card(
                win_w,
                win_h,
                cut_f,
                angle_deg,
                theme,
                column![input_row, music_list, bottom_footer]
                    .spacing(12)
                    .padding(inset_top_bottom(pad_top, pad_bottom))
                    .width(Length::Fill)
                    .height(Length::Fill),
            );
        }

        // One pass over the results: the maths tiles keep their own count,
        // which is the index offset of the app rows below them.
        let mut math_count = 0usize;
        let mut math_items: Vec<&AppEntry> = Vec::new();
        let mut app_items: Vec<&AppEntry> = Vec::new();
        for entry in &self.filtered_apps {
            if entry.exec.starts_with("math:") {
                math_count += 1;
                if math_items.len() < 40 {
                    math_items.push(entry);
                }
            } else if app_items.len() < 40 {
                app_items.push(entry);
            }
        }

        let mut content_col = column![].spacing(us * 10.0).width(Length::Fill);

        if !math_items.is_empty() {
            let tile_h = 76.0_f32 * us;
            let content_w = win_w - list_side_inset * 2.0;
            let tile_w = ((content_w - 12.0 * us) / 3.0).max(60.0 * us);
            let mut grid_col = column![].spacing(6.0 * us).width(Length::Fill);
            for (chunk_idx, chunk) in math_items.chunks(3).enumerate() {
                let mut grid_row = Row::new().spacing(6.0 * us).width(Length::Fill);
                for (rel_i, item) in chunk.iter().enumerate() {
                    let global_idx = chunk_idx * 3 + rel_i;
                    let is_selected = global_idx == self.selected_index;
                    let exec_cmd = item.exec.clone();
                    let copy_val = item.exec.strip_prefix("math:").unwrap_or("").to_string();
                    let input_part = if item.name.starts_with("= ") {
                        crate::libraries::util::truncate_tail(&self.search_query, 20, "...")
                    } else {
                        item.name.split(" = ").next().unwrap_or("").to_string()
                    };

                    let bg = if is_selected {
                        theme.surface_alt
                    } else {
                        theme.background
                    };
                    let border_c = if is_selected {
                        theme.text
                    } else {
                        theme.border
                    };

                    let tile_bg = ShapeBox::new()
                        .shape(ShapeType::Hexagon {
                            cut: (8.0 * us).round() as u16,
                        })
                        .background(bg)
                        .border(border_c, theme.control_border_width)
                        .size(Length::Fixed(tile_w), Length::Fixed(tile_h));
                    let tile_content = container(
                        column![
                            text(copy_val)
                                .size((theme.font_size_overlay + 1) as f32)
                                .bold()
                                .color(theme.text)
                                .align_x(Alignment::Center)
                                .wrapping(iced::widget::text::Wrapping::None),
                            text(input_part)
                                .size((theme.font_size_normal.saturating_sub(2)) as f32)
                                .color(theme.muted)
                                .align_x(Alignment::Center)
                                .wrapping(iced::widget::text::Wrapping::None),
                        ]
                        .spacing(2.0 * us)
                        .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .padding([0.0, us * 20.0]);

                    let tile_inner =
                        container(Stack::new().push(tile_bg.view()).push(tile_content))
                            .width(Length::Fixed(tile_w))
                            .height(Length::Fixed(tile_h))
                            .clip(true);
                    let tile = button(tile_inner)
                        .on_press(LauncherMessage::ExecuteApp(exec_cmd))
                        .padding(0)
                        .width(Length::Fixed(tile_w))
                        .height(Length::Fixed(tile_h))
                        .style(flat_btn);
                    grid_row = grid_row.push(tile);
                }
                for _ in chunk.len()..3 {
                    grid_row = grid_row.push(
                        container("")
                            .width(Length::Fixed(tile_w))
                            .height(Length::Fixed(tile_h)),
                    );
                }
                grid_col = grid_col.push(grid_row);
            }
            content_col = content_col.push(grid_col);
        }

        if !app_items.is_empty() {
            let gap = 12.0 * us;
            let inner_pad_x = 20.0 * us;
            let inner_pad_y = 10.0 * us;
            let icon_size = settings.bar.launcher_icon_size as f32 * us;
            let icon_hex_size = icon_size * 1.40;
            let icon_hex_cut: u16 = ((icon_hex_size * 0.10) as u16).max((8.0 * us) as u16);
            let row_h = icon_hex_size + inner_pad_y * 2.0;
            let row_w = win_w - list_side_inset * 2.0;
            let mut grid_col = column![].spacing(gap);

            for (idx_offset, app) in app_items.iter().enumerate() {
                let idx = math_count + idx_offset;
                let exec_cmd = app.exec.clone();
                let is_selected = idx == self.selected_index;

                let row_bg = ShapeBox::new()
                    .shape(ShapeType::Hexagon {
                        cut: (18.0 * us).round() as u16,
                    })
                    .background(if is_selected {
                        theme.surface_alt
                    } else {
                        theme.background
                    })
                    .border(
                        if is_selected {
                            theme.text
                        } else {
                            theme.border
                        },
                        theme.control_border_width,
                    )
                    .size(Length::Fixed(row_w), Length::Fixed(row_h));

                let icon_elem: Element<'_, LauncherMessage> = if let Some(ref path) = app.icon_path
                {
                    crate::libraries::ui::path_icon(path, icon_size, iced::ContentFit::Contain)
                } else {
                    container(text(&app.icon).size(us * 64.0).color(theme.text))
                        .width(Length::Fixed(icon_size))
                        .height(Length::Fixed(icon_size))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .into()
                };

                let icon_bg = ShapeBox::new()
                    .shape(ShapeType::Hexagon { cut: icon_hex_cut })
                    .background(theme.background)
                    .border(
                        if is_selected {
                            theme.text
                        } else {
                            theme.border
                        },
                        theme.control_border_width,
                    )
                    .size(Length::Fixed(icon_hex_size), Length::Fixed(icon_hex_size));
                let icon_stack = Stack::new().push(icon_bg.view()).push(
                    container(icon_elem)
                        .width(Length::Fixed(icon_hex_size))
                        .height(Length::Fixed(icon_hex_size))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill),
                );

                let name_txt = text(&app.name)
                    .size(us * 18.0)
                    .bold()
                    .color(if is_selected {
                        theme.text_strong
                    } else {
                        theme.text
                    });
                let exec_txt = text(&app.exec)
                    .size(us * 12.0)
                    .font(iced::Font::MONOSPACE)
                    .color(theme.muted);
                let info_col = column![name_txt, exec_txt]
                    .spacing(4.0 * us)
                    .align_x(Alignment::Start)
                    .width(Length::Fill);
                let row_inner = row![
                    icon_stack,
                    container(info_col)
                        .width(Length::Fill)
                        .padding(iced::Padding {
                            top: 0.0,
                            right: us * 20.0,
                            bottom: 0.0,
                            left: us * 20.0
                        })
                ]
                .spacing(0)
                .align_y(iced::alignment::Vertical::Center)
                .width(Length::Fill);
                let row_content = container(row_inner)
                    .width(Length::Fixed(row_w))
                    .height(Length::Fixed(row_h))
                    .padding(iced::Padding {
                        top: inner_pad_y,
                        right: inner_pad_x,
                        bottom: inner_pad_y,
                        left: inner_pad_x,
                    });
                let row_stack = Stack::new().push(row_bg.view()).push(row_content);
                let row_btn = button(row_stack)
                    .on_press(LauncherMessage::ExecuteApp(exec_cmd))
                    .padding(0)
                    .width(Length::Fixed(row_w))
                    .height(Length::Fixed(row_h))
                    .style(flat_btn);
                grid_col = grid_col.push(row_btn);
            }
            content_col = content_col.push(grid_col);
        }

        if math_items.is_empty() && app_items.is_empty() {
            content_col = content_col.push(
                container(
                    text("No results")
                        .size((theme.font_size_overlay) as f32)
                        .color(theme.muted),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding(us * 20.0),
            );
        }

        let list_container = container(
            scrollable(content_col)
                .id(iced::widget::Id::new("launcher_scroll"))
                .style(overlay_scroll_style(theme))
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(inset_x(list_side_inset));

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![input_row, list_container, bottom_footer]
                .spacing(us * 12.0)
                .padding(inset_top_bottom(pad_top, pad_bottom))
                .width(Length::Fill)
                .height(Length::Fill),
        )
    }
}
