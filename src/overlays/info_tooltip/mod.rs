mod buttons;
pub mod calendar;
mod clock;
mod custom;
mod music;
mod net;
pub mod size;
mod unified;
use buttons::*;

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Task};
use std::time::Instant;

use crate::libraries::backend::clock::CalendarEventKind;
use crate::libraries::backend::unified::checks::UnifiedItemStatus;
use crate::libraries::backend::{ClockBackend, MprisTrack, SystemCollector};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::inset_y;
use crate::libraries::style::TextExt;
use chrono::Datelike as _;

use crate::overlays::tooltip_common::{
    shaped_bubble, shaped_button, BubbleStyle, InBarTooltipConfig, SlantedRowSpec,
};

const AUTO_MS: u128 = 15_000;

/// Scroll offset that keeps the selected local search result in view, snapped
/// to a whole row so the viewport never cuts a result in half.
fn music_result_scroll_y(idx: usize) -> f32 {
    idx.saturating_sub(1) as f32 * music::RESULT_PITCH
}

/// What every dropdown renderer reads from the shell.
///
/// These six values used to be passed one by one, in a different order in each
/// renderer and with half of them unused, so a renderer could take its rows'
/// inset for the body height and nothing would complain. They travel together
/// now, and a renderer takes only the data it draws.
#[derive(Clone, Copy)]
pub(super) struct TipCtx<'a> {
    pub t: &'a ShellTheme,
    pub settings: &'a ShellSettings,
    /// Row geometry: the body's width, lean and insets.
    pub spec: SlantedRowSpec,
    pub fs: u16,
    pub total_h: f32,
    pub alpha: f32,
    /// The body's own edge slope, for the boxes that lean with it.
    pub slope: f32,
}

#[derive(Debug, Clone)]
pub enum InfoData {
    Calendar(crate::libraries::backend::CalendarViewData),
    Music(Option<MprisTrack>),
    Unified(Vec<UnifiedItemStatus>),
    Net(crate::libraries::backend::NetMetrics),
    Clock(Vec<crate::libraries::backend::WorldZoneColumn>),
    Custom,
    CustomModule {
        def: Box<crate::libraries::config::settings::CustomModuleDef>,
        body: String,
        ok: bool,
    },
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Loaded(InfoData),
    Dismiss,
    /// A press on a bar module under this dropdown's surface.
    CapsulePress(String),
    MusicPrev,
    MusicNext,
    MusicPlayPause,
    CyclePlayer,
    MusicSeekPreview(f64),
    MusicSeekCommit,
    MusicSetVolume(u8),
    MusicOpenFolder(Option<String>),
    MusicTrashConfirm,
    MusicTrashExecute(Option<String>),
    MusicSearchChanged(String),
    MusicSearchSubmit,
    MusicSearchResults(String, Vec<(String, String)>),
    MusicPlaySong(String),
    MusicSelectNext,
    MusicSelectPrev,
    MusicScrolled(f32),
    MusicWheel(f32),
    MusicScrollToFraction(f32),
    MusicPlaySelected,
    MusicToggleSource(usize),
    UnifiedAction(usize, usize),
    UnifiedActionDone(Option<String>, InfoData),
    SearchChanged(String),
    KillProcess(u32),
    CalendarPrevMonth,
    CalendarNextMonth,
    CalendarToday,
    CalendarOpenEditor(Option<(i32, u32, u32)>),
    UnifiedOpenEditor,
    CustomAction(usize),
    CustomActionDone(Option<String>, InfoData),
    CustomOpenEditor(Option<String>),
    Noop,
}

pub struct App {
    pub shell: crate::overlays::tooltip_engine::TooltipShell,
    mode: String,
    data: Option<InfoData>,
    search_query: String,
    trash_confirm: bool,
    music_search_query: String,
    music_search_results: Vec<(String, String)>,
    music_selected_idx: usize,
    music_scroll_y: f32,
    music_scroll_accum: f32,
    /// The value under the seek bar while the user drags it.
    music_seek_drag: Option<f64>,
    music_sources: crate::libraries::backend::music::MusicSources,
    cal_year: i32,
    cal_month: u32,
    open_calendar_editor: Option<(i32, u32, Option<u32>)>,
    open_unified_editor: bool,
    unified_toggle_error: Option<String>,
    unified_active_btn: Option<(usize, usize)>,
    open_custom_editor: Option<Option<String>>,
    custom_active_btn: Option<usize>,
    custom_error: Option<String>,
    last_unified_poll: Instant,
}

impl App {
    pub fn new_in_bar(cfg: &InBarTooltipConfig) -> (Self, Task<Message>) {
        use crate::overlays::tooltip_engine::TooltipShell;
        let mode = cfg.id.clone();
        let now = chrono::Local::now();
        let app = Self {
            shell: TooltipShell::from_config(cfg, 0, 0),
            mode: mode.clone(),
            data: None,
            search_query: String::new(),
            trash_confirm: false,
            music_search_query: String::new(),
            music_search_results: Vec::new(),
            music_selected_idx: 0,
            music_scroll_y: 0.0,
            music_scroll_accum: 0.0,
            music_seek_drag: None,
            music_sources: crate::libraries::backend::music::MusicSources::load(),
            cal_year: now.year(),
            cal_month: now.month(),
            open_calendar_editor: None,
            open_unified_editor: false,
            unified_toggle_error: None,
            unified_active_btn: None,
            open_custom_editor: None,
            custom_active_btn: None,
            custom_error: None,
            last_unified_poll: Instant::now(),
        };
        let task = Task::perform(fetch_data(mode), Message::Loaded);
        (
            app,
            Task::batch(vec![task, TooltipShell::sleep_tick(8, Message::Tick)]),
        )
    }

    pub fn is_music_search_nav(&self) -> bool {
        self.mode == "music" && !self.music_search_results.is_empty()
    }

    pub fn take_open_calendar_editor(&mut self) -> Option<(i32, u32, Option<u32>)> {
        self.open_calendar_editor.take()
    }

    pub fn take_open_unified_editor(&mut self) -> bool {
        std::mem::replace(&mut self.open_unified_editor, false)
    }

    pub fn take_open_custom_editor(&mut self) -> Option<Option<String>> {
        self.open_custom_editor.take()
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Tick => {
                use crate::overlays::tooltip_engine::TooltipShell;
                let Some(next_ms) =
                    self.shell
                        .step_tick(AUTO_MS, self.unified_active_btn.is_none(), Some(1000))
                else {
                    return Task::none();
                };
                let mut tasks = Vec::new();
                if self.shell.closing_at.is_none() {
                    if self.mode == "music"
                        && self.last_unified_poll.elapsed() >= std::time::Duration::from_secs(1)
                    {
                        self.last_unified_poll = Instant::now();
                        tasks.push(Task::perform(
                            fetch_data("music".to_string()),
                            Message::Loaded,
                        ));
                    } else if self.mode == "unified"
                        && self.unified_active_btn.is_none()
                        && self.last_unified_poll.elapsed() >= std::time::Duration::from_secs(2)
                    {
                        self.last_unified_poll = Instant::now();
                        tasks.push(Task::perform(
                            fetch_data("unified".to_string()),
                            Message::Loaded,
                        ));
                    } else if self.mode.starts_with("custom:")
                        && self.custom_active_btn.is_none()
                        && self.last_unified_poll.elapsed() >= std::time::Duration::from_secs(2)
                    {
                        self.last_unified_poll = Instant::now();
                        tasks.push(Task::perform(
                            fetch_data(self.mode.clone()),
                            Message::Loaded,
                        ));
                    }
                }
                tasks.push(TooltipShell::sleep_tick(next_ms, Message::Tick));
                return Task::batch(tasks);
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
            }
            Message::KillProcess(pid) => {
                let target = self.mode.clone();
                return Task::batch([
                    Task::perform(SystemCollector::kill_process(pid), |_| Message::Noop),
                    Task::perform(
                        async move {
                            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                            match target.as_str() {
                                "net" => {
                                    let mut sc = SystemCollector::new();
                                    let _ = sc.update_net();
                                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                                    InfoData::Net(sc.update_net())
                                }
                                _ => InfoData::Custom,
                            }
                        },
                        Message::Loaded,
                    ),
                ]);
            }
            Message::Noop => {}
            Message::Loaded(d) => {
                if !(self.mode == "unified" && self.unified_active_btn.is_some()) {
                    // A drag survives the per-second poll; a new track ends it.
                    let same_track = match (&self.data, &d) {
                        (Some(InfoData::Music(Some(old))), InfoData::Music(Some(new))) => {
                            old.url == new.url
                        }
                        _ => false,
                    };
                    if !same_track {
                        self.music_seek_drag = None;
                    }
                    self.data = Some(d);
                }
            }
            Message::Dismiss => {
                self.music_seek_drag = None;
                return self.shell.dismiss_or_reopen(Message::Tick);
            }
            // The bar shell decides what a press under the dropdown opens.
            Message::CapsulePress(_) => {}
            Message::MusicPrev => {
                return Task::perform(
                    async {
                        crate::libraries::backend::music::previous_track().await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::MusicNext => {
                return Task::perform(
                    async {
                        crate::libraries::backend::music::next_track().await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::MusicPlayPause => {
                return Task::perform(
                    async {
                        crate::libraries::backend::music::toggle_play_pause().await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::CyclePlayer => {
                return Task::perform(
                    async {
                        InfoData::Music(crate::libraries::backend::music::cycle_and_poll().await)
                    },
                    Message::Loaded,
                );
            }
            // Dragging the bar only moves the label and the thumb. The player
            // gets one seek when the user lets go, so no stale poll result can
            // pull the thumb back while the drag is still running.
            Message::MusicSeekPreview(secs) => {
                self.music_seek_drag = Some(secs);
            }
            Message::MusicSeekCommit => {
                let Some(secs) = self.music_seek_drag.take() else {
                    return Task::none();
                };
                return Task::perform(
                    async move {
                        InfoData::Music(crate::libraries::backend::music::seek_and_poll(secs).await)
                    },
                    Message::Loaded,
                );
            }
            Message::MusicSetVolume(vol) => {
                return Task::perform(
                    async move {
                        InfoData::Music(
                            crate::libraries::backend::music::set_volume_and_poll(vol).await,
                        )
                    },
                    Message::Loaded,
                );
            }
            Message::MusicOpenFolder(url) => {
                return Task::perform(
                    async move {
                        crate::libraries::backend::MprisBackend::open_track_folder(url.as_deref())
                            .await;
                    },
                    |_| Message::Noop,
                );
            }
            Message::UnifiedAction(idx, btn_idx) => {
                self.last_unified_poll = Instant::now();
                self.shell.touch();
                self.unified_toggle_error = None;
                self.unified_active_btn = Some((idx, btn_idx));
                let s = ShellSettings::load();
                if let Some(item) = s.modules.unified_items.get(idx).cloned() {
                    let mode = self.mode.clone();
                    return Task::perform(
                        async move {
                            let err = crate::libraries::backend::unified::checks::trigger_button(
                                &item, btn_idx,
                            )
                            .await
                            .err();
                            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                            let data = fetch_data(mode).await;
                            (err, data)
                        },
                        |(err, data)| Message::UnifiedActionDone(err, data),
                    );
                }
            }
            Message::UnifiedActionDone(err, d) => {
                self.last_unified_poll = Instant::now();
                self.shell.touch();
                self.unified_active_btn = None;
                self.unified_toggle_error = err;
                self.data = Some(d);
            }
            Message::MusicToggleSource(idx) => {
                self.music_sources.toggle(idx);
                self.music_sources.save();
            }
            Message::MusicSearchChanged(q) => {
                self.music_search_query = q.clone();
                self.music_selected_idx = 0;
                self.music_scroll_y = 0.0;
                self.music_scroll_accum = 0.0;
                if q.trim().is_empty() {
                    self.music_search_results.clear();
                    return Task::none();
                }
                let tag = q.clone();
                let reset_scroll = iced::widget::operation::scroll_to(
                    iced::widget::Id::new("music_scroll"),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                )
                .map(|_: ()| Message::Noop);
                return Task::batch([
                    reset_scroll,
                    Task::perform(
                        async move {
                            crate::libraries::backend::LocalMusicBackend::search_songs(&q).await
                        },
                        move |res| Message::MusicSearchResults(tag.clone(), res),
                    ),
                ]);
            }
            Message::MusicSearchSubmit => {
                return Task::done(Message::MusicPlaySelected);
            }
            Message::MusicSearchResults(query, res) => {
                let _ = crate::libraries::backend::music::accept_search_results(
                    &self.music_search_query,
                    &mut self.music_search_results,
                    &mut self.music_selected_idx,
                    &query,
                    res,
                );
                let max_scroll = music::results_max_scroll(self.music_search_results.len());
                self.music_scroll_y = self.music_scroll_y.clamp(0.0, max_scroll);
            }
            Message::MusicScrolled(y) => {
                let max_scroll = music::results_max_scroll(self.music_search_results.len());
                let y = y.clamp(0.0, max_scroll);
                let snapped = ((y / music::RESULT_PITCH).round() * music::RESULT_PITCH)
                    .clamp(0.0, max_scroll);
                self.music_scroll_y = snapped;
                if (snapped - y).abs() > 0.5 {
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("music_scroll"),
                        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: snapped },
                    )
                    .map(|_: ()| Message::Noop);
                }
            }
            Message::MusicWheel(delta) => {
                let max_scroll = music::results_max_scroll(self.music_search_results.len());
                if max_scroll <= 0.0 {
                    self.music_scroll_accum = 0.0;
                    return Task::none();
                }
                self.music_scroll_accum += delta;
                let steps = self.music_scroll_accum.trunc();
                if steps == 0.0 {
                    return Task::none();
                }
                self.music_scroll_accum -= steps;
                let target_y =
                    (self.music_scroll_y + steps * music::RESULT_PITCH).clamp(0.0, max_scroll);
                if (target_y - self.music_scroll_y).abs() < 0.5 {
                    self.music_scroll_accum = 0.0;
                    return Task::none();
                }
                self.music_scroll_y = target_y;
                return iced::widget::operation::scroll_to(
                    iced::widget::Id::new("music_scroll"),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: 0.0,
                        y: target_y,
                    },
                )
                .map(|_: ()| Message::Tick);
            }
            Message::MusicScrollToFraction(frac) => {
                let max_scroll = music::results_max_scroll(self.music_search_results.len());
                let rows = (max_scroll / music::RESULT_PITCH).max(0.0);
                let target_y = (frac.clamp(0.0, 1.0) * rows).round() * music::RESULT_PITCH;
                let target_y = target_y.clamp(0.0, max_scroll);
                self.music_scroll_y = target_y;
                self.music_scroll_accum = 0.0;
                return iced::widget::operation::scroll_to(
                    iced::widget::Id::new("music_scroll"),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: 0.0,
                        y: target_y,
                    },
                )
                .map(|_: ()| Message::Noop);
            }
            Message::MusicSelectNext => {
                if !self.music_search_results.is_empty() {
                    self.music_selected_idx =
                        (self.music_selected_idx + 1).min(self.music_search_results.len() - 1);
                    let target_y = music_result_scroll_y(self.music_selected_idx)
                        .min(music::results_max_scroll(self.music_search_results.len()));
                    self.music_scroll_y = target_y;
                    self.music_scroll_accum = 0.0;
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("music_scroll"),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: target_y,
                        },
                    )
                    .map(|_: ()| Message::Tick);
                }
            }
            Message::MusicSelectPrev => {
                if !self.music_search_results.is_empty() {
                    self.music_selected_idx = self.music_selected_idx.saturating_sub(1);
                    let target_y = music_result_scroll_y(self.music_selected_idx)
                        .min(music::results_max_scroll(self.music_search_results.len()));
                    self.music_scroll_y = target_y;
                    self.music_scroll_accum = 0.0;
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("music_scroll"),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: target_y,
                        },
                    )
                    .map(|_: ()| Message::Tick);
                }
            }
            Message::MusicPlaySelected => {
                if self
                    .music_search_results
                    .get(self.music_selected_idx)
                    .is_some()
                {
                    let urls: Vec<String> = self
                        .music_search_results
                        .iter()
                        .map(|(_, u)| u.clone())
                        .collect();
                    let idx = self.music_selected_idx;
                    return play_queue_task(urls, idx);
                }
            }
            Message::MusicPlaySong(url) => {
                if let Some(idx) = self
                    .music_search_results
                    .iter()
                    .position(|(_, u)| u == &url)
                {
                    let urls: Vec<String> = self
                        .music_search_results
                        .iter()
                        .map(|(_, u)| u.clone())
                        .collect();
                    return play_queue_task(urls, idx);
                }
            }
            Message::MusicTrashConfirm => {
                self.trash_confirm = true;
            }
            Message::MusicTrashExecute(url) => {
                eprintln!("[trash] music panel asked to trash {url:?}");
                self.trash_confirm = false;
                // Redraw with the track that plays next, so the card never
                // keeps a track that is already in the Trash.
                return Task::perform(
                    async move {
                        crate::libraries::backend::MprisBackend::trash_current_track(
                            url.as_deref(),
                        )
                        .await;
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::CalendarPrevMonth => {
                self.shell.touch();
                if self.cal_month <= 1 {
                    self.cal_year -= 1;
                    self.cal_month = 12;
                } else {
                    self.cal_month -= 1;
                }
                self.data = Some(InfoData::Calendar(ClockBackend::compute_calendar(
                    self.cal_year,
                    self.cal_month,
                )));
            }
            Message::CalendarNextMonth => {
                self.shell.touch();
                if self.cal_month >= 12 {
                    self.cal_year += 1;
                    self.cal_month = 1;
                } else {
                    self.cal_month += 1;
                }
                self.data = Some(InfoData::Calendar(ClockBackend::compute_calendar(
                    self.cal_year,
                    self.cal_month,
                )));
            }
            Message::CalendarToday => {
                self.shell.touch();
                let now = chrono::Local::now();
                self.cal_year = now.year();
                self.cal_month = now.month();
                self.data = Some(InfoData::Calendar(ClockBackend::compute_calendar(
                    self.cal_year,
                    self.cal_month,
                )));
            }
            Message::CalendarOpenEditor(target) => {
                let (y, mo, d) = match target {
                    Some((y, mo, d)) => (y, mo, Some(d)),
                    None => (self.cal_year, self.cal_month, None),
                };
                self.open_calendar_editor = Some((y, mo, d));
                self.shell.should_close = true;
            }
            Message::UnifiedOpenEditor => {
                self.open_unified_editor = true;
                self.shell.should_close = true;
            }
            Message::CustomOpenEditor(id_opt) => {
                self.open_custom_editor = Some(id_opt);
                self.shell.should_close = true;
            }
            Message::CustomAction(btn_idx) => {
                self.shell.touch();
                self.custom_error = None;
                self.custom_active_btn = Some(btn_idx);
                let s = ShellSettings::load();
                if let Some(def) = s.custom_module(&self.mode).cloned() {
                    if let Some(btn) = def.buttons.get(btn_idx).cloned() {
                        let mode = self.mode.clone();
                        return Task::perform(
                            async move {
                                let err = crate::libraries::backend::custom::trigger_custom_button(
                                    &def, &btn,
                                )
                                .await
                                .err();
                                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                                let data = fetch_data(mode).await;
                                (err, data)
                            },
                            |(err, data)| Message::CustomActionDone(err, data),
                        );
                    }
                }
            }
            Message::CustomActionDone(err, d) => {
                self.shell.touch();
                self.custom_active_btn = None;
                self.custom_error = err;
                self.data = Some(d);
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        self.shell.draw(
            |anim| {
                self.build_content(
                    &self.shell.theme,
                    &self.shell.settings,
                    anim.opacity,
                    self.shell.h as f32,
                )
            },
            Message::Dismiss,
            Message::CapsulePress,
        )
    }

    fn build_content<'a>(
        &'a self,
        t: &ShellTheme,
        settings: &ShellSettings,
        alpha: f32,
        total_h: f32,
    ) -> Element<'a, Message> {
        let a = crate::libraries::style::fade(alpha);
        let muted = a(t.muted);

        let fs = settings.bar.tooltip_font_size;
        let spec = self.shell.row_spec(16.0);
        let ctx = TipCtx {
            t,
            settings,
            spec,
            fs,
            total_h,
            alpha,
            slope: spec.edge_slope(settings.bar.control_border_width),
        };
        let vpad = crate::libraries::style::V_PAD;
        let gap = crate::libraries::style::GAP;

        let mut y = vpad;
        let mut col = column![].spacing(gap).width(Length::Fill);

        if let Some(d) = &self.data {
            match d {
                InfoData::Calendar(c) => {
                    col = self.render_calendar(c, col, &mut y, ctx);
                }
                InfoData::Music(track_opt) => {
                    col = self.render_music(track_opt, col, &mut y, ctx);
                }
                InfoData::Unified(custom_items) => {
                    col = self.render_unified(custom_items, col, &mut y, ctx);
                }
                InfoData::Net(net) => {
                    col = self.render_net(net, col, &mut y, ctx);
                }
                InfoData::Clock(cols) => {
                    col = self.render_clock(cols, col, &mut y, ctx);
                }
                InfoData::Custom => {
                    col = self.render_custom(col, &mut y, ctx);
                }
                InfoData::CustomModule { def, body, ok } => {
                    col = self.render_custom_module(def, body, *ok, col, &mut y, ctx);
                }
            }
        } else {
            let header = header_row("LOADING...", muted, fs, None);
            col = col.push(spec.row(header, y + 16.0, 32.0));
        }

        container(col)
            .padding(inset_y(vpad))
            .width(Length::Fixed(self.shell.geo.surface_w))
            .height(Length::Fixed(self.shell.h as f32))
            .clip(true)
            .into()
    }
}

/// Play the queue at `idx`, then reload the panel once the player has it.
fn play_queue_task(urls: Vec<String>, idx: usize) -> Task<Message> {
    Task::perform(
        async move {
            crate::libraries::backend::LocalMusicBackend::play_queue(&urls, idx).await;
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            fetch_data("music".to_string()).await
        },
        Message::Loaded,
    )
}

async fn fetch_data(mode: String) -> InfoData {
    match mode.as_str() {
        "calendar" => InfoData::Calendar(ClockBackend::compute_calendar(0, 0)),
        "music" => InfoData::Music(crate::libraries::backend::poll_track().await.0),
        "unified" => {
            let s = ShellSettings::load();
            let items = crate::libraries::backend::unified::checks::check_unified_items(
                &s.modules.unified_items,
            )
            .await;
            InfoData::Unified(items)
        }
        "net" => {
            let mut sc = SystemCollector::new();
            let _ = sc.update_net(); // Prime global rate
            let _ = sc.get_top_net_procs_bandwidth(); // Prime process bandwidth
            tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;
            let mut net = sc.update_net();
            net.top_procs = sc.get_top_net_procs_bandwidth(); // Calculate delta
            InfoData::Net(net)
        }
        "clock" => InfoData::Clock(ClockBackend::get_world_matrix()),
        _ if mode.starts_with("custom:") => {
            let s = ShellSettings::load();
            if let Some(def) = s.custom_module(&mode).cloned() {
                let (body, ok) = if let Some(ref bcmd) = def.body_cmd {
                    match crate::libraries::backend::custom::run_command_capture(bcmd, None).await {
                        Ok(out) => (out, true),
                        Err(e) => (e, false),
                    }
                } else if def.exec_mode == crate::libraries::config::settings::CustomExecMode::Poll
                {
                    let st = crate::libraries::backend::custom::run_poll_command(&def).await;
                    let txt = if st.tooltip_text.is_empty() {
                        st.bar_text
                    } else {
                        st.tooltip_text
                    };
                    (txt, st.ok)
                } else {
                    (format!("Streaming: {}", def.exec), true)
                };
                InfoData::CustomModule {
                    def: Box::new(def),
                    body,
                    ok,
                }
            } else {
                InfoData::Custom
            }
        }
        _ => InfoData::Custom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_result_scroll_steps_match_row_pitch() {
        assert_eq!(music::RESULT_PITCH, 34.0);
        assert_eq!(music_result_scroll_y(0), 0.0);
        assert_eq!(music_result_scroll_y(1), 0.0);
        assert_eq!(music_result_scroll_y(2), music::RESULT_PITCH);
        assert_eq!(music_result_scroll_y(3), 2.0 * music::RESULT_PITCH);
        assert_eq!(
            music_result_scroll_y(4) - music_result_scroll_y(3),
            music::RESULT_PITCH
        );
    }

    #[test]
    fn music_results_scroll_matches_the_rows() {
        assert_eq!(music::results_content_h(0), 0.0);
        assert_eq!(music::results_content_h(1), music::RESULT_ROW_H);
        assert_eq!(
            music::results_content_h(4),
            4.0 * music::RESULT_ROW_H + 3.0 * music::RESULT_GAP
        );
        assert_eq!(music::results_content_h(4), music::RESULTS_H);
        assert_eq!(music::results_max_scroll(4), 0.0);
        assert_eq!(
            music::results_max_scroll(5),
            music::results_content_h(5) - music::RESULTS_H
        );
    }
}
