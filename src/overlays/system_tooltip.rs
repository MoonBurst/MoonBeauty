use crate::libraries::style::TextExt;
use iced::widget::{button, column, container, row, text, Stack};
use iced::{Alignment, Color, Element, Length, Task, Theme};
use std::time::Instant;

use crate::libraries::backend::system::{GpuInfo, ProcessItem, SystemCollector};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;

use crate::libraries::style::flat_btn;
use crate::libraries::style::inset_y;
use crate::overlays::tooltip_common::{
    proc_kill_row, slanted_search_bar, truncate_proc_name, InBarTooltipConfig, SlantedRowSpec,
};
use crate::overlays::tooltip_engine::TooltipShell;

const AUTO_MS: u128 = 10_000;

#[derive(Debug, Clone)]
pub enum Data {
    Cpu(crate::libraries::backend::system::CpuMetrics),
    Gpu(crate::libraries::backend::system::GpuMetrics),
    Ram(crate::libraries::backend::system::RamMetrics),
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Loaded(Data),
    Dismiss,
    /// A press on a bar module under this dropdown's surface.
    CapsulePress(String),
    KillProcess(u32),
    Noop,
    SearchChanged(String),
    Scrolled(f32),
    ScrollToFraction(f32),
    CycleGpu,
}

pub struct App {
    pub shell: TooltipShell,
    target: String,
    data: Option<Data>,
    search_query: String,
    scroll_y: f32,
    gpu_list: Vec<GpuInfo>,
    selected_gpu: usize,
    last_poll: Instant,
}

impl App {
    pub fn new_in_bar(cfg: &InBarTooltipConfig) -> (Self, Task<Message>) {
        let target = cfg.id.clone();
        let (min_w, min_h) = if target == "ram" { (540, 480) } else { (0, 0) };
        let shell = TooltipShell::from_config(cfg, min_w, min_h);
        let gpu_list = if target == "gpu" {
            SystemCollector::list_gpus_sync()
        } else {
            Vec::new()
        };
        let selected_gpu = if target == "gpu" {
            select_gpu_index(&gpu_list, &shell.settings.hardware.gpu_selected_id)
        } else {
            0
        };
        let app = Self {
            shell,
            target: target.clone(),
            data: None,
            search_query: String::new(),
            scroll_y: 0.0,
            gpu_list,
            selected_gpu,
            last_poll: Instant::now(),
        };
        Self::boot_with_app(app, target)
    }

    fn boot_with_app(app: Self, target: String) -> (Self, Task<Message>) {
        let task = if target == "cpu" {
            Task::perform(async { SystemCollector::collect_all().await.0 }, |d| {
                Message::Loaded(Data::Cpu(d))
            })
        } else if target == "gpu" {
            let info = app
                .gpu_list
                .get(app.selected_gpu)
                .cloned()
                .unwrap_or_default();
            Task::perform(
                async move {
                    // Run the blocking file I/O on a background thread so it
                    // doesn't freeze the iced event loop during animation.
                    tokio::task::spawn_blocking(move || {
                        tokio::runtime::Handle::current()
                            .block_on(SystemCollector::collect_gpu_by_info(&info))
                    })
                    .await
                    .unwrap_or_default()
                },
                |d| Message::Loaded(Data::Gpu(d)),
            )
        } else if target == "ram" {
            Task::perform(async { SystemCollector::collect_all_pss().await.1 }, |d| {
                Message::Loaded(Data::Ram(d))
            })
        } else {
            eprintln!(
                "[sys-tooltip] FATAL: unknown target={:?}; expected cpu|gpu|ram",
                target
            );
            std::process::exit(2);
        };
        (
            app,
            Task::batch(vec![task, TooltipShell::sleep_tick(8, Message::Tick)]),
        )
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Tick => {
                let Some(next_ms) = self.shell.step_tick(AUTO_MS, true, Some(1000)) else {
                    return Task::none();
                };
                let mut tasks = Vec::new();
                if self.shell.closing_at.is_none()
                    && self.last_poll.elapsed()
                        >= std::time::Duration::from_secs(match self.target.as_str() {
                            "ram" => 5,
                            "gpu" => 2,
                            _ => 1,
                        })
                {
                    self.last_poll = Instant::now();
                    let target = self.target.clone();
                    let gpu_info = self
                        .gpu_list
                        .get(self.selected_gpu)
                        .cloned()
                        .unwrap_or_default();
                    tasks.push(Task::perform(
                        async move {
                            match target.as_str() {
                                "cpu" => Data::Cpu(
                                    async { SystemCollector::collect_all().await.0 }.await,
                                ),
                                "gpu" => {
                                    Data::Gpu(SystemCollector::collect_gpu_by_info(&gpu_info).await)
                                }
                                _ => Data::Ram(
                                    async { SystemCollector::collect_all_pss().await.1 }.await,
                                ),
                            }
                        },
                        Message::Loaded,
                    ));
                }
                tasks.push(TooltipShell::sleep_tick(next_ms, Message::Tick));
                return Task::batch(tasks);
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
                self.scroll_y = 0.0;
                return iced::widget::operation::scroll_to(
                    iced::widget::Id::new("sys_proc_scroll"),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                );
            }
            Message::Scrolled(y) => {
                self.scroll_y = y.max(0.0);
            }
            Message::ScrollToFraction(frac) => {
                let target_y = frac.clamp(0.0, 1.0) * self.max_scroll();
                self.scroll_y = target_y;
                return iced::widget::operation::scroll_to(
                    iced::widget::Id::new("sys_proc_scroll"),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: 0.0,
                        y: target_y,
                    },
                );
            }
            Message::Loaded(d) => {
                self.data = Some(d);
            }
            Message::Dismiss => {
                // `dismiss` starts the close; a press while it is closing picks
                // the dropdown back up from the frame on screen.
                if self.shell.dismiss() || self.shell.reopen() {
                    return TooltipShell::sleep_tick(8, Message::Tick);
                }
            }
            // The bar shell decides what a press under the dropdown opens.
            Message::CapsulePress(_) => {}
            Message::KillProcess(pid) => {
                let target = self.target.clone();
                let gpu_info = self
                    .gpu_list
                    .get(self.selected_gpu)
                    .cloned()
                    .unwrap_or_default();
                return Task::batch([
                    Task::perform(SystemCollector::kill_process(pid), |_| Message::Noop),
                    Task::perform(
                        async move {
                            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                            match target.as_str() {
                                "cpu" => Data::Cpu(
                                    async { SystemCollector::collect_all().await.0 }.await,
                                ),
                                "gpu" => {
                                    Data::Gpu(SystemCollector::collect_gpu_by_info(&gpu_info).await)
                                }
                                _ => Data::Ram(
                                    async { SystemCollector::collect_all_pss().await.1 }.await,
                                ),
                            }
                        },
                        Message::Loaded,
                    ),
                ]);
            }
            Message::CycleGpu => {
                if !self.gpu_list.is_empty() {
                    self.scroll_y = 0.0;
                    self.selected_gpu = (self.selected_gpu + 1) % self.gpu_list.len();
                    let info = self.gpu_list[self.selected_gpu].clone();
                    crate::dbg_log!("[gpu-cycle] now {}", info.name);
                    return Task::perform(
                        async move { SystemCollector::collect_gpu_by_info(&info).await },
                        |d| Message::Loaded(Data::Gpu(d)),
                    );
                }
            }
            Message::Noop => {}
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let anim = self.shell.anim();
        let content = self.build_content(&self.shell.theme, &self.shell.settings, anim.opacity);
        // The dropdown surface also covers the capsule it belongs to, so a
        // press there has to close it, like clicking the bar capsule would.
        self.shell.render_frame(
            &anim,
            content,
            Some(Box::new(|capsule: Option<&str>| match capsule {
                Some(id) => Message::CapsulePress(id.to_string()),
                None => Message::Dismiss,
            })),
        )
    }
}

fn render_proc_row(
    p: &ProcessItem,
    t: &ShellTheme,
    total_ram_gib: Option<f32>,
    is_gpu: bool,
    font_size: u16,
    alpha: f32,
    row_w: f32,
    row_h: f32,
    slant_right: bool,
    tooltip_slope: f32,
) -> Element<'static, Message> {
    let metric_str = if is_gpu {
        p.metric.clone()
    } else if let Some(total) = total_ram_gib {
        let rss_mib = leading_number(&p.metric);
        let total_mib = (total.max(0.01) as f64) * 1024.0;
        let pct = (rss_mib / total_mib * 100.0).clamp(0.0, 100.0);
        if rss_mib >= 1024.0 {
            format!("{:.1}% · {:.1}G", pct, rss_mib / 1024.0)
        } else {
            format!("{:.1}% · {:.0}M", pct, rss_mib)
        }
    } else {
        p.metric.clone()
    };
    proc_kill_row(
        truncate_proc_name(&p.name),
        metric_str,
        140.0,
        Message::KillProcess(p.pid),
        t,
        font_size,
        alpha,
        row_w,
        row_h,
        slant_right,
        tooltip_slope,
    )
}

fn leading_number(s: &str) -> f64 {
    let first = s.split_whitespace().next().unwrap_or("");
    first.trim_end_matches('%').parse().unwrap_or(0.0)
}

struct DiagonalScrollbar {
    y_top: f32,
    list_h: f32,
    content_h: f32,
    scroll_y: f32,
    total_h: f32,
    surface_w: f32,
    /// Left edge of the body where it meets the capsule, in surface coords.
    body_left: f32,
    body_w: f32,
    /// Signed slide of the body's sides over the full height: positive when
    /// the body leans right, negative when it leans left.
    shear: f32,
    half_tt: f32,
    rail_color: Color,
    thumb_color: Color,
}

impl DiagonalScrollbar {
    /// Centre of the rail at a local y. The rail sits on the body's right
    /// edge, which slides with the body's lean, so it must move the same way
    /// the edge does (and it lives in surface coordinates because the edge
    /// travels outside the body's top-row width).
    fn track_cx(&self, local_y: f32) -> f32 {
        let global_y = self.y_top + local_y;
        let frac = (global_y / self.total_h.max(1.0)).clamp(0.0, 1.0);
        let border_x = self.body_left + self.body_w + self.shear * frac - self.half_tt;
        (border_x - 8.0).clamp(6.0, (self.surface_w - 6.0).max(6.0))
    }
}

impl iced::widget::canvas::Program<Message> for DiagonalScrollbar {
    type State = bool;

    fn update(
        &self,
        dragging: &mut Self::State,
        event: &iced::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Option<iced::widget::Action<Message>> {
        use iced::mouse;
        if self.content_h <= self.list_h + 1.0 {
            *dragging = false;
            return None;
        }
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pt) = cursor.position_in(bounds) {
                    if (pt.x - self.track_cx(pt.y)).abs() <= 10.0 {
                        *dragging = true;
                        let frac = (pt.y / bounds.height.max(1.0)).clamp(0.0, 1.0);
                        return Some(iced::widget::Action::publish(Message::ScrollToFraction(
                            frac,
                        )));
                    }
                }
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if *dragging => {
                if let Some(pt) = cursor.position() {
                    let frac = ((pt.y - bounds.y) / bounds.height.max(1.0)).clamp(0.0, 1.0);
                    return Some(iced::widget::Action::publish(Message::ScrollToFraction(
                        frac,
                    )));
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if *dragging => {
                *dragging = false;
                return Some(iced::widget::Action::publish(Message::Noop));
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
        if self.content_h <= self.list_h + 1.0 {
            return vec![frame.into_geometry()];
        }
        let h = bounds.height.max(1.0);
        if !h.is_finite() || h <= 8.0 {
            return vec![frame.into_geometry()];
        }

        let rail_hw = 1.5;
        let (rx0, rx1) = (self.track_cx(2.0), self.track_cx(h - 2.0));
        let rail_path = iced::widget::canvas::Path::new(|b| {
            b.move_to(iced::Point::new(rx0 - rail_hw, 2.0));
            b.line_to(iced::Point::new(rx0 + rail_hw, 2.0));
            b.line_to(iced::Point::new(rx1 + rail_hw, h - 2.0));
            b.line_to(iced::Point::new(rx1 - rail_hw, h - 2.0));
            b.close();
        });
        frame.fill(&rail_path, self.rail_color);

        let track_span = (h - 4.0).max(1.0);
        let min_thumb = 24.0_f32.min(track_span);
        let thumb_h = ((self.list_h / self.content_h) * track_span).clamp(min_thumb, track_span);
        let max_scroll = (self.content_h - self.list_h).max(1.0);
        let scroll_frac = (self.scroll_y / max_scroll).clamp(0.0, 1.0);
        let ty0 = 2.0 + scroll_frac * (track_span - thumb_h);
        let ty1 = ty0 + thumb_h;
        let (tx0, tx1) = (self.track_cx(ty0), self.track_cx(ty1));
        let thumb_hw = 2.5;
        let thumb_path = iced::widget::canvas::Path::new(|b| {
            b.move_to(iced::Point::new(tx0 - thumb_hw, ty0));
            b.line_to(iced::Point::new(tx0 + thumb_hw, ty0));
            b.line_to(iced::Point::new(tx1 + thumb_hw, ty1));
            b.line_to(iced::Point::new(tx1 - thumb_hw, ty1));
            b.close();
        });
        frame.fill(&thumb_path, self.thumb_color);

        vec![frame.into_geometry()]
    }
}

impl App {
    fn max_scroll(&self) -> f32 {
        let Some(d) = &self.data else {
            return 0.0;
        };
        let raw = match d {
            Data::Cpu(c) => &c.top_procs,
            Data::Gpu(g) => &g.top_procs,
            Data::Ram(r) => &r.top_procs,
        };
        let q = self.search_query.to_lowercase();
        let count = raw
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .count();
        let fs = self.shell.settings.bar.tooltip_font_size;
        let proc_h = fs as f32 + 10.0;
        let proc_gap = 2.0;
        let vpad = 14.0;
        let gap = 8.0;
        let header_h = fs as f32 + 16.0;
        let search_h = 40.0;
        let y = vpad + header_h + gap + search_h + gap;
        let list_h = (self.shell.h as f32 - vpad - y).max(60.0);
        let content_h = (count as f32) * proc_h + (count.saturating_sub(1) as f32) * proc_gap;
        (content_h - list_h).max(0.0)
    }

    fn render_search_bar<'a>(
        &'a self,
        t: &ShellTheme,
        settings: &ShellSettings,
        alpha: f32,
        y: f32,
        spec: SlantedRowSpec,
        fs: u16,
        tooltip_slope: f32,
        gap: f32,
    ) -> (Element<'a, Message>, f32) {
        slanted_search_bar(
            &self.search_query,
            Message::SearchChanged,
            t,
            settings.bar.control_border_width,
            alpha,
            y,
            spec,
            fs,
            tooltip_slope,
            gap,
            self.shell.opened.elapsed().as_millis() as u64,
        )
    }

    fn render_proc_list<'a>(
        &'a self,
        raw_procs: &'a [ProcessItem],
        total_ram_gib: Option<f32>,
        is_gpu: bool,
        empty_msg: &'static str,
        no_match_msg: &'static str,
        t: &ShellTheme,
        fs: u16,
        alpha: f32,
        y: f32,
        vpad: f32,
        spec: SlantedRowSpec,
        tooltip_slope: f32,
    ) -> Element<'a, Message> {
        let muted = Color {
            a: t.muted.a * alpha,
            ..t.muted
        };
        let total_h = spec.total_h;
        let w_f = spec.w_f;
        let proc_h = fs as f32 + 10.0;
        let proc_gap = 2.0;
        let q = self.search_query.to_lowercase();
        let mut items: Vec<&ProcessItem> = raw_procs
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .collect();
        items.sort_by(|a, b| {
            leading_number(&b.metric)
                .partial_cmp(&leading_number(&a.metric))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        if items.is_empty() {
            let msg = if raw_procs.is_empty() {
                empty_msg
            } else {
                no_match_msg
            };
            let empty_el: Element<'a, Message> = container(
                text(msg)
                    .size((fs.saturating_sub(4).max(9)) as f32)
                    .color(muted)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .into();
            return spec.row(empty_el, y + 10.0, 20.0);
        }

        let list_h = (total_h - vpad - y).max(60.0);
        let mut procs_col = column![]
            .spacing(proc_gap)
            .width(Length::Fixed(spec.surface_w));
        for (i, &p) in items.iter().enumerate() {
            let screen_y = (y + (i as f32) * (proc_h + proc_gap) - self.scroll_y + proc_h * 0.5)
                .clamp(0.0, total_h);
            let inner_w = spec.inner_w().max(10.0);
            let proc_row = render_proc_row(
                p,
                t,
                total_ram_gib,
                is_gpu,
                fs,
                alpha,
                inner_w,
                proc_h,
                spec.slant_right,
                tooltip_slope,
            );
            procs_col = procs_col.push(spec.row(proc_row, screen_y, proc_h));
        }

        let content_h =
            (items.len() as f32) * proc_h + (items.len().saturating_sub(1) as f32) * proc_gap;
        let scroll_el: Element<'a, Message> = iced::widget::scrollable(procs_col)
            .id(iced::widget::Id::new("sys_proc_scroll"))
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fixed(spec.surface_w))
            .height(Length::Fixed(list_h))
            .on_scroll(|vp| Message::Scrolled(vp.absolute_offset().y))
            .into();

        let half_tt = self.shell.settings.bar.control_border_width * 0.5;
        let diag_bar: Element<'a, Message> = iced::widget::canvas::Canvas::new(DiagonalScrollbar {
            y_top: y,
            list_h,
            content_h,
            scroll_y: self.scroll_y,
            total_h,
            surface_w: spec.surface_w,
            body_left: spec.body_left,
            body_w: w_f,
            shear: spec.shear,
            half_tt,
            rail_color: Color {
                a: t.muted.a * alpha * 0.35,
                ..t.muted
            },
            thumb_color: Color {
                a: t.text.a * alpha,
                ..t.text
            },
        })
        .width(Length::Fixed(spec.surface_w))
        .height(Length::Fixed(list_h))
        .into();

        Stack::new()
            .push(scroll_el)
            .push(diag_bar)
            .width(Length::Fixed(spec.surface_w))
            .height(Length::Fixed(list_h))
            .into()
    }
    fn build_content<'a>(
        &'a self,
        t: &ShellTheme,
        settings: &ShellSettings,
        alpha: f32,
    ) -> Element<'a, Message> {
        let a = move |c: Color| Color {
            a: c.a * alpha,
            ..c
        };
        let text_col = a(t.text);
        let muted = a(t.muted);

        let fs = settings.bar.tooltip_font_size;
        let spec = self.shell.row_spec(16.0);
        let total_h = spec.total_h;
        let slant_h = spec.slant_h;
        let half_tt = settings.bar.control_border_width * 0.5;
        // The tooltip's actual edge slope: slant measured over the path height (h - 2 * half_border)
        let tooltip_slope = slant_h / (total_h - 2.0 * half_tt);
        // One-time diagnostic
        {
            use std::sync::atomic::{AtomicBool, Ordering};
            static SHOWN: AtomicBool = AtomicBool::new(false);
            if !SHOWN.swap(true, Ordering::Relaxed) {
                eprintln!(
                    "[slope-diag] tooltip h={:.1} slant={:.2} slope={:.4}",
                    total_h, slant_h, tooltip_slope
                );
            }
        }
        let vpad = 14.0;
        let gap = 8.0;

        let mut y = vpad;
        let mut col = column![].spacing(gap).width(Length::Fill);

        if let Some(d) = &self.data {
            match d {
                Data::Cpu(c) => {
                    let q = self.search_query.to_lowercase();
                    let header_title = if q.is_empty() {
                        format!("CPU METRICS · {}%", c.usage_pct)
                    } else {
                        let sum_pct: f64 = c
                            .top_procs
                            .iter()
                            .filter(|p| p.name.to_lowercase().contains(&q))
                            .map(|p| leading_number(&p.metric))
                            .sum();
                        format!("CPU METRICS · {:.1}%", sum_pct)
                    };

                    let header_h = fs as f32 + 16.0;
                    let header: Element<'_, Message> = row![
                        text(header_title)
                            .size((fs.max(12)) as f32)
                            .bold()
                            .color(text_col)
                            .wrapping(iced::widget::text::Wrapping::None),
                        iced::widget::space::horizontal(),
                    ]
                    .align_y(Alignment::Center)
                    .width(Length::Fill)
                    .into();
                    col = spec.push(col, &mut y, header, header_h, gap);

                    let (search_el, new_y) =
                        self.render_search_bar(t, settings, alpha, y, spec, fs, tooltip_slope, gap);
                    col = col.push(search_el);
                    y = new_y;

                    col = col.push(self.render_proc_list(
                        &c.top_procs,
                        None,
                        false,
                        "(no CPU processes tracked)",
                        "(no match)",
                        t,
                        fs,
                        alpha,
                        y,
                        vpad,
                        spec,
                        tooltip_slope,
                    ));
                }
                Data::Gpu(g) => {
                    let header_h = fs as f32 + 16.0;
                    let multi = self.gpu_list.len() > 1;
                    let q = self.search_query.to_lowercase();
                    let usage_label = if q.is_empty() {
                        format!("{}%", g.usage_pct)
                    } else {
                        let matching: Vec<&ProcessItem> = g
                            .top_procs
                            .iter()
                            .filter(|p| p.name.to_lowercase().contains(&q))
                            .collect();
                        let has_pct = matching.iter().any(|p| p.metric.contains('%'));
                        let has_mib = matching.iter().any(|p| p.metric.contains("MiB"));
                        if has_pct || !has_mib {
                            let sum_pct: f64 = matching
                                .iter()
                                .filter(|p| p.metric.contains('%'))
                                .map(|p| leading_number(&p.metric))
                                .sum();
                            format!("{:.1}%", sum_pct)
                        } else {
                            let sum_mib: f64 =
                                matching.iter().map(|p| leading_number(&p.metric)).sum();
                            format!("{:.0}M", sum_mib)
                        }
                    };
                    let header_label = if multi {
                        format!("GPU: {} ({})  ▼", g.name, usage_label)
                    } else {
                        format!("GPU: {} ({})", g.name, usage_label)
                    };

                    let header_el: Element<'_, Message> = if multi {
                        button(
                            row![
                                text(header_label)
                                    .size((fs.max(12)) as f32)
                                    .bold()
                                    .color(text_col)
                                    .wrapping(iced::widget::text::Wrapping::None),
                                iced::widget::space::horizontal(),
                            ]
                            .align_y(Alignment::Center)
                            .width(Length::Fill),
                        )
                        .on_press(Message::CycleGpu)
                        .padding(0)
                        .width(Length::Fill)
                        .style(flat_btn)
                        .into()
                    } else {
                        row![
                            text(header_label)
                                .size((fs.max(12)) as f32)
                                .bold()
                                .color(text_col)
                                .wrapping(iced::widget::text::Wrapping::None),
                            iced::widget::space::horizontal(),
                        ]
                        .align_y(Alignment::Center)
                        .width(Length::Fill)
                        .into()
                    };
                    col = spec.push(col, &mut y, header_el, header_h, gap);

                    let (search_el, new_y) =
                        self.render_search_bar(t, settings, alpha, y, spec, fs, tooltip_slope, gap);
                    col = col.push(search_el);
                    y = new_y;

                    col = col.push(self.render_proc_list(
                        &g.top_procs,
                        Some(g.vram_total_gib as f32),
                        true,
                        "(no GPU processes tracked)",
                        "(no match)",
                        t,
                        fs,
                        alpha,
                        y,
                        vpad,
                        spec,
                        tooltip_slope,
                    ));
                }
                Data::Ram(r) => {
                    let total = r.total_gib.max(0.01);
                    let q = self.search_query.to_lowercase();
                    let header_title = if q.is_empty() {
                        let used_gib = (r.total_gib - r.available_gib).max(0.0);
                        format!("RAM USAGE · {:.1}/{:.1}G", used_gib, r.total_gib)
                    } else {
                        let sum_mib: f64 = r
                            .top_procs
                            .iter()
                            .filter(|p| p.name.to_lowercase().contains(&q))
                            .map(|p| leading_number(&p.metric))
                            .sum();
                        if sum_mib >= 1024.0 {
                            format!("RAM USAGE · {:.2}G", sum_mib / 1024.0)
                        } else {
                            format!("RAM USAGE · {:.0}M", sum_mib)
                        }
                    };

                    let header_h = fs as f32 + 16.0;
                    let header: Element<'_, Message> = row![
                        text(header_title)
                            .size((fs.max(12)) as f32)
                            .bold()
                            .color(text_col)
                            .wrapping(iced::widget::text::Wrapping::None),
                        iced::widget::space::horizontal(),
                    ]
                    .align_y(Alignment::Center)
                    .width(Length::Fill)
                    .into();
                    col = spec.push(col, &mut y, header, header_h, gap);

                    let (search_el, new_y) =
                        self.render_search_bar(t, settings, alpha, y, spec, fs, tooltip_slope, gap);
                    col = col.push(search_el);
                    y = new_y;

                    col = col.push(self.render_proc_list(
                        &r.top_procs,
                        Some(total),
                        false,
                        "(no RAM processes tracked)",
                        "(no match)",
                        t,
                        fs,
                        alpha,
                        y,
                        vpad,
                        spec,
                        tooltip_slope,
                    ));
                }
            }
        } else {
            let header_h = fs as f32 + 16.0;
            let header: Element<'_, Message> = row![
                text("LOADING METRICS...")
                    .size((fs.max(12)) as f32)
                    .color(muted)
                    .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::space::horizontal(),
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into();
            col = col.push(spec.row(header, y + header_h * 0.5, header_h));
        }

        container(col)
            .padding(inset_y(vpad))
            .width(Length::Fixed(self.shell.surface_w))
            .height(Length::Fixed(self.shell.h as f32))
            .clip(true)
            .into()
    }
}

fn select_gpu_index(gpu_list: &[GpuInfo], selected_id: &str) -> usize {
    gpu_list
        .iter()
        .position(|g| g.card_id == selected_id)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{select_gpu_index, DiagonalScrollbar};
    use crate::libraries::backend::system::GpuInfo;
    use iced::Color;

    fn bar(shear: f32) -> DiagonalScrollbar {
        DiagonalScrollbar {
            y_top: 0.0,
            list_h: 200.0,
            content_h: 400.0,
            scroll_y: 0.0,
            total_h: 400.0,
            surface_w: 400.0,
            body_left: 20.0,
            body_w: 200.0,
            shear,
            half_tt: 2.0,
            rail_color: Color::BLACK,
            thumb_color: Color::BLACK,
        }
    }

    #[test]
    fn scrollbar_rail_follows_the_body_lean() {
        // Right edge sits 8px inside the body's border, at the body's top row.
        let edge = 20.0 + 200.0 - 2.0 - 8.0;
        let right = bar(100.0);
        assert!((right.track_cx(0.0) - edge).abs() < 0.01);
        assert!((right.track_cx(400.0) - (edge + 100.0)).abs() < 0.01);

        // A body leaning left must carry the rail left, not right.
        let left = bar(-100.0);
        assert!((left.track_cx(400.0) - (edge - 100.0)).abs() < 0.01);
    }

    fn gpu(card_id: &str) -> GpuInfo {
        GpuInfo {
            card_id: card_id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn selects_configured_secondary_gpu() {
        let gpus = vec![gpu("card0"), gpu("card1"), gpu("nvidia0")];
        assert_eq!(select_gpu_index(&gpus, "card1"), 1);
        assert_eq!(select_gpu_index(&gpus, "nvidia0"), 2);
    }

    #[test]
    fn falls_back_to_zero_when_missing_or_empty() {
        let gpus = vec![gpu("card0"), gpu("card1")];
        assert_eq!(select_gpu_index(&gpus, "card99"), 0);
        assert_eq!(select_gpu_index(&[], "card1"), 0);
    }
}
