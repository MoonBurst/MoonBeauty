use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::{alignment::Horizontal, Color, Element, Length, Padding, Point, Rectangle, Theme};
use std::sync::OnceLock;

use crate::libraries::style::shape_box::SlantSide;
use crate::libraries::style::slant::{draw_capsule_item, slant_corners, CapsuleItem};

/// Animation state of an open dropdown: how far the body has dropped, how far
/// it has widened toward the screen middle, and how visible it is.
pub struct Anim {
    pub body_h: f32,
    pub ext: f32,
    pub opacity: f32,
}

/// Snapshot of animation state at the moment close was triggered.
#[derive(Debug, Clone, Copy)]
pub struct ClosingState {
    pub started: std::time::Instant,
    pub from_body_h: f32,
    pub from_ext: f32,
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

/// Two steps, in this order: the body drops straight down under the capsule
/// (no widening), then it extends toward the screen middle, then it fades in.
///
/// The body's edges are the capsule's own corners extruded straight down, so
/// during the drop the item is exactly the capsule's silhouette made taller —
/// it cannot appear to grow sideways before it has finished descending.
pub fn compute(
    elapsed_ms: f32,
    body_h_end: f32,
    ext_end: f32,
    drop_ms: f32,
    expand_ms: f32,
) -> Anim {
    let pause_ms = tooltip_pause_ms();
    let h_t = (elapsed_ms / drop_ms.max(1.0)).clamp(0.0, 1.0);
    let body_h = smoothstep(h_t) * body_h_end;
    let w_start = drop_ms + pause_ms;
    let w_t = ((elapsed_ms - w_start) / expand_ms.max(1.0)).clamp(0.0, 1.0);
    let ext = smoothstep(w_t) * ext_end;
    let o_start = w_start + expand_ms;
    let opacity_ms = (drop_ms * 0.6).max(1.0);
    let o_t = ((elapsed_ms - o_start) / opacity_ms).clamp(0.0, 1.0);
    let opacity = o_t * (2.0 - o_t);
    Anim {
        body_h,
        ext,
        opacity,
    }
}

/// Interrupt-safe close: fade, then pull the extension back in, then retract
/// the body upward. Duration scales with how open the item still is, so a
/// tooltip 30%-open closes proportionally faster than one at 100%.
pub fn compute_close_from(
    elapsed_ms: f32,
    from_body_h: f32,
    from_ext: f32,
    from_opacity: f32,
    base_ms: f32,
) -> Anim {
    let scale = 1.0_f32;
    let fade_ms = (base_ms * 0.4 * scale).max(1.0);
    let width_ms = (base_ms * 0.7 * scale).max(1.0);
    let height_ms = (base_ms * 0.8 * scale).max(1.0);

    let o_t = (elapsed_ms / fade_ms).clamp(0.0, 1.0);
    let opacity = from_opacity * (1.0 - o_t * o_t);

    let w_t = ((elapsed_ms - fade_ms).max(0.0) / width_ms).clamp(0.0, 1.0);
    let ext = from_ext * (1.0 - w_t * w_t * w_t);

    let h_t = ((elapsed_ms - fade_ms - width_ms).max(0.0) / height_ms).clamp(0.0, 1.0);
    let body_h = from_body_h * (1.0 - h_t * h_t * h_t);

    Anim {
        body_h,
        ext,
        opacity,
    }
}

/// Width a surface needs to hold a capsule `cap_w` wide and a body `panel_w`
/// wide, with the body growing toward the middle on `grow_right`'s side. The
/// capsule's box is flush with one edge of the surface.
pub fn capsule_item_surface_w(
    cap_w: f32,
    cap_h: f32,
    left_run: f32,
    right_run: f32,
    border_width: f32,
    grow_right: bool,
    panel_w: f32,
    lean: f32,
    body_h: f32,
) -> f32 {
    let h = border_width / 2.0;
    let c = slant_corners(cap_w, h, cap_h - h, left_run, right_run, h);
    let cap_bottom_w = c.bottom_right.x - c.bottom_left.x;
    let ext = (panel_w - cap_bottom_w).max(0.0);
    let w = cap_bottom_w + ext;
    // The widest the body ever gets: full height, fully leaned.
    let shear = lean * body_h;
    let span = if grow_right {
        c.bottom_left.x + w + shear
    } else {
        cap_w - (c.bottom_right.x - w + shear)
    };
    span.max(cap_w)
}

pub struct ParallelogramBg {
    pub w: f32,
    pub h: f32,
    pub angle: crate::libraries::style::SlantAngle,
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
            angle: self.angle,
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
    pub angle: crate::libraries::style::SlantAngle,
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
        let key = (bounds, self.w, self.h, self.angle.slope());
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

        let bw = self.border_width;
        let half = bw / 2.0;
        let w = bounds.width;
        let h = bounds.height;
        let run = self.angle.run(h);
        let lean = if self.slant_right { -run } else { run };
        let border_inset = bw.max(4.0);

        let top = half;
        let bottom = (h - border_inset).max(top);
        crate::libraries::style::slant::draw_slanted_box(
            &mut frame,
            w,
            top,
            bottom,
            lean,
            lean,
            half,
            self.background,
            self.border_color,
            bw,
        );
        vec![frame.into_geometry()]
    }
}

/// One canvas holding the capsule and the dropdown body as a single outline.
/// The body's fill and the whole outline are drawn in one path, so there is no
/// junction to misalign.
pub struct ItemBg {
    pub surface_w: f32,
    pub surface_h: f32,
    pub item: CapsuleItem,
    pub background: Color,
    pub border_color: Color,
    pub border_width: f32,
    pub frame: u64,
}

impl ItemBg {
    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let (w, h, frame) = (self.surface_w, self.surface_h, self.frame);
        animated_canvas(self, w, h, frame)
    }
}

impl<Message> canvas::Program<Message> for ItemBg {
    type State = Option<(Rectangle, f32, f32, f32, f32)>;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &iced::Event,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Option<iced::widget::Action<Message>> {
        let key = (
            bounds,
            self.item.body_h,
            self.item.ext,
            self.item.cap_w,
            self.item.cap_h,
        );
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
        draw_capsule_item(
            &mut frame,
            &self.item,
            self.background,
            self.border_color,
            self.border_width,
        );
        vec![frame.into_geometry()]
    }
}

pub fn clip_content<'a, Message: 'a>(
    content: Element<'a, Message>,
    anim_w: f32,
    anim_h: f32,
    align: Horizontal,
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
    align: Horizontal,
) -> Element<'a, Message> {
    iced::widget::container(el)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(align)
        .align_y(iced::alignment::Vertical::Top)
        .into()
}

// ── OctagonBg: same animation cadence as ParallelogramBg but with 8
// equal corner cuts (diamond-cornered rectangle). Kept for surfaces that ask
// for an octagon explicitly.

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

/// A bar capsule and the dropdown that hangs from it, rendered as one item.
pub struct TooltipShell {
    pub opened: std::time::Instant,
    pub last_interaction: std::time::Instant,
    pub grow_right: bool,
    pub w: u32,
    pub h: u32,
    pub drop_ms: f32,
    pub expand_ms: f32,
    /// Width of the capsule's box, and the width the body starts at.
    pub cap_w: f32,
    /// Height of the capsule's box; the body starts exactly here.
    pub cap_h: f32,
    /// Width of the layer surface, which holds the capsule and the widest body.
    pub surface_w: f32,
    pub slant_l: SlantSide,
    pub slant_r: SlantSide,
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
            cap_w: cfg.cap_w,
            cap_h: cfg.cap_h,
            surface_w: cfg.surface_w,
            slant_l: cfg.slant_l,
            slant_r: cfg.slant_r,
            closing_at: None,
            anim_frame: 0,
            settings,
            theme,
            is_octagon: false,
            should_close: false,
        }
    }

    fn border(&self) -> f32 {
        self.theme.control_border_width
    }

    /// The capsule's own edge runs, so the item's outline uses the same corners
    /// as the bar capsule it belongs to.
    fn runs(&self) -> (f32, f32) {
        let angle = crate::libraries::style::SlantAngle::for_capsules(
            self.theme.slant_width,
            self.settings.bar_height.max(1) as f32,
        );
        let run = angle.run((self.cap_h - self.border()).max(1.0));
        let l = if self.slant_l == SlantSide::Left {
            run
        } else {
            -run
        };
        let r = if self.slant_r == SlantSide::Left {
            run
        } else {
            -run
        };
        (l, r)
    }

    fn origin(&self) -> f32 {
        if self.grow_right {
            0.0
        } else {
            self.surface_w - self.cap_w
        }
    }

    fn item(&self, body_h: f32, ext: f32) -> CapsuleItem {
        let (left_run, right_run) = self.runs();
        CapsuleItem {
            cap_w: self.cap_w,
            cap_h: self.cap_h,
            origin: self.origin(),
            left_run,
            right_run,
            grow_right: self.grow_right,
            ext,
            body_h,
            lean: self.lean(),
            border_width: self.border(),
        }
    }

    /// The bar module's own edge angle, signed toward the screen middle: the
    /// same run per pixel of height the capsule is drawn at, so the body is a
    /// scaled-up copy of the module's parallelogram.
    fn lean(&self) -> f32 {
        let slope = crate::libraries::style::SlantAngle::for_capsules(
            self.theme.slant_width,
            self.settings.bar_height.max(1) as f32,
        )
        .slope();
        if self.grow_right {
            slope
        } else {
            -slope
        }
    }

    /// How much wider than the capsule's bottom edge the body gets: the whole
    /// remaining panel width, so the widest frame is a plain rectangle.
    pub fn ext_end(&self) -> f32 {
        let base = self.item(0.0, 0.0).panel_w();
        (self.w as f32 - base).max(0.0)
    }

    pub fn row_spec(&self, safe: f32) -> crate::overlays::tooltip_common::SlantedRowSpec {
        let item = self.item(self.h as f32, self.ext_end());
        crate::overlays::tooltip_common::SlantedRowSpec {
            total_h: self.h as f32,
            slant_h: (self.lean() * self.h as f32).abs(),
            slant_right: self.grow_right,
            shear: self.lean() * self.h as f32,
            safe,
            w_f: item.panel_w(),
            surface_w: self.surface_w,
            body_left: item.panel_left(),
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

    pub fn dismiss(&mut self) -> bool {
        if self.closing_at.is_none() {
            let cur = self.anim();
            self.closing_at = Some(ClosingState {
                started: std::time::Instant::now(),
                from_body_h: cur.body_h,
                from_ext: cur.ext,
                from_opacity: cur.opacity,
            });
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
        if let Some(t) = &self.closing_at {
            compute_close_from(
                t.started.elapsed().as_millis() as f32,
                t.from_body_h,
                t.from_ext,
                t.from_opacity,
                self.drop_ms,
            )
        } else {
            compute(
                self.opened.elapsed().as_millis() as f32,
                self.h as f32,
                self.ext_end(),
                self.drop_ms,
                self.expand_ms,
            )
        }
    }

    /// Draw the whole item — capsule and body — and place `content` inside the
    /// body. `dismiss` is what a press on the item's capsule part sends, so the
    /// bar capsule stays clickable now that the surface covers it.
    pub fn render_frame<'a, M: 'static + Clone>(
        &self,
        anim: &Anim,
        content: Element<'a, M>,
        dismiss: Option<M>,
    ) -> Element<'a, M> {
        let anim_end_ms = self.drop_ms + self.expand_ms + self.drop_ms * 0.6 + 60.0;
        let frame = if self.closing_at.is_some()
            || (self.opened.elapsed().as_millis() as f32) < anim_end_ms
        {
            self.opened.elapsed().as_millis() as u64
        } else {
            0
        };
        let item = self.item(anim.body_h, anim.ext);
        let surface_h = self.cap_h + self.h as f32;
        let bg_view: Element<'a, M> = ItemBg {
            surface_w: self.surface_w,
            surface_h,
            item,
            background: self.theme.background,
            border_color: self.theme.text,
            border_width: self.border(),
            frame,
        }
        .view();

        let align = if self.grow_right {
            Horizontal::Left
        } else {
            Horizontal::Right
        };
        let clipped = clip_content(content, self.surface_w, anim.body_h.max(1.0), align);
        // Content sits in the body, below the capsule. Rows place themselves
        // across the whole surface, because the body slides toward the middle
        // as it descends.
        let placed: Element<'a, M> = iced::widget::container(clipped)
            .width(Length::Fixed(self.surface_w))
            .height(Length::Fixed(surface_h))
            .padding(Padding {
                top: self.cap_h,
                left: 0.0,
                right: 0.0,
                bottom: 0.0,
            })
            .align_x(align)
            .align_y(iced::alignment::Vertical::Top)
            .clip(true)
            .into();

        let mut stack = iced::widget::Stack::new().push(bg_view).push(placed);
        if let Some(msg) = dismiss {
            let strip: Element<'a, M> = iced::widget::Space::new()
                .width(Length::Fixed(self.surface_w))
                .height(Length::Fixed(self.cap_h))
                .into();
            let strip: Element<'a, M> = iced::widget::container(strip)
                .width(Length::Fixed(self.surface_w))
                .height(Length::Fixed(self.cap_h))
                .into();
            stack = stack.push(iced::widget::MouseArea::new(strip).on_press(msg));
        }

        iced::widget::container(stack)
            .width(Length::Fixed(self.surface_w))
            .height(Length::Fixed(surface_h))
            .clip(true)
            .into()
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
        let mid = compute(90.0, 420.0, 300.0, 180.0, 162.0);
        let closed = compute_close_from(0.0, mid.body_h, mid.ext, mid.opacity, 180.0);
        assert!((closed.body_h - mid.body_h).abs() < 0.01);
        assert!((closed.ext - mid.ext).abs() < 0.01);
        assert!((closed.opacity - mid.opacity).abs() < 0.01);
    }

    #[test]
    fn no_width_extension_until_the_drop_is_finished() {
        // Mid-drop: full 200px of body, still no extension.
        let mid = compute(90.0, 200.0, 400.0, 180.0, 160.0);
        assert!(mid.body_h > 0.0 && mid.body_h < 200.0);
        assert_eq!(mid.ext, 0.0);
        // Just after the drop the extension begins from zero.
        let done = compute(181.0, 200.0, 400.0, 180.0, 160.0);
        assert!((done.body_h - 200.0).abs() < 1.0);
        assert!(done.ext < 1.0);
        // Fully open: both complete.
        let full = compute(400.0, 200.0, 400.0, 180.0, 160.0);
        assert!((full.body_h - 200.0).abs() < 0.01);
        assert!((full.ext - 400.0).abs() < 0.01);
    }
}