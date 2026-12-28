use super::*;
use crate::libraries::config::theme::hex_to_color;
use crate::libraries::style::{bare_input, slider_style};
use crate::overlays::tooltip_common::DiagonalScrollbar;
use iced::widget::column;

/// Row heights the music dropdown draws. `size` reads these same numbers, so
/// the panel it opens can not clip a row or outgrow it.
pub(super) const CARD_H: f32 = 80.0;
pub(super) const SEEK_H: f32 = 20.0;
pub(super) const VOL_H: f32 = 20.0;
pub(super) const CTRL_H: f32 = 32.0;
pub(super) const ACT_H: f32 = 28.0;
pub(super) const SEARCH_H: f32 = 32.0;
pub(super) const RESULT_ROW_H: f32 = 28.0;
pub(super) const RESULT_GAP: f32 = 6.0;
pub(super) const RESULT_PITCH: f32 = RESULT_ROW_H + RESULT_GAP;
/// The results viewport holds four whole rows, so no row is ever cut off.
pub(super) const RESULTS_H: f32 = 4.0 * RESULT_ROW_H + 3.0 * RESULT_GAP;

/// Height of the local search result rows: one row per hit, gap between.
pub(super) fn results_content_h(count: usize) -> f32 {
    if count == 0 {
        0.0
    } else {
        count as f32 * RESULT_PITCH - RESULT_GAP
    }
}

/// Largest scroll offset the results viewport allows.
pub(super) fn results_max_scroll(count: usize) -> f32 {
    (results_content_h(count) - RESULTS_H).max(0.0)
}
pub(super) const SOURCES_H: f32 = 36.0;

impl App {
    pub(super) fn render_music<'a>(
        &'a self,
        track_opt: &'a Option<MprisTrack>,
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        ctx: TipCtx<'_>,
    ) -> iced::widget::Column<'a, Message> {
        let TipCtx {
            t,
            settings,
            spec,
            alpha,
            ..
        } = ctx;
        let safe = spec.safe;
        let mut y = *y_ref;
        let a = crate::libraries::style::fade(alpha);
        let text_col = a(t.text);
        let fs = settings.bar.tooltip_font_size;
        let gap = crate::libraries::style::GAP;
        let danger = a(t.danger);

        // Extra horizontal padding so widgets don't clip against the diagonal edges
        let spec = self.shell.row_spec(safe + 20.0);
        // Every box in this dropdown is drawn in the module's own shape.
        let bubble = self.shell.bubbles();
        // Width of a row inside the body, and of a button that shares one.
        let inner_w = spec.inner_w();
        let quarter_w = ((inner_w - 3.0 * 6.0) / 4.0).max(40.0);
        let half_w = ((inner_w - 8.0) / 2.0).max(40.0);

        // Borrowed from the track: the card and buttons only read these, so
        // no strings need copying each time the dropdown redraws.
        let (title, artist, playing, pos, len, url, vol) = match track_opt {
            Some(tr) => (
                tr.title.as_str(),
                tr.artist.as_str(),
                tr.is_playing,
                tr.position_sec,
                tr.length_sec,
                tr.url.as_deref(),
                tr.volume_pct,
            ),
            None => ("No Track", "No Artist", false, 0.0, 0.0, None, 100),
        };

        // While the user drags the seek bar, show the dragged value.
        let pos = self.music_seek_drag.unwrap_or(pos);
        let pos_str = format!("{}:{:02}", (pos as u32) / 60, (pos as u32) % 60);
        let len_str = format!("{}:{:02}", (len as u32) / 60, (len as u32) % 60);

        let header_h = crate::libraries::style::header_h(fs);
        let header = header_row("MUSIC", text_col, fs, None);
        col = spec.push(col, &mut y, header, header_h, gap);

        // Track card
        let card_h = CARD_H;
        let card_bg_col = a(t.background);
        let card_border_col = a(t.text);
        let card_text_bold = a(t.text);
        let card_text_muted = Color {
            a: a(t.text).a * 0.8,
            ..a(t.text)
        };

        let trunc_title = crate::libraries::util::truncate_tail(title, 24, "...");

        let card_el = column![
            text(trunc_title)
                .size((fs + 2) as f32)
                .bold()
                .color(card_text_bold)
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .wrapping(iced::widget::text::Wrapping::None),
            text(artist)
                .size((fs) as f32)
                .color(card_text_muted)
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(4);
        let card_layer = shaped_bubble(
            bubble,
            card_bg_col,
            card_border_col,
            inner_w,
            card_h,
            16.0,
            container(card_el)
                .width(Length::Fill)
                .center_x(Length::Fill),
        );
        col = spec.push(col, &mut y, card_layer, card_h, gap);

        // Seek bar
        let seek_h = SEEK_H;
        let slider_fg = a(t.text);
        let slider_bg = a(t.muted);
        let seek_bar = row![
            text(pos_str).size((fs - 2) as f32).color(text_col),
            container(
                iced::widget::slider(0.0..=len.max(1.0), pos, Message::MusicSeekPreview)
                    .on_release(Message::MusicSeekCommit)
                    .style(slider_style(slider_fg, slider_bg, slider_fg, 0.0))
                    .width(Length::Fill)
            )
            .width(Length::Fill)
            .padding([0, 8]),
            text(len_str).size((fs - 2) as f32).color(text_col),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        col = spec.push(col, &mut y, seek_bar.into(), seek_h, gap);

        // Volume bar
        let vol_h = VOL_H;
        let vol_bar = row![
            text("VOL").size((fs - 2) as f32).bold().color(text_col),
            container(
                iced::widget::slider(0..=100, vol, Message::MusicSetVolume)
                    .style(slider_style(slider_fg, slider_bg, slider_fg, 0.0))
                    .width(Length::Fill)
            )
            .width(Length::Fill)
            .padding([0, 8]),
            text(format!("{}%", vol))
                .size((fs - 2) as f32)
                .color(text_col),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        col = spec.push(col, &mut y, vol_bar.into(), vol_h, gap);

        // Playback controls
        let ctrl_h = CTRL_H;
        let btn_fs = fs - 2;
        let text_col_l = a(t.text);
        let bg_col_l = a(t.background);

        let ctrl = |label: &str, msg: Message, bg: Color, fg: Color| {
            shaped_button(
                label.to_string(),
                msg,
                bubble,
                bg,
                fg,
                text_col_l,
                quarter_w,
                ctrl_h - 2.0,
                btn_fs,
            )
        };
        // The playing button is the filled one, so its state is on sight.
        let play_btn = if playing {
            ctrl("Pause", Message::MusicPlayPause, text_col_l, bg_col_l)
        } else {
            ctrl("Play", Message::MusicPlayPause, bg_col_l, text_col_l)
        };
        let ctrl_row: Element<'_, Message> = row![
            ctrl("< Prev", Message::MusicPrev, bg_col_l, text_col_l),
            play_btn,
            ctrl("Next >", Message::MusicNext, bg_col_l, text_col_l),
            ctrl("Cycle", Message::CyclePlayer, bg_col_l, text_col_l),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fixed(ctrl_h))
        .into();
        col = spec.push(col, &mut y, ctrl_row, ctrl_h, gap);

        // Actions (folder / trash)
        let act_h = ACT_H;
        let folder_btn = shaped_button(
            "Folder".to_string(),
            Message::MusicOpenFolder(url.map(str::to_string)),
            bubble,
            bg_col_l,
            text_col_l,
            text_col_l,
            half_w,
            act_h - 2.0,
            btn_fs,
        );
        // The second press is the one that deletes.
        let (trash_label, trash_msg, trash_fg): (&str, Message, Color) = if self.trash_confirm {
            (
                "Confirm?",
                Message::MusicTrashExecute(url.map(str::to_string)),
                danger,
            )
        } else {
            ("Trash", Message::MusicTrashConfirm, text_col_l)
        };
        let trash_btn = shaped_button(
            trash_label.to_string(),
            trash_msg,
            bubble,
            bg_col_l,
            trash_fg,
            trash_fg,
            half_w,
            act_h - 2.0,
            btn_fs,
        );
        let act_row: Element<'_, Message> = row![folder_btn, trash_btn]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fixed(act_h))
            .into();
        col = spec.push(col, &mut y, act_row, act_h, gap);
        // ── Search UI ──
        let search_h = SEARCH_H;
        let search_input = text_input("Search local music...", &self.music_search_query)
            .on_input(Message::MusicSearchChanged)
            .on_submit(Message::MusicSearchSubmit)
            .padding(iced::Padding {
                top: 8.0,
                bottom: 8.0,
                left: 0.0,
                right: 0.0,
            })
            .size((fs - 2) as f32)
            .width(Length::Fill)
            .style(bare_input(text_col_l, text_col_l, text_col_l));
        let search_field = shaped_bubble(
            bubble,
            bg_col_l,
            text_col_l,
            inner_w,
            search_h,
            8.0,
            search_input,
        );

        col = spec.push(col, &mut y, search_field, search_h, gap);

        if !self.music_search_results.is_empty() {
            let count = self.music_search_results.len();
            let content_h = results_content_h(count);
            let results_y = y;
            let result_fs = fs.saturating_sub(3).max(10);
            let label_w = (inner_w - 2.0 * (bubble.pad(RESULT_ROW_H) + 8.0)).max(20.0);
            let max_chars = ((label_w / (result_fs as f32 * 0.62)).floor() as usize).max(8);
            let mut results_col = column![]
                .spacing(RESULT_GAP)
                .width(Length::Fixed(spec.surface_w));
            for (i, (title, url)) in self.music_search_results.iter().enumerate() {
                let url_clone = url.clone();
                let is_sel = i == self.music_selected_idx;
                let bg = if is_sel { text_col_l } else { bg_col_l };
                let fg = if is_sel { bg_col_l } else { text_col_l };
                let label = crate::libraries::util::truncate_tail(title, max_chars, "...");

                let btn = shaped_button(
                    label,
                    Message::MusicPlaySong(url_clone),
                    bubble,
                    bg,
                    fg,
                    text_col_l,
                    inner_w,
                    RESULT_ROW_H,
                    result_fs,
                );
                // Each row slides with the body's lean at the height where it
                // sits on screen, so the stack stays parallel to the edge.
                let screen_y = (results_y + i as f32 * RESULT_PITCH - self.music_scroll_y
                    + RESULT_ROW_H * 0.5)
                    .clamp(0.0, spec.total_h);
                results_col = results_col.push(spec.row(btn, screen_y, RESULT_ROW_H));
            }
            let scroll_results = scrollable(results_col)
                .id(iced::widget::Id::new("music_scroll"))
                .direction(iced::widget::scrollable::Direction::Vertical(
                    iced::widget::scrollable::Scrollbar::hidden(),
                ))
                .width(Length::Fixed(spec.surface_w))
                .height(Length::Fixed(RESULTS_H))
                .on_scroll(|vp| Message::MusicScrolled(vp.absolute_offset().y));
            let half_tt = self.shell.settings.bar.control_border_width * 0.5;
            let rail_color = Color {
                a: t.background.a * alpha,
                ..t.background
            };
            let thumb_color = Color {
                a: hex_to_color(&t.palette.base0d).a * alpha,
                ..hex_to_color(&t.palette.base0d)
            };
            let scrollbar = iced::widget::canvas::Canvas::new(DiagonalScrollbar {
                y_top: results_y,
                list_h: RESULTS_H,
                content_h,
                scroll_y: self.music_scroll_y,
                total_h: spec.total_h,
                surface_w: spec.surface_w,
                body_left: spec.body_left,
                body_w: spec.w_f,
                shear: spec.shear,
                half_tt,
                rail_color,
                thumb_color,
                on_fraction: Message::MusicScrollToFraction,
                on_release: || Message::Noop,
            })
            .width(Length::Fixed(spec.surface_w))
            .height(Length::Fixed(RESULTS_H));

            // The native scrollable moves in pixels, which cuts rows at the
            // viewport edge. Catch the wheel here and step by whole rows.
            let wheel_area: Element<'_, Message> = iced::widget::MouseArea::new(
                container(iced::widget::Space::new())
                    .width(Length::Fixed(spec.surface_w))
                    .height(Length::Fixed(RESULTS_H)),
            )
            .on_scroll(|delta| {
                let rows = match delta {
                    iced::mouse::ScrollDelta::Lines { y, .. } => -y,
                    iced::mouse::ScrollDelta::Pixels { y, .. } => -y / RESULT_PITCH,
                };
                Message::MusicWheel(rows)
            })
            .into();
            let results_stack: Element<'_, Message> = iced::widget::Stack::new()
                .push(scroll_results)
                .push(wheel_area)
                .push(scrollbar)
                .width(Length::Fixed(spec.surface_w))
                .height(Length::Fixed(RESULTS_H))
                .into();
            col = col.push(results_stack);
            y += RESULTS_H + gap;
        }

        // Sources row
        let src_h = SOURCES_H;
        let src_btn = |label: &'static str, idx: usize| -> Element<'_, Message> {
            let active = match idx {
                0 => self.music_sources.local,
                1 => self.music_sources.spotify,
                2 => self.music_sources.browser,
                _ => false,
            };
            let bg = if active { a(t.text) } else { a(t.background) };
            let fg = if active { a(t.background) } else { a(t.text) };
            let border = a(t.text);
            let btn_h = src_h - 6.0;
            let btn_w = ((label.chars().count() as f32) * ((fs - 1) as f32 * 0.62)
                + bubble.pad(btn_h) * 2.0
                + 20.0)
                .max(72.0);
            shaped_button(
                label.to_string(),
                Message::MusicToggleSource(idx),
                bubble,
                bg,
                fg,
                border,
                btn_w,
                btn_h,
                fs - 1,
            )
        };

        let src_row = row![
            text("Sources:")
                .size((fs - 1) as f32)
                .bold()
                .color(text_col),
            iced::widget::space::horizontal(),
            src_btn("Local", 0),
            src_btn("Spotify", 1),
            src_btn("Browser", 2),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        col = spec.push(col, &mut y, src_row.into(), src_h, 0.0);
        *y_ref = y;
        col
    }
}
