use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Size, Theme};
use std::sync::OnceLock;

pub struct Anim {
    pub w: f32,
    pub h: f32,
    pub slant: f32,
    pub cut: f32,
    pub opacity: f32,
}

/// Snapshot of animation state at the moment close was triggered.
#[derive(Debug, Clone, Copy)]
pub struct ClosingState {
    pub started: std::time::Instant,
    pub from_w: f32,
    pub from_h: f32,
    pub from_opacity: f32,
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}


/// Read once. `MBS_TOOLTIP_PAUSE_MS` lets tests inject a pause between
/// the height and width animation phases. Per-frame `getenv` was ~120
/// wasted syscalls/sec at 60 Hz.
pub(crate) fn tooltip_pause_ms() -> f32 {
    static V: OnceLock<f32> = OnceLock::new();
    *V.get_or_init(|| {
        std::env::var("MBS_TOOLTIP_PAUSE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    })
}

/// Cached `MBS_TICK_DIAG` check.
pub(crate) fn tick_diag_enabled() -> bool {
    static V: OnceLock<bool> = OnceLock::new();
    *V.get_or_init(|| std::env::var_os("MBS_TICK_DIAG").is_some())
}

/// Cached `MBS_TICK_MS` override (validated to 1..=100).
pub(crate) fn tick_ms_override() -> Option<u64> {
    static V: OnceLock<Option<u64>> = OnceLock::new();
    *V.get_or_init(|| {
        std::env::var("MBS_TICK_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .filter(|n| *n >= 1 && *n <= 100)
    })
}

fn animated_canvas<M: 'static, P: canvas::Program<M> + 'static>(
    program: P,
    w: f32,
    h: f32,
    frame: u64,
) -> Element<'static, M> {
    let canvas_el: Element<'static, M> = canvas::Canvas::new(program)
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .into();
    // Force a tree diff using a zero-height Space widget whose width toggles by
    // frame % 2 so Iced 0.14 redraws the canvas at 60fps without text shaping.
    let marker_el: Element<'static, M> = iced::widget::Space::new()
        .width(Length::Fixed((frame % 2) as f32))
        .height(Length::Fixed(0.0))
        .into();
    iced::widget::Stack::new()
        .push(canvas_el)
        .push(marker_el)
        .into()
}

pub fn compute(
    elapsed_ms: f32,
    cap_w: f32,
    final_w: f32,
    h_end: f32,
    slant_base: f32,
    bar_h: f32,
    drop_ms: f32,
    expand_ms: f32,
) -> Anim {
    let pause_ms = tooltip_pause_ms();
    // The capsule cuts `slant_base` px over its own (shorter) box, so the
    // dropdown must divide by that height to keep the same slant angle.
    let cap_h = crate::bar::geometry::capsule_height(bar_h);
    let slant_at = |h: f32| slant_base * (h / cap_h);
    let cap_core = (cap_w - slant_base).max(1.0);
    let slant_end = slant_at(h_end);
    let final_core = (final_w - slant_end).max(cap_core);
    let h_t = (elapsed_ms / drop_ms.max(1.0)).clamp(0.0, 1.0);
    let h = smoothstep(h_t) * h_end;
    let slant_h = slant_at(h);
    let w_start = drop_ms + pause_ms;
    let w_t = ((elapsed_ms - w_start) / expand_ms.max(1.0)).clamp(0.0, 1.0);
    let core = cap_core + (final_core - cap_core) * smoothstep(w_t);
    let w = core + slant_h;
    let o_start = w_start + expand_ms;
    let opacity_ms = (drop_ms * 0.6).max(1.0);
    let o_t = ((elapsed_ms - o_start) / opacity_ms).clamp(0.0, 1.0);
    let opacity = o_t * (2.0 - o_t);
    let cut = (w.min(h) * 0.15).max(0.0);
    Anim {
        w,
        h,
        slant: slant_h,
        cut,
        opacity,
    }
}

/// Interrupt-safe close: same choreography as `compute_close`, but
/// starts from the captured (from_w, from_h, from_opacity). Duration
/// scales with how much width still needs to shrink, so a tooltip
/// 30%-open closes proportionally faster than one at 100%.
pub fn compute_close_from(
    elapsed_ms: f32,
    from_w: f32,
    from_h: f32,
    from_opacity: f32,
    cap_w: f32,
    final_w: f32,
    slant_base: f32,
    bar_h: f32,
    base_ms: f32,
) -> Anim {
    let cap_h = crate::bar::geometry::capsule_height(bar_h);
    let slant_at = |h: f32| slant_base * (h / cap_h);
    let cap_core = (cap_w - slant_base).max(1.0);
    let from_slant = slant_at(from_h);
    let from_core = (from_w - from_slant).max(cap_core);

    let full_width_range = (final_w - cap_w).max(1.0);
    let remaining_width = (from_w - cap_w).max(0.0);
    let frac = (remaining_width / full_width_range).clamp(0.0, 1.0);
    // sqrt so a barely-open tooltip still gets a visible ~150ms close.
    let scale = frac.sqrt().max(0.15);

    let fade_ms = (base_ms * 0.4 * scale).max(1.0);
    let width_ms = (base_ms * 0.7 * scale).max(1.0);
    let height_ms = (base_ms * 0.8 * scale).max(1.0);

    let o_t = (elapsed_ms / fade_ms).clamp(0.0, 1.0);
    let opacity = from_opacity * (1.0 - o_t * o_t);

    let w_elapsed = (elapsed_ms - fade_ms).max(0.0);
    let w_t = (w_elapsed / width_ms).clamp(0.0, 1.0);
    let core = from_core + (cap_core - from_core) * w_t * w_t * w_t;

    let h_elapsed = (elapsed_ms - fade_ms - width_ms).max(0.0);
    let h_t = (h_elapsed / height_ms).clamp(0.0, 1.0);
    let h = from_h * (1.0 - h_t * h_t * h_t);

    let slant_h = slant_at(h);
    let w_final = core + slant_h;
    let cut = (w_final.min(h) * 0.15).max(0.0);

    Anim {
        w: w_final,
        h,
        slant: slant_h,
        cut,
        opacity,
    }
}

pub struct ParallelogramBg {
    pub w: f32,
    pub h: f32,
    pub slant: f32,
    pub slant_right: bool,
    pub background: Color,
    pub border_color: Color,
    pub border_width: f32,
    /// Per-frame counter. Iced 0.14's reactive renderer skips repaints
    /// when the widget tree is identical. Varying a layout widget via this
    /// counter forces the tree to diff and the canvas to redraw at 60fps.
    pub frame: u64,
}

impl ParallelogramBg {
    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let (w, h, frame) = (self.w, self.h, self.frame);
        let inner = TooltipBg {
            w: self.w,
            h: self.h,
            slant: self.slant,
            slant_right: self.slant_right,
            background: self.background,
            border_color: self.border_color,
            border_width: self.border_width,
        };
        animated_canvas(inner, w, h, frame)
    }
}

pub struct TooltipBg {
    pub w: f32,
    pub h: f32,
    pub slant: f32,
    pub slant_right: bool,
    pub background: Color,
    pub border_color: Color,
    pub border_width: f32,
}

impl<Message> canvas::Program<Message> for TooltipBg {
    // Tracks last-rendered (bounds, w, h, slant). Redraws only when the
    // animation actually produces new geometry — not on every event.
    type State = Option<(Rectangle, f32, f32, f32)>;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &iced::Event,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Option<iced::widget::Action<Message>> {
        let key = (bounds, self.w, self.h, self.slant);
        if *state != Some(key) {
            *state = Some(key);
            return Some(iced::widget::Action::request_redraw());
        }
        None
    }
    fn draw(
        &self,
        _s: &Self::State,
        renderer: &iced::Renderer,
        _t: &Theme,
        bounds: Rectangle,
        _c: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if tick_diag_enabled() {
            use std::sync::Mutex;
            static LAST: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();
            let m = LAST.get_or_init(|| Mutex::new(None));
            let mut g = m.lock().unwrap();
            let now = std::time::Instant::now();
            if let Some(prev) = *g {
                let us = now.duration_since(prev).as_micros() as f64;
                eprintln!("[tick-diag] dt_ms={:.2}", us / 1000.0);
            }
            *g = Some(now);
        }

        // Use bounds, not self.w/self.h. When the parent clips the canvas
        // (e.g., a fixed-height container), bounds is smaller than self.h
        // and self.w. Drawing at self.w/self.h would overshoot the visible area.
        let bw = self.border_width;
        let half = bw / 2.0;
        let w = bounds.width;
        let h = bounds.height;
        // Scale slant so slope matches when the canvas is clipped shorter.
        let sl = self.slant * (h / self.h.max(1.0));
        // Keep the bottom border + fill safely inside the visible canvas.
        let border_inset = bw.max(4.0);

        // Fill path — bottom at h - border_inset, not self.h.
        let path = if self.slant_right {
            Path::new(|b| {
                b.move_to(Point::new(sl + half, half));
                b.line_to(Point::new(w - half, half));
                b.line_to(Point::new(w - sl - half, h - border_inset));
                b.line_to(Point::new(half, h - border_inset));
                b.close();
            })
        } else {
            Path::new(|b| {
                b.move_to(Point::new(half, half));
                b.line_to(Point::new(w - sl - half, half));
                b.line_to(Point::new(w - half, h - border_inset));
                b.line_to(Point::new(sl + half, h - border_inset));
                b.close();
            })
        };
        if self.background.a > 0.0 {
            frame.fill(&path, self.background);
        }

        if bw > 0.0 && self.border_color.a > 0.0 {
            // Parallelogram corner x-coords:
            //   slant_right=true  (\ \): top-left=sl+half, top-right=w-half, bot-left=half, bot-right=w-sl-half
            //   slant_right=false (/ /): top-left=half, top-right=w-sl-half, bot-left=sl+half, bot-right=w-half
            let (top_left_x, top_right_x, bot_left_x, bot_right_x) = if self.slant_right {
                (sl + half, w - half, half, w - sl - half)
            } else {
                (half, w - sl - half, sl + half, w - half)
            };

            // Top border — spans the parallelogram's top edge exactly
            let top_w = (top_right_x - top_left_x).max(1.0);
            frame.fill_rectangle(
                Point::new(top_left_x, half),
                Size::new(top_w, bw),
                self.border_color,
            );

            // Bottom border — spans the parallelogram's bottom edge exactly
            let bot_w = (bot_right_x - bot_left_x).max(1.0);
            frame.fill_rectangle(
                Point::new(bot_left_x, h - border_inset - bw),
                Size::new(bot_w, bw),
                self.border_color,
            );

            // Diagonal sides — stroked, connecting the corners above
            let stroke = Stroke::default()
                .with_color(self.border_color)
                .with_width(bw);
            if self.slant_right {
                let left_edge = Path::new(|b| {
                    b.move_to(Point::new(sl + half, half));
                    b.line_to(Point::new(half, h - border_inset));
                });
                let right_edge = Path::new(|b| {
                    b.move_to(Point::new(w - half, half));
                    b.line_to(Point::new(w - sl - half, h - border_inset));
                });
                frame.stroke(&left_edge, stroke);
                frame.stroke(&right_edge, stroke);
            } else {
                let left_edge = Path::new(|b| {
                    b.move_to(Point::new(half, half));
                    b.line_to(Point::new(sl + half, h - border_inset));
                });
                let right_edge = Path::new(|b| {
                    b.move_to(Point::new(w - sl - half, half));
                    b.line_to(Point::new(w - half, h - border_inset));
                });
                frame.stroke(&left_edge, stroke);
                frame.stroke(&right_edge, stroke);
            }
        }
        vec![frame.into_geometry()]
    }
}

pub fn clip_content<'a, Message: 'a>(
    content: Element<'a, Message>,
    anim_w: f32,
    anim_h: f32,
    align: iced::alignment::Horizontal,
) -> Element<'a, Message> {
    iced::widget::container(content)
        .width(Length::Fixed(anim_w))
        .height(Length::Fixed(anim_h))
        .align_x(align)
        .align_y(iced::alignment::Vertical::Top)
        .clip(true)
        .into()
}

pub fn align_to_side<'a, Message: 'a>(
    el: Element<'a, Message>,
    align: iced::alignment::Horizontal,
) -> Element<'a, Message> {
    iced::widget::container(el)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(align)
        .align_y(iced::alignment::Vertical::Top)
        .into()
}

// ── OctagonBg: same animation cadence as ParallelogramBg but with 8
// equal corner cuts (diamond-cornered rectangle). Used by whichever bar
// module sits in the center/keystone slot.

pub struct OctagonBg {
    pub w: f32,
    pub h: f32,
    pub cut: f32,
    pub background: Color,
    pub border_color: Color,
    pub border_width: f32,
    pub frame: u64,
}

impl OctagonBg {
    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let (w, h, frame) = (self.w, self.h, self.frame);
        let inner = OctagonCanvas {
            w: self.w,
            h: self.h,
            cut: self.cut,
            background: self.background,
            border_color: self.border_color,
            border_width: self.border_width,
        };
        animated_canvas(inner, w, h, frame)
    }
}

pub struct TooltipShell {
    pub opened: std::time::Instant,
    pub last_interaction: std::time::Instant,
    pub grow_right: bool,
    pub w: u32,
    pub h: u32,
    pub drop_ms: f32,
    pub expand_ms: f32,
    pub w_start: f32,
    pub slant_l: crate::libraries::style::shape_box::SlantSide,
    pub closing_at: Option<ClosingState>,
    pub anim_frame: u64,
    pub settings: crate::libraries::config::ShellSettings,
    pub theme: crate::libraries::config::ShellTheme,
    pub is_octagon: bool,
    pub should_close: bool,
}

impl TooltipShell {
    pub fn from_config(
        cfg: &crate::overlays::tooltip_common::InBarTooltipConfig,
        min_w: u32,
        min_h: u32,
    ) -> Self {
        let settings = crate::libraries::config::ShellSettings::load();
        let theme = crate::libraries::config::ShellTheme::from_settings(&settings);
        let now = std::time::Instant::now();
        Self {
            opened: now,
            last_interaction: now,
            grow_right: cfg.grow_right,
            w: cfg.w.max(min_w),
            h: cfg.h.max(min_h),
            drop_ms: cfg.drop_ms,
            expand_ms: cfg.expand_ms,
            w_start: cfg.cap_w,
            slant_l: cfg.slant_l,
            closing_at: None,
            anim_frame: 0,
            settings,
            theme,
            is_octagon: cfg.is_keystone,
            should_close: false,
        }
    }

    pub fn row_spec(&self, safe: f32) -> crate::overlays::tooltip_common::SlantedRowSpec {
        let total_h = self.h as f32;
        let cap_h = crate::bar::geometry::capsule_height(self.settings.bar_height.max(1) as f32);
        let slant_h = if self.is_octagon {
            0.0
        } else {
            self.theme.slant_width * (total_h / cap_h)
        };
        crate::overlays::tooltip_common::SlantedRowSpec {
            total_h,
            slant_h,
            slant_right: self.slant_l == crate::libraries::style::shape_box::SlantSide::Right,
            safe,
            w_f: self.w as f32,
            is_octagon: self.is_octagon,
        }
    }

    pub fn sleep_tick<M: Send + 'static>(ms: u64, msg: M) -> iced::Task<M> {
        iced::Task::perform(
            async move { tokio::time::sleep(std::time::Duration::from_millis(ms)).await },
            move |_| msg,
        )
    }

    pub fn touch(&mut self) {
        self.last_interaction = std::time::Instant::now();
    }

    fn slant_base(&self) -> f32 {
        if self.is_octagon { 0.0 } else { self.theme.slant_width }
    }

    pub fn dismiss(&mut self) -> bool {
        if self.closing_at.is_none() {
            self.closing_at = Some(crate::overlays::tooltip_common::snapshot_closing_state(
                self.opened,
                self.w_start,
                self.w as f32,
                self.h as f32,
                self.slant_base(),
                self.settings.bar_height,
                self.drop_ms,
                self.expand_ms,
            ));
            true
        } else {
            false
        }
    }

    pub fn step_tick(
        &mut self,
        auto_ms: u128,
        can_auto_close: bool,
        idle_poll_ms: Option<u64>,
    ) -> Option<u64> {
        self.anim_frame = self.anim_frame.wrapping_add(1);
        let elapsed_ms = self.opened.elapsed().as_millis() as u64;
        if tick_diag_enabled() {
            eprintln!("[tick] frame={} elapsed={}ms", self.anim_frame, elapsed_ms);
        }

        if let Some(t) = &self.closing_at {
            if t.started.elapsed().as_millis() > (self.drop_ms * 3.0) as u128 {
                self.should_close = true;
                return None;
            }
        } else if can_auto_close && self.last_interaction.elapsed().as_millis() > auto_ms {
            self.should_close = true;
            return None;
        }

        let anim_end_ms = (self.drop_ms + self.expand_ms + self.drop_ms * 0.6 + 60.0) as u64;
        if elapsed_ms < anim_end_ms || self.closing_at.is_some() {
            Some(tick_ms_override().unwrap_or(8))
        } else {
            Some(idle_poll_ms.unwrap_or_else(|| (auto_ms as u64).saturating_sub(elapsed_ms).max(50)))
        }
    }

    pub fn anim(&self) -> Anim {
        let slant_base = self.slant_base();
        if let Some(t) = &self.closing_at {
            compute_close_from(
                t.started.elapsed().as_millis() as f32,
                t.from_w,
                t.from_h,
                t.from_opacity,
                self.w_start,
                self.w as f32,
                slant_base,
                self.settings.bar_height as f32,
                self.drop_ms,
            )
        } else {
            compute(
                self.opened.elapsed().as_millis() as f32,
                self.w_start,
                self.w as f32,
                self.h as f32,
                slant_base,
                self.settings.bar_height as f32,
                self.drop_ms,
                self.expand_ms,
            )
        }
    }

    pub fn render_frame<'a, M: 'static>(
        &self,
        anim: &Anim,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        let anim_end_ms = self.drop_ms + self.expand_ms + self.drop_ms * 0.6 + 60.0;
        let frame = if self.closing_at.is_some()
            || (self.opened.elapsed().as_millis() as f32) < anim_end_ms
        {
            self.opened.elapsed().as_millis() as u64
        } else {
            0
        };
        let bg_view: Element<'a, M> = if self.is_octagon {
            OctagonBg {
                w: anim.w,
                h: anim.h,
                cut: anim.cut,
                background: self.theme.background,
                border_color: self.theme.text,
                border_width: self.theme.control_border_width,
                frame,
            }
            .view()
        } else {
            let slant_h = self.theme.slant_width * (anim.h / self.settings.bar_height.max(1) as f32);
            ParallelogramBg {
                w: anim.w,
                h: anim.h,
                slant: slant_h,
                slant_right: self.slant_l == crate::libraries::style::shape_box::SlantSide::Right,
                background: self.theme.background,
                border_color: self.theme.text,
                border_width: self.theme.control_border_width,
                frame,
            }
            .view()
        };

        let align = if self.is_octagon {
            iced::alignment::Horizontal::Center
        } else if self.grow_right {
            iced::alignment::Horizontal::Left
        } else {
            iced::alignment::Horizontal::Right
        };
        let clipped = clip_content(content, anim.w, anim.h, align);
        let stacked = iced::widget::container(iced::widget::Stack::new().push(bg_view).push(clipped))
            .width(Length::Fixed(anim.w))
            .height(Length::Fixed(anim.h))
            .clip(true);
        align_to_side(stacked.into(), align)
    }
}

pub struct OctagonCanvas {
    pub w: f32,
    pub h: f32,
    pub cut: f32,
    pub background: Color,
    pub border_color: Color,
    pub border_width: f32,
}

impl<Message> canvas::Program<Message> for OctagonCanvas {
    // (bounds, w, h, cut) — same redraw-on-change pattern as TooltipBg.
    type State = Option<(Rectangle, f32, f32, f32)>;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &iced::Event,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Option<iced::widget::Action<Message>> {
        let key = (bounds, self.w, self.h, self.cut);
        if *state != Some(key) {
            *state = Some(key);
            return Some(iced::widget::Action::request_redraw());
        }
        None
    }

    fn draw(
        &self,
        _s: &Self::State,
        renderer: &iced::Renderer,
        _t: &Theme,
        bounds: Rectangle,
        _c: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let half = self.border_width / 2.0;

        if w <= 2.0 * half || h <= 2.0 * half {
            return vec![frame.into_geometry()];
        }

        // Clamp the cut so the two corner cuts never overlap the opposite
        // sides. 0.35/0.45 matches ShapeBox::Hexagon's own clamps.
        let cut = self.cut.min(w * 0.35).min(h * 0.45);

        let path = Path::new(|b| {
            b.move_to(Point::new(cut + half, half));
            b.line_to(Point::new(w - cut - half, half));
            b.line_to(Point::new(w - half, cut + half));
            b.line_to(Point::new(w - half, h - cut - half));
            b.line_to(Point::new(w - cut - half, h - half));
            b.line_to(Point::new(cut + half, h - half));
            b.line_to(Point::new(half, h - cut - half));
            b.line_to(Point::new(half, cut + half));
            b.close();
        });

        if self.background.a > 0.0 {
            frame.fill(&path, self.background);
        }
        if self.border_width > 0.0 && self.border_color.a > 0.0 {
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(self.border_color)
                    .with_width(self.border_width),
            );
        }

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::{compute, compute_close_from};

    #[test]
    fn mid_open_close_does_not_snap_above_captured_size() {
        let mid = compute(90.0, 100.0, 380.0, 420.0, 12.0, 42.0, 180.0, 162.0);
        let closed = compute_close_from(
            0.0,
            mid.w,
            mid.h,
            mid.opacity,
            100.0,
            380.0,
            12.0,
            42.0,
            180.0,
        );
        assert!((closed.w - mid.w).abs() < 0.01);
        assert!((closed.h - mid.h).abs() < 0.01);
        assert!((closed.opacity - mid.opacity).abs() < 0.01);
    }
}
