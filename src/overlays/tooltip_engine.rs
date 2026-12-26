use iced::widget::canvas::{self, Frame, Geometry};
use iced::{alignment::Horizontal, Color, Element, Length, Padding, Rectangle, Theme};
use std::sync::OnceLock;

use crate::libraries::style::shape_box::{ShapeBox, SlantSide};
use crate::libraries::style::slant::{draw_capsule_item, slant_corners, CapsuleItem};
use crate::overlays::tooltip_common::TooltipShape;

/// Animation state of an open dropdown: how far the body has dropped, how far
/// it has widened toward the screen middle, and how visible it is.
pub struct Anim {
    pub body_h: f32,
    pub ext: f32,
    pub opacity: f32,
}

/// Snapshot of the open timeline at the moment close was triggered.
#[derive(Debug, Clone, Copy)]
pub struct ClosingState {
    pub started: std::time::Instant,
    /// Position on the open timeline (ms) the close rewinds from. Running the
    /// open animation from here downwards *is* the close, so both directions
    /// are the same curve and an interrupted close can resume on the exact
    /// frame that was on screen.
    pub from_ms: f32,
    /// How fast the open timeline is being rewound. 1.0 is frame-for-frame;
    /// a hand-over for the surface speeds it up so the wait is short.
    pub rate: f32,
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How long a hand-over waits for the dropdown on screen to get out of the
/// way before the next one opens.
pub const HANDOVER_CLOSE_MS: f32 = 220.0;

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
    pause_ms: f32,
) -> Anim {
    let pause_ms = pause_ms.max(0.0);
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

/// Length of the open animation: the drop, the pause, the extension, then the
/// content fading in. Closing from fully open rewinds exactly this far.
pub fn open_duration_ms(drop_ms: f32, expand_ms: f32, pause_ms: f32) -> f32 {
    let fade_ms = (drop_ms * 0.6).max(1.0);
    fade_ms + expand_ms.max(1.0) + pause_ms.max(0.0) + drop_ms.max(1.0)
}

/// Where a close should rewind from, given how long the open had been running.
/// Capped at the animation's own length: an item that has been up for a minute
/// still closes in one animation's time, not in that minute.
pub fn close_start_ms(open_ms: f32, drop_ms: f32, expand_ms: f32, pause_ms: f32) -> f32 {
    open_ms.min(open_duration_ms(drop_ms, expand_ms, pause_ms))
}

/// Rewind rate for a close that has `remaining_ms` left of the open timeline
/// still to undo. A hand-over gets the surface within `span_ms`, and a close
/// that was already going to beat that is left alone.
pub fn handover_rate(remaining_ms: f32, span_ms: f32) -> f32 {
    (remaining_ms / span_ms.max(1.0)).max(1.0)
}

/// The open timeline's position after a close that rewound from `from_ms` has
/// been running for `elapsed_ms` — and so also the position an interrupted
/// close hands back to the open animation.
pub fn rewound_ms(from_ms: f32, elapsed_ms: f32) -> f32 {
    (from_ms - elapsed_ms).max(0.0)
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

/// Bounds plus every value the outline is drawn from.
type ItemBgKey = (Rectangle, CapsuleItem, Color, Color, f32);

#[derive(Default)]
pub struct ItemBgState {
    key: std::cell::Cell<Option<ItemBgKey>>,
    cache: canvas::Cache,
}

impl<Message> canvas::Program<Message> for ItemBg {
    type State = ItemBgState;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &iced::Event,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Option<iced::widget::Action<Message>> {
        let key = self.key(bounds);
        if state.key.get() != Some(key) {
            state.key.set(Some(key));
            state.cache.clear();
            return Some(iced::widget::Action::request_redraw());
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _t: &Theme,
        bounds: Rectangle,
        _c: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let key = self.key(bounds);
        if state.key.get() != Some(key) {
            state.key.set(Some(key));
            state.cache.clear();
        }
        // Cache the outline: Iced's damage tracker clips live strokes to the
        // path bounds (not the stroke), which cut the outer half off the
        // body's border. A cached geometry repaints its whole bounds instead.
        let geom = state.cache.draw(renderer, bounds.size(), |frame| {
            draw_capsule_item(
                frame,
                &self.item,
                self.background,
                self.border_color,
                self.border_width,
            );
        });
        vec![geom]
    }
}

impl ItemBg {
    fn key(&self, bounds: Rectangle) -> ItemBgKey {
        (
            bounds,
            self.item,
            self.background,
            self.border_color,
            self.border_width,
        )
    }
}

/// Cuts the dropdown's top strip into press segments: the width and the module
/// under it, or `None` for the dropdown's own capsule and the gaps between
/// modules. The segments together cover the whole strip, so nothing on the bar
/// row is left swallowed by the surface.
pub fn press_segments(
    surface_w: f32,
    hits: &[crate::overlays::tooltip_common::BarHit],
) -> Vec<(f32, Option<&str>)> {
    let mut out = Vec::new();
    let mut x = 0.0_f32;
    for hit in hits {
        let left = hit.left.clamp(0.0, surface_w);
        let right = hit.right.clamp(0.0, surface_w);
        if right <= x {
            continue;
        }
        if left > x {
            out.push((left - x, None));
        }
        out.push((right - left.max(x), Some(hit.id.as_str())));
        x = right;
    }
    if x < surface_w {
        out.push((surface_w - x, None));
    }
    out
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

/// Builds the message a press on the bar row under the surface sends: `None`
/// for the dropdown's own capsule and the gaps, `Some(id)` for another module.
pub type BarPressHandler<'a, M> = Box<dyn Fn(Option<&str>) -> M + 'a>;

/// A bar capsule and the dropdown that hangs from it, rendered as one item.
pub struct TooltipShell {
    pub opened: std::time::Instant,
    pub last_interaction: std::time::Instant,
    /// The spec the dropdown opened with: the capsule's box and edges, the
    /// surface width, the body's outline, the animation timings and the id of
    /// the module it hangs from. The bar measures and the dropdown draws from
    /// this one value, so a new field is added in one place.
    pub geo: crate::overlays::tooltip_common::InBarTooltipConfig,
    /// The body's size: the spec's, raised to the module's minimum.
    pub w: u32,
    pub h: u32,
    pub closing_at: Option<ClosingState>,
    pub anim_frame: u64,
    pub settings: crate::libraries::config::ShellSettings,
    pub theme: crate::libraries::config::ShellTheme,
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
            geo: cfg.clone(),
            w: cfg.w.max(min_w),
            h: cfg.h.max(min_h),
            closing_at: None,
            anim_frame: 0,
            settings,
            theme,
            should_close: false,
        }
    }

    /// Keep an open dropdown pinned to its module after the bar re-lays-out.
    ///
    /// The bar and the dropdown are separate layer surfaces, and the
    /// dropdown's placement is measured once, when it opens. A label that
    /// grows, a neighbour that resizes or the tray opening all move the
    /// module afterwards, so the same spec is re-applied here and the surface
    /// is moved with it. Only the shape the drawing is based on is refreshed:
    /// the body's size (`w`/`h`) stays as it opened.
    pub fn set_geometry(&mut self, cfg: &crate::overlays::tooltip_common::InBarTooltipConfig) {
        self.geo = cfg.clone();
    }

    /// Follow a live size change while Settings previews the box.
    pub fn set_live_size(&mut self, cfg: &crate::overlays::tooltip_common::InBarTooltipConfig) {
        self.geo = cfg.clone();
        self.w = cfg.w;
        self.h = cfg.h;
    }

    fn border(&self) -> f32 {
        self.theme.control_border_width
    }

    /// The bar module's own edge angle: the run per pixel of height the capsule
    /// is drawn at. The body, its rows and its bubbles all read it here, so
    /// none of them can drift from the capsule's angle.
    fn capsule_angle(&self) -> crate::libraries::style::SlantAngle {
        crate::libraries::style::SlantAngle::for_capsules(
            self.theme.slant_width,
            self.settings.bar.bar_height.max(1) as f32,
        )
    }

    /// The capsule's own edge runs, so the item's outline uses the same corners
    /// as the bar capsule it belongs to.
    fn runs(&self) -> (f32, f32) {
        let angle = self.capsule_angle();
        let run = angle.run((self.geo.cap_h - self.border()).max(1.0));
        let l = if self.geo.slant_l == SlantSide::Left {
            run
        } else {
            -run
        };
        let r = if self.geo.slant_r == SlantSide::Left {
            run
        } else {
            -run
        };
        (l, r)
    }

    fn origin(&self) -> f32 {
        if self.geo.shape.centered() {
            // The panel is centred on the capsule, so the capsule is centred
            // in the surface.
            return (self.geo.surface_w - self.geo.cap_w) * 0.5;
        }
        if self.geo.grow_right {
            0.0
        } else {
            self.geo.surface_w - self.geo.cap_w
        }
    }

    fn item(&self, body_h: f32, ext: f32) -> CapsuleItem {
        let (left_run, right_run) = self.runs();
        CapsuleItem {
            cap_w: self.geo.cap_w,
            cap_h: self.geo.cap_h,
            origin: self.origin(),
            left_run,
            right_run,
            grow_right: self.geo.grow_right,
            ext,
            body_h,
            lean: self.lean(),
            border_width: self.border(),
            keystone: matches!(self.geo.shape, TooltipShape::Keystone),
            corner_cut: self.corner_cut(),
        }
    }

    /// The chamfer on a keystone panel's corners: the same cut angle as the
    /// launcher's overlay hexagon (`overlay_angle`), measured from horizontal.
    fn corner_cut(&self) -> (f32, f32) {
        if !matches!(self.geo.shape, TooltipShape::Keystone) {
            return (0.0, 0.0);
        }
        let run = self.runs().0.abs();
        let angle = self.settings.overlay.overlay_angle.clamp(5, 85) as f32;
        let down = (run * angle.to_radians().tan()).clamp(0.0, (self.h as f32 * 0.45).max(1.0));
        (run, down)
    }

    /// The bar module's own edge angle, signed toward the screen middle: the
    /// same run per pixel of height the capsule is drawn at, so the body is a
    /// scaled-up copy of the module's parallelogram.
    fn lean(&self) -> f32 {
        if self.geo.shape.centered() {
            // Upright: the panel hangs squarely under the capsule.
            return 0.0;
        }
        let slope = self.capsule_angle().slope();
        if self.geo.grow_right {
            slope
        } else {
            -slope
        }
    }

    /// How much wider than the capsule's bottom edge the body gets: the whole
    /// remaining panel width, so the widest frame is a plain rectangle. A
    /// centred panel starts at its full width instead of widening.
    pub fn ext_end(&self) -> f32 {
        // A keystone panel hangs centred under the capsule, but it still has
        // to reach the dropdown's full width: it used to stop at the capsule's
        // own edge, which left a tall, narrow body with every row clipped.
        let base = self.item(0.0, 0.0).panel_w();
        (self.w as f32 - base).max(0.0)
    }

    /// How far a row has to pull in at the top and bottom of the body.
    fn body_corner_cut(&self) -> (f32, f32) {
        match self.geo.shape {
            TooltipShape::Keystone => self.corner_cut(),
            TooltipShape::Rounded { radius } => (radius as f32, radius as f32),
            TooltipShape::Hexagon { cut, angle_deg } => {
                let rad = (angle_deg as f32).to_radians();
                let cut_f = cut as f32;
                (
                    cut_f * rad.cos() * std::f32::consts::SQRT_2,
                    cut_f * rad.sin() * std::f32::consts::SQRT_2,
                )
            }
            TooltipShape::Slant | TooltipShape::Flat => (0.0, 0.0),
        }
    }

    /// How the boxes inside this dropdown are drawn: the module's own shape,
    /// so a rounded pill's bubbles are rounded and a slanted module's bubbles
    /// lean at the bar's angle.
    pub fn bubbles(&self) -> crate::overlays::tooltip_common::BubbleStyle {
        crate::overlays::tooltip_common::BubbleStyle::of_module(
            self.geo.shape,
            self.geo.slant_l,
            self.geo.slant_r,
            self.lean(),
            self.settings.bar.control_border_width,
            self.corner_cut().0,
            self.theme.overlay_angle,
        )
    }

    pub fn row_spec(&self, safe: f32) -> crate::overlays::tooltip_common::SlantedRowSpec {
        let body_h = self.h as f32;
        let (w_f, body_left, shear) = if self.geo.shape.is_slant() {
            let item = self.item(body_h, self.ext_end());
            (item.panel_w(), item.panel_left(), self.lean() * body_h)
        } else {
            // A centred panel spans the whole surface, so rows sit at the
            // surface's own insets.
            (self.geo.surface_w, 0.0, 0.0)
        };
        crate::overlays::tooltip_common::SlantedRowSpec {
            total_h: body_h,
            slant_h: shear.abs(),
            slant_right: self.geo.grow_right,
            shear,
            safe,
            w_f,
            surface_w: self.geo.surface_w,
            body_left,
            corner_cut: self.body_corner_cut(),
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

    /// What a dismiss press does: start the close, or pick an item that is
    /// already closing back up from the frame on screen. Returns the frame
    /// ticks that carry the animation, or nothing when it was fully closed.
    pub fn dismiss_or_reopen<M: Send + 'static>(&mut self, tick: M) -> iced::Task<M> {
        if self.dismiss() || self.reopen() {
            Self::sleep_tick(8, tick)
        } else {
            iced::Task::none()
        }
    }

    /// Where the open animation stands, in ms along its timeline. While
    /// closing this counts back down towards zero.
    fn open_ms(&self) -> f32 {
        match &self.closing_at {
            Some(t) => self.rewind_at(t),
            None => self.opened.elapsed().as_millis() as f32,
        }
    }

    /// Where the rewind stands now, honouring the close's rate.
    fn rewind_at(&self, t: &ClosingState) -> f32 {
        rewound_ms(t.from_ms, t.started.elapsed().as_millis() as f32 * t.rate)
    }

    /// Start closing: the open animation rewound from wherever it is now, so an
    /// item closed halfway through opening only has that much left to undo.
    pub fn dismiss(&mut self) -> bool {
        if self.closing_at.is_none() {
            self.closing_at = Some(ClosingState {
                started: std::time::Instant::now(),
                from_ms: close_start_ms(
                    self.open_ms(),
                    self.geo.drop_ms,
                    self.geo.expand_ms,
                    self.geo.pause_ms,
                ),
                rate: 1.0,
            });
            true
        } else {
            false
        }
    }

    /// Pick a closing item back up: the open animation resumes at the frame
    /// that is on screen, so the body rises back out of the retraction instead
    /// of snapping to full size.
    pub fn reopen(&mut self) -> bool {
        let Some(t) = self.closing_at.take() else {
            return false;
        };
        let at = self.rewind_at(&t);
        let now = std::time::Instant::now();
        self.opened = now
            .checked_sub(std::time::Duration::from_millis(at as u64))
            .unwrap_or(now);
        // Reopening counts as use, so the idle timer starts over.
        self.last_interaction = now;
        true
    }

    /// Speed the close up so the rest of the retraction finishes within
    /// `HANDOVER_CLOSE_MS`, re-anchoring the rewind on the frame on screen so
    /// the change of pace cannot make the body jump.
    pub fn hasten_close(&mut self) {
        let Some(t) = self.closing_at.take() else {
            return;
        };
        let at = self.rewind_at(&t);
        if at <= 0.0 {
            self.closing_at = Some(t);
            return;
        }
        self.closing_at = Some(ClosingState {
            started: std::time::Instant::now(),
            from_ms: at,
            rate: handover_rate(at, HANDOVER_CLOSE_MS),
        });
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
            // Close the surface the moment the rewind reaches the capsule: the
            // body is a bare outline by then, and leaving it up any longer
            // showed that outline under the capsule.
            if self.rewind_at(t) <= 0.0 {
                self.should_close = true;
                return None;
            }
        } else if can_auto_close && self.last_interaction.elapsed().as_millis() > auto_ms {
            self.should_close = true;
            return None;
        }

        let anim_end_ms =
            open_duration_ms(self.geo.drop_ms, self.geo.expand_ms, self.geo.pause_ms) as u64 + 60;
        if elapsed_ms < anim_end_ms || self.closing_at.is_some() {
            Some(tick_ms_override().unwrap_or(8))
        } else {
            Some(
                idle_poll_ms.unwrap_or_else(|| (auto_ms as u64).saturating_sub(elapsed_ms).max(50)),
            )
        }
    }

    pub fn anim(&self) -> Anim {
        // Closing is the open animation rewound (see `open_ms`), so there is a
        // single curve: the clock decides the direction, not the code path.
        compute(
            self.open_ms(),
            self.h as f32,
            self.ext_end(),
            self.geo.drop_ms,
            self.geo.expand_ms,
            self.geo.pause_ms,
        )
    }

    /// Draw the whole item — capsule and body — and place `content` inside the
    /// body. `on_bar_press` builds what a press on the bar row under the
    /// surface sends: `None` for the dropdown's own capsule (which dismisses
    /// it) and for the gaps, `Some(id)` for another module, so that module's
    /// dropdown takes over instead of the press being swallowed.
    /// Draw the whole dropdown: the item, the body and `content` inside it.
    ///
    /// Every bar dropdown draws itself this way, so the frame, the animation
    /// and what a press on the bar row under it sends are decided once. A
    /// press on the dropdown's own capsule dismisses it; a press on another
    /// module sends that module's id.
    pub fn draw<'a, M: 'static + Clone>(
        &self,
        content: impl FnOnce(&Anim) -> Element<'a, M>,
        dismiss: M,
        capsule_press: impl Fn(String) -> M + 'a,
    ) -> Element<'a, M> {
        let anim = self.anim();
        let body = content(&anim);
        self.render_frame(
            &anim,
            body,
            Some(Box::new(move |capsule: Option<&str>| match capsule {
                Some(id) => capsule_press(id.to_string()),
                None => dismiss.clone(),
            })),
        )
    }

    pub fn render_frame<'a, M: 'static + Clone>(
        &self,
        anim: &Anim,
        content: Element<'a, M>,
        on_bar_press: Option<BarPressHandler<'a, M>>,
    ) -> Element<'a, M> {
        let anim_end_ms =
            open_duration_ms(self.geo.drop_ms, self.geo.expand_ms, self.geo.pause_ms) + 60.0;
        let frame = if self.closing_at.is_some()
            || (self.opened.elapsed().as_millis() as f32) < anim_end_ms
        {
            self.opened.elapsed().as_millis() as u64
        } else {
            0
        };
        // Whole pixels keep the body's edges on the pixel grid, and sizing the
        // shell to the item means its bounds shrink as the body retracts: Iced
        // then damages the old and new shell rects, which clears the rows the
        // body vacates. A shell fixed at the full surface height left each
        // frame's bottom edge behind as a faint line.
        let body_h = anim.body_h.round();
        let ext = anim.ext.round();
        let item = self.item(body_h, ext);
        let surface_h = self.geo.cap_h + self.h as f32;
        let shell_h = self.geo.cap_h + body_h;
        // The shell fades over the item's last few pixels whichever way it is
        // moving: a retracting body cannot end as a bright one-pixel outline
        // under the capsule, and a click mid-close fades back in from there.
        let fade = (body_h / 16.0).clamp(0.0, 1.0);
        let accent = crate::bar::capsules::lookup_accent(&self.geo.id).unwrap_or(self.theme.text);
        let bg_color = Color {
            a: self.theme.background.a * fade,
            ..self.theme.background
        };
        let border_color = Color {
            a: accent.a * fade,
            ..accent
        };
        // A slanted body is drawn as one item with the capsule, because its
        // own sides are a continuation of the capsule's edges. Every other
        // module shape hangs a centred panel below the capsule instead, drawn
        // with the same shape the bar gives the capsule.
        let bg_view: Element<'a, M> = if self.geo.shape.is_slant() {
            ItemBg {
                surface_w: self.geo.surface_w,
                surface_h: shell_h,
                item,
                background: bg_color,
                border_color,
                border_width: self.border(),
                frame,
            }
            .view()
        } else {
            let panel = ShapeBox::new()
                .shape(
                    self.geo
                        .shape
                        .as_shape_type(self.geo.slant_l, self.geo.slant_r),
                )
                .background(bg_color)
                .border(border_color, self.border())
                .size(Length::Fixed(self.geo.surface_w), Length::Fixed(body_h))
                .view();
            iced::widget::container(panel)
                .width(Length::Fixed(self.geo.surface_w))
                .height(Length::Fixed(shell_h))
                .padding(Padding {
                    top: self.geo.cap_h,
                    left: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                })
                .into()
        };

        let align = if self.geo.shape.centered() {
            Horizontal::Center
        } else if self.geo.grow_right {
            Horizontal::Left
        } else {
            Horizontal::Right
        };
        let clipped = clip_content(content, self.geo.surface_w, body_h.max(1.0), align);
        // Content sits in the body, below the capsule. Rows place themselves
        // across the whole surface, because the body slides toward the middle
        // as it descends.
        let placed: Element<'a, M> = iced::widget::container(clipped)
            .width(Length::Fixed(self.geo.surface_w))
            .height(Length::Fixed(surface_h))
            .padding(Padding {
                top: self.geo.cap_h,
                left: 0.0,
                right: 0.0,
                bottom: 0.0,
            })
            .align_x(align)
            .align_y(iced::alignment::Vertical::Top)
            .clip(true)
            .into();

        let mut stack = iced::widget::Stack::new().push(bg_view).push(placed);
        if let Some(on_press) = on_bar_press {
            let mut strip = iced::widget::Row::new()
                .width(Length::Fixed(self.geo.surface_w))
                .height(Length::Fixed(self.geo.cap_h));
            for (w, capsule) in press_segments(self.geo.surface_w, &self.geo.bar_hits) {
                let seg: Element<'a, M> = iced::widget::Space::new()
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(self.geo.cap_h))
                    .into();
                strip = strip.push(iced::widget::MouseArea::new(seg).on_press(on_press(capsule)));
            }
            stack = stack.push(strip);
        }

        iced::widget::container(stack)
            .width(Length::Fixed(self.geo.surface_w))
            .height(Length::Fixed(surface_h))
            .clip(true)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        close_start_ms, compute, handover_rate, open_duration_ms, press_segments, rewound_ms,
        HANDOVER_CLOSE_MS,
    };
    use crate::overlays::tooltip_common::BarHit;

    const DROP: f32 = 180.0;
    const EXPAND: f32 = 162.0;
    const PAUSE: f32 = 40.0;

    #[test]
    fn a_close_rewinds_the_open_frame_for_frame() {
        let total = open_duration_ms(DROP, EXPAND, PAUSE);
        // Every close frame is an open frame replayed in reverse, so nothing
        // about the item may grow while it shuts.
        let mut prev = (f32::MAX, f32::MAX, f32::MAX);
        let mut elapsed = 0.0;
        while elapsed <= total {
            let a = compute(
                rewound_ms(total, elapsed),
                420.0,
                300.0,
                DROP,
                EXPAND,
                PAUSE,
            );
            assert!(
                a.body_h <= prev.0 + 0.01 && a.ext <= prev.1 + 0.01 && a.opacity <= prev.2 + 0.01,
                "item grew {elapsed}ms into the close"
            );
            prev = (a.body_h, a.ext, a.opacity);
            elapsed += 4.0;
        }
        // The rewind ends exactly at the capsule: nothing left to draw.
        let end = compute(rewound_ms(total, total), 420.0, 300.0, DROP, EXPAND, PAUSE);
        assert!(end.body_h < 0.01 && end.ext < 0.01 && end.opacity < 0.01);
    }

    #[test]
    fn a_close_only_undoes_as_much_as_was_opened() {
        let total = open_duration_ms(DROP, EXPAND, PAUSE);
        // Long open: still one animation's worth of close, not minutes of it.
        assert_eq!(close_start_ms(60_000.0, DROP, EXPAND, PAUSE), total);
        // Dismissed 90ms into the open: only those 90ms have to be undone.
        assert!((close_start_ms(90.0, DROP, EXPAND, PAUSE) - 90.0).abs() < 0.01);
        assert_eq!(rewound_ms(90.0, 90.0), 0.0);
    }

    #[test]
    fn reopening_mid_close_resumes_on_the_frame_on_screen() {
        let total = open_duration_ms(DROP, EXPAND, PAUSE);
        let from = close_start_ms(total, DROP, EXPAND, PAUSE);
        // Picked back up 260ms into the close: the open resumes at the exact
        // position the rewind had reached, so the item does not snap back.
        let at = rewound_ms(from, 260.0);
        let closing = compute(at, 420.0, 300.0, DROP, EXPAND, PAUSE);
        let reopened = compute(rewound_ms(from, 260.0), 420.0, 300.0, DROP, EXPAND, PAUSE);
        assert_eq!(closing.body_h, reopened.body_h);
        assert_eq!(closing.ext, reopened.ext);
        assert_eq!(closing.opacity, reopened.opacity);
        // ...and it runs forward again from there instead of from the start.
        for step in [8.0_f32, 16.0, 32.0] {
            let next = compute(at + step, 420.0, 300.0, DROP, EXPAND, PAUSE);
            assert!(
                next.body_h >= reopened.body_h
                    && next.ext >= reopened.ext
                    && next.opacity >= reopened.opacity,
                "resumed animation went backwards at +{step}ms"
            );
        }
        // Reopened after the rewind had finished: replay from the capsule.
        let restart = compute(
            rewound_ms(from, total + 50.0),
            420.0,
            300.0,
            DROP,
            EXPAND,
            PAUSE,
        );
        assert!(restart.body_h < 0.01 && restart.ext < 0.01);
    }

    #[test]
    fn a_handover_finishes_the_rewind_within_its_span() {
        let total = open_duration_ms(DROP, EXPAND, PAUSE);
        // Fully open: the rewind would take the whole animation, so it is
        // sped up to land inside the hand-over's span.
        let rate = handover_rate(total, HANDOVER_CLOSE_MS);
        assert!(rate > 1.0);
        assert!((total / rate - HANDOVER_CLOSE_MS).abs() < 0.01);
        // A close nearly done is not slowed down for it.
        assert_eq!(handover_rate(50.0, HANDOVER_CLOSE_MS), 1.0);
        // Speeding up is a change of pace, not a jump: the frame the rewind is
        // handed back to is the frame on screen.
        let from = close_start_ms(total, DROP, EXPAND, PAUSE);
        let at = rewound_ms(from, 120.0);
        let before = compute(at, 420.0, 300.0, DROP, EXPAND, PAUSE);
        let after = compute(rewound_ms(at, 0.0), 420.0, 300.0, DROP, EXPAND, PAUSE);
        assert_eq!(before.body_h, after.body_h);
        assert_eq!(before.ext, after.ext);
        // ...and at the faster rate it reaches the capsule sooner.
        let fast = rewound_ms(at, 40.0 * rate);
        assert!(fast < rewound_ms(at, 40.0));
    }

    #[test]
    fn the_bar_row_under_a_dropdown_routes_presses_to_its_modules() {
        let hits = vec![BarHit {
            left: 100.0,
            right: 180.0,
            id: "cpu".into(),
        }];
        let segs = press_segments(300.0, &hits);
        assert_eq!(segs.len(), 3);
        assert!((segs[0].0 - 100.0).abs() < 0.01 && segs[0].1.is_none());
        assert!((segs[1].0 - 80.0).abs() < 0.01 && segs[1].1 == Some("cpu"));
        assert!((segs[2].0 - 120.0).abs() < 0.01 && segs[2].1.is_none());
        // A module hanging off the edge is clipped, and the segments still
        // cover the whole strip: no part of the bar row is left swallowed.
        let edge = vec![BarHit {
            left: 250.0,
            right: 340.0,
            id: "ram".into(),
        }];
        let segs = press_segments(300.0, &edge);
        assert!((segs[0].0 - 250.0).abs() < 0.01);
        assert!((segs[1].0 - 50.0).abs() < 0.01 && segs[1].1 == Some("ram"));
        assert!((segs.iter().map(|s| s.0).sum::<f32>() - 300.0).abs() < 0.01);
    }

    #[test]
    fn the_pause_setting_holds_the_widening_back() {
        // With a pause, the width has not started at the end of the drop...
        let with_pause = compute(DROP + PAUSE * 0.5, 420.0, 300.0, DROP, EXPAND, PAUSE);
        assert_eq!(with_pause.ext, 0.0);
        // ...and without one it is already widening.
        let without = compute(DROP + PAUSE * 0.5, 420.0, 300.0, DROP, EXPAND, 0.0);
        assert!(without.ext > 0.0);
        // The pause is part of the open timeline, so a close undoes it too.
        assert!(
            open_duration_ms(DROP, EXPAND, PAUSE) - open_duration_ms(DROP, EXPAND, 0.0) == PAUSE
        );
    }

    #[test]
    fn no_width_extension_until_the_drop_is_finished() {
        // Mid-drop: full 200px of body, still no extension.
        let mid = compute(90.0, 200.0, 400.0, 180.0, 160.0, 0.0);
        assert!(mid.body_h > 0.0 && mid.body_h < 200.0);
        assert_eq!(mid.ext, 0.0);
        // Just after the drop the extension begins from zero.
        let done = compute(181.0, 200.0, 400.0, 180.0, 160.0, 0.0);
        assert!((done.body_h - 200.0).abs() < 1.0);
        assert!(done.ext < 1.0);
        // Fully open: both complete.
        let full = compute(400.0, 200.0, 400.0, 180.0, 160.0, 0.0);
        assert!((full.body_h - 200.0).abs() < 0.01);
        assert!((full.ext - 400.0).abs() < 0.01);
    }
}
