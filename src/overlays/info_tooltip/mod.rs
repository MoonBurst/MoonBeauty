mod buttons;
mod calendar;
mod music;
mod unified;
mod net;
mod clock;
mod custom;
mod net_proc;
use buttons::*;

use iced::widget::{button, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Color, Element, Length, Padding, Task};
use std::time::Instant;

use crate::libraries::backend::unified::checks::UnifiedItemStatus;
use crate::libraries::backend::system::ProcessItem;
use crate::libraries::backend::{ClockBackend, MprisTrack, SystemCollector};
use crate::libraries::backend::clock::CalendarEventKind;
use chrono::Datelike as _;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::shape_box::{ShapeBox, ShapeType, SlantSide};
use crate::libraries::style::TextExt;

use crate::overlays::tooltip_common::{slanted_row, InBarTooltipConfig};

const AUTO_MS: u128 = 15_000;

#[derive(Debug, Clone)]
pub enum InfoData {
    Calendar(crate::libraries::backend::CalendarViewData),
    Music(Option<MprisTrack>),
    Unified(Vec<UnifiedItemStatus>),
    Net(crate::libraries::backend::NetMetrics),
    Clock(Vec<crate::libraries::backend::WorldZoneColumn>),
    Custom,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Loaded(InfoData),
    Dismiss,
    MusicPrev,
    MusicNext,
    MusicPlayPause,
    CyclePlayer,
    MusicSeek(f64),
    MusicSetVolume(u8),
    MusicOpenFolder(Option<String>),
    MusicTrashConfirm,
    MusicTrashExecute(Option<String>),
    MusicSearchChanged(String),
    MusicSearchSubmit,
    MusicSearchResults(Vec<(String, String)>),
    MusicPlaySong(String),
    MusicSelectNext,
    MusicSelectPrev,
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
    Noop,
}

pub struct App {
    opened: Instant,
    last_interaction: Instant,
    mode: String,
    data: Option<InfoData>,
    grow_right: bool,
    w: u32,
    h: u32,
    drop_ms: f32,
    expand_ms: f32,
    w_start: f32,
    slant_l: SlantSide,
    #[allow(dead_code)]
    slant_r: SlantSide,
    closing_at: Option<crate::overlays::tooltip_engine::ClosingState>,
    search_query: String,
    trash_confirm: bool,
    anim_frame: u64,
    settings: ShellSettings,
    theme: ShellTheme,
    music_search_query: String,
    music_search_results: Vec<(String, String)>,
    music_selected_idx: usize,
    music_sources: crate::libraries::backend::music::MusicSources,
    cal_year: i32,
    cal_month: u32,
    open_calendar_editor: Option<(i32, u32, Option<u32>)>,
    open_unified_editor: bool,
    unified_toggle_error: Option<String>,
    unified_active_btn: Option<(usize, usize)>,
    last_unified_poll: Instant,
    pub should_close: bool,
}

impl App {
    pub fn new_in_bar(cfg: &InBarTooltipConfig) -> (Self, Task<Message>) {
        let mode = cfg.id.clone();
        let settings = ShellSettings::load();
        let theme = ShellTheme::from_settings(&settings);
        let now = chrono::Local::now();
        let app = Self {
            opened: Instant::now(),
            last_interaction: Instant::now(),
            mode: mode.clone(),
            data: None,
            grow_right: cfg.grow_right,
            w: cfg.w,
            w_start: cfg.cap_w,
            slant_l: cfg.slant_l,
            slant_r: cfg.slant_r,
            h: cfg.h,
            drop_ms: cfg.drop_ms,
            expand_ms: cfg.expand_ms,
            closing_at: None,
            search_query: String::new(),
            trash_confirm: false,
            anim_frame: 0,
            settings,
            theme,
            music_search_query: String::new(),
            music_search_results: Vec::new(),
            music_selected_idx: 0,
            music_sources: crate::libraries::backend::music::MusicSources::load(),
            cal_year: now.year(),
            cal_month: now.month(),
            open_calendar_editor: None,
            open_unified_editor: false,
            unified_toggle_error: None,
            unified_active_btn: None,
            last_unified_poll: Instant::now(),
            should_close: false,
        };
        let task = Task::perform(fetch_data(mode), Message::Loaded);
        (
            app,
            Task::batch(vec![
                task,
                Task::perform(
                    async { tokio::time::sleep(std::time::Duration::from_millis(4)).await },
                    |_| Message::Tick,
                ),
            ]),
        )
    }

    fn snapshot_for_close(&self) -> crate::overlays::tooltip_engine::ClosingState {
        crate::overlays::tooltip_common::snapshot_closing_state(
            self.opened,
            self.w_start,
            self.w as f32,
            self.h as f32,
            if self.mode == "clock" { 0.0 } else { self.theme.slant_width },
            self.settings.bar_height,
            self.drop_ms,
            self.expand_ms,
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

    pub fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Tick => {
                self.anim_frame = self.anim_frame.wrapping_add(1);

                let mut tasks = Vec::new();

                // Keep the tooltip live if it's the music player (~1 sec)
                // ONLY do this if we aren't currently closing!
                if self.mode == "music" && self.anim_frame.is_multiple_of(250) && self.closing_at.is_none() {
                    tasks.push(Task::perform(fetch_data("music".to_string()), Message::Loaded));
                }
                if self.mode == "unified" && self.closing_at.is_none() && self.unified_active_btn.is_none() && self.last_unified_poll.elapsed() >= std::time::Duration::from_secs(2) {
                    self.last_unified_poll = Instant::now();
                    tasks.push(Task::perform(fetch_data("unified".to_string()), Message::Loaded));
                }

                let elapsed_ms = self.opened.elapsed().as_millis() as u64;
                if std::env::var_os("MBS_TICK_DIAG").is_some() {
                    eprintln!("[tick] frame={} elapsed={}ms", self.anim_frame, elapsed_ms);
                }

                if let Some(t) = &self.closing_at {
                    if t.started.elapsed().as_millis() > (self.drop_ms * 3.0) as u128 {
                        self.should_close = true;
                        return Task::none();
                    }
                } else if self.unified_active_btn.is_none() && self.last_interaction.elapsed().as_millis() > AUTO_MS {
                    self.should_close = true;
                    return Task::none();
                }

                let next_ms: u64 = if elapsed_ms < 2000 || self.closing_at.is_some() {
                    std::env::var("MBS_TICK_MS")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .filter(|n| *n >= 1 && *n <= 100)
                        .unwrap_or(4)
                } else {
                    100
                };

                tasks.push(Task::perform(
                    async move { tokio::time::sleep(std::time::Duration::from_millis(next_ms)).await },
                    |_| Message::Tick,
                ));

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
                    self.data = Some(d);
                }
            }
            Message::Dismiss => {
                if self.closing_at.is_none() {
                    let snap = self.snapshot_for_close();
                    self.closing_at = Some(snap);
                }
            }
            Message::MusicPrev => {
                return Task::perform(
                    async {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = tokio::process::Command::new(exe)
                                .arg("--music-previous")
                                .status()
                                .await;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::MusicNext => {
                return Task::perform(
                    async {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = tokio::process::Command::new(exe)
                                .arg("--music-next")
                                .status()
                                .await;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::MusicPlayPause => {
                return Task::perform(
                    async {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = tokio::process::Command::new(exe)
                                .arg("--music-play-pause")
                                .status()
                                .await;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::CyclePlayer => {
                // Cycle to next player (or pause current), then re-fetch
                // so the tooltip shows the new state. 500ms gives the
                // bar time to complete the async cycle.
                return Task::perform(
                    async {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = tokio::process::Command::new(exe)
                                .arg("--music-cycle")
                                .status()
                                .await;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::MusicSeek(secs) => {
                return Task::perform(
                    async move {
                        let _ = crate::libraries::backend::MprisBackend::set_position(secs).await;
                        let _ = crate::libraries::backend::LocalMusicBackend::seek(secs).await;
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        crate::libraries::backend::MprisBackend::clear_cache();
                        crate::libraries::backend::LocalMusicBackend::clear_cache();
                        fetch_data("music".to_string()).await
                    },
                    Message::Loaded,
                );
            }
            Message::MusicSetVolume(vol) => {
                return Task::perform(
                    async move {
                        let _ = crate::libraries::backend::MprisBackend::set_volume(vol).await;
                        let _ = crate::libraries::backend::LocalMusicBackend::set_volume(vol).await;
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        crate::libraries::backend::MprisBackend::clear_cache();
                        crate::libraries::backend::LocalMusicBackend::clear_cache();
                        fetch_data("music".to_string()).await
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
                self.last_interaction = Instant::now();
                self.unified_toggle_error = None;
                self.unified_active_btn = Some((idx, btn_idx));
                let s = ShellSettings::load();
                if let Some(item) = s.unified_items.get(idx).cloned() {
                    let mode = self.mode.clone();
                    return Task::perform(
                        async move {
                            let err = crate::libraries::backend::unified::checks::trigger_button(&item, btn_idx)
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
                self.last_interaction = Instant::now();
                self.unified_active_btn = None;
                self.unified_toggle_error = err;
                self.data = Some(d);
            }
            Message::MusicToggleSource(idx) => {
                match idx {
                    0 => self.music_sources.local = !self.music_sources.local,
                    1 => self.music_sources.spotify = !self.music_sources.spotify,
                    2 => self.music_sources.browser = !self.music_sources.browser,
                    _ => {}
                }
                self.music_sources.save();
            }
            Message::MusicSearchChanged(q) => {
                self.music_search_query = q.clone();
                self.music_selected_idx = 0;
                if q.is_empty() {
                    self.music_search_results.clear();
                    return Task::none();
                }
                return Task::perform(
                    async move { crate::libraries::backend::LocalMusicBackend::search_songs(&q).await },
                    Message::MusicSearchResults,
                );
            }
            Message::MusicSearchSubmit => {
                return Task::done(Message::MusicPlaySelected);
            }
            Message::MusicSearchResults(res) => {
                self.music_search_results = res;
                self.music_selected_idx = 0;
            }
            Message::MusicSelectNext => {
                if !self.music_search_results.is_empty() {
                    self.music_selected_idx =
                        (self.music_selected_idx + 1).min(self.music_search_results.len() - 1);
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("music_scroll"),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: (self.music_selected_idx as f32 * 32.0 - 60.0).max(0.0),
                        },
                    )
                    .map(|_: ()| Message::Tick);
                }
            }
            Message::MusicSelectPrev => {
                if !self.music_search_results.is_empty() {
                    self.music_selected_idx = self.music_selected_idx.saturating_sub(1);
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("music_scroll"),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: (self.music_selected_idx as f32 * 24.0 - 40.0).max(0.0),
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
                    return Task::perform(
                        async move {
                            crate::libraries::backend::LocalMusicBackend::play_queue(&urls, idx).await;
                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                            fetch_data("music".to_string()).await
                        },
                        Message::Loaded,
                    );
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
                    return Task::perform(
                        async move {
                            crate::libraries::backend::LocalMusicBackend::play_queue(&urls, idx).await;
                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                            fetch_data("music".to_string()).await
                        },
                        Message::Loaded,
                    );
                }
            }
            Message::MusicTrashConfirm => {
                self.trash_confirm = true;
            }
            Message::MusicTrashExecute(url) => {
                self.trash_confirm = false;
                return Task::perform(
                    async move {
                        crate::libraries::backend::MprisBackend::trash_current_track(
                            url.as_deref(),
                        )
                        .await;
                    },
                    |_| Message::Noop,
                );
            }
            Message::CalendarPrevMonth => {
                self.opened = Instant::now();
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
                self.opened = Instant::now();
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
                self.opened = Instant::now();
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
                self.should_close = true;
            }
            Message::UnifiedOpenEditor => {
                self.open_unified_editor = true;
                self.should_close = true;
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let settings = &self.settings;
        let theme = &self.theme;
        let effective_h = self.h as f32;

        let is_clock = self.mode == "clock";
        // For the keystone (clock) we pass slant_base=0. The octagon draw path
        // doesn't use `slant` at all — it uses `cut`. Passing 0 forces
        // compute() to lock width at the capsule's width during the drop phase,
        // then expand symmetrically during the expand phase (instead of growing
        // width by slant-coupling during drop like the parallelogram does).
        let slant_base = if is_clock { 0.0 } else { theme.slant_width };

        let anim = if let Some(t) = &self.closing_at {
            crate::overlays::tooltip_engine::compute_close_from(
                t.started.elapsed().as_millis() as f32,
                t.from_w,
                t.from_h,
                t.from_opacity,
                self.w_start,
                self.w as f32,
                slant_base,
                settings.bar_height as f32,
                self.drop_ms,
            )
        } else {
            crate::overlays::tooltip_engine::compute(
                self.opened.elapsed().as_millis() as f32,
                self.w_start,
                self.w as f32,
                effective_h,
                slant_base,
                settings.bar_height as f32,
                self.drop_ms,
                self.expand_ms,
            )
        };

        // Clock gets an octagon; every other info tooltip gets the parallelogram.
        let bg_view: Element<'_, Message> = if is_clock {
            let oct = crate::overlays::tooltip_engine::OctagonBg {
                w: anim.w,
                h: anim.h,
                cut: anim.cut,
                background: theme.background,
                border_color: theme.text,
                border_width: theme.control_border_width,
                frame: self.opened.elapsed().as_millis() as u64,
            };
            oct.view()
        } else {
            let slant_h = theme.slant_width * (anim.h / settings.bar_height.max(1) as f32);
            let para = crate::overlays::tooltip_engine::ParallelogramBg {
                w: anim.w,
                h: anim.h,
                slant: slant_h,
                slant_right: self.slant_l == SlantSide::Right,
                background: theme.background,
                border_color: theme.text,
                border_width: theme.control_border_width,
                frame: self.opened.elapsed().as_millis() as u64,
            };
            para.view()
        };

        // Clock: content and outer box both centered. Other modes preserve
        // the existing left/right grow behavior.
        let align = if is_clock {
            iced::alignment::Horizontal::Center
        } else if self.grow_right {
            iced::alignment::Horizontal::Left
        } else {
            iced::alignment::Horizontal::Right
        };
        let content: Element<'_, Message> =
            self.build_content(theme, settings, anim.opacity, effective_h);
        let clipped = crate::overlays::tooltip_engine::clip_content(content, anim.w, anim.h, align);
        let stacked = iced::widget::container(Stack::new().push(bg_view).push(clipped))
            .width(Length::Fixed(anim.w))
            .height(Length::Fixed(anim.h))
            .clip(true);
        crate::overlays::tooltip_engine::align_to_side(stacked.into(), align)
    }

    fn build_content<'a>(
        &'a self,
        t: &ShellTheme,
        settings: &ShellSettings,
        alpha: f32,
        total_h: f32,
    ) -> Element<'a, Message> {
        let a = move |c: Color| Color {
            a: c.a * alpha,
            ..c
        };
        let muted = a(t.muted);
        let half_tt = settings.control_border_width * 0.5;

        let fs = settings.tooltip_font_size;
        let bar_h = settings.bar_height.max(1) as f32;
        let slant_h = t.slant_width * (total_h / bar_h);
        let slant_right = self.slant_l == SlantSide::Right;
        let tooltip_slope = slant_h / (total_h - 2.0 * half_tt);
        let safe = 16.0;
        let vpad = 14.0;
        let gap = 8.0;
        let w_f = self.w as f32;

        let mut y = vpad;
        let mut col = column![].spacing(gap).width(Length::Fill);


        if let Some(d) = &self.data {
            match d {
                InfoData::Calendar(c) => {
                    col = self.render_calendar(c, col, &mut y, t, settings, total_h, slant_h, slant_right, safe, w_f, alpha);
                }
                InfoData::Music(track_opt) => {
                    col = self.render_music(track_opt, col, &mut y, t, settings, total_h, slant_h, slant_right, safe, w_f, alpha);
                }
                InfoData::Unified(custom_items) => {
                    col = self.render_unified(custom_items, col, &mut y, t, settings, total_h, slant_h, slant_right, safe, w_f, alpha);
                }
                InfoData::Net(net) => {
                    col = self.render_net(net, col, &mut y, t, settings, total_h, slant_h, slant_right, safe, w_f, alpha, tooltip_slope);
                }
                InfoData::Clock(cols) => {
                    col = self.render_clock(cols, col, &mut y, t, settings, total_h, safe, w_f, alpha);
                }
                InfoData::Custom => {
                    col = self.render_custom(col, &mut y, t, settings, total_h, slant_h, slant_right, safe, w_f, alpha);
                }
            }
        } else {
            let header = row![
                text("LOADING...").size((fs) as f32).color(muted),
                iced::widget::space::horizontal(),
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill);
            col = col.push(slanted_row(
                header.into(),
                y + 16.0,
                total_h,
                slant_h,
                slant_right,
                safe,
                w_f,
                32.0,
            ));
        }

        container(col)
            .padding(Padding {
                top: vpad,
                right: 0.0,
                bottom: vpad,
                left: 0.0,
            })
            .width(Length::Fixed(self.w as f32))
            .height(Length::Fixed(self.h as f32))
            .clip(true)
            .into()
    }
}

async fn fetch_data(mode: String) -> InfoData {
    match mode.as_str() {
        "calendar" => InfoData::Calendar(ClockBackend::compute_calendar(0, 0)),
        "music" => InfoData::Music(crate::libraries::backend::poll_track().await.0),
        "unified" => {
            let s = ShellSettings::load();
            let items = crate::libraries::backend::unified::checks::check_unified_items(&s.unified_items).await;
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
        _ => InfoData::Custom,
    }
}
