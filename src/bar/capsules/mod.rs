use iced::widget::{button, container, text, MouseArea, Row, Stack};
use iced::{Alignment, Color, Element, Length};
use std::sync::{Mutex, OnceLock};

use crate::bar::geometry::{capsule_actual_width, capsule_center_x};
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::flat_btn;
use crate::libraries::style::shape_box::{ShapeBox, SlantSide};
use crate::libraries::style::shell_font;
use crate::overlays::tooltip_common::TooltipShape;

mod alarm;
mod audio;
mod battery;
mod calendar;
mod clock;
mod custom;
mod music;
mod net;
mod notify;
pub mod system;
mod tray;
mod unified;
mod weather;

// ══════════════ Shared helpers ══════════════

thread_local! {
    static LABEL_W: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// Factor the bar asked every capsule to shrink by this frame, when its
    /// modules do not fit the output (`geometry::fit_scale`).
    static FIT_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// Tell the capsules how much the bar had to shrink them this frame.
pub fn set_fit_scale(f: f32) {
    FIT_SCALE.with(|c| c.set(f.clamp(0.1, 1.0)));
}

fn bar_fit_scale() -> f32 {
    FIT_SCALE.with(|c| c.get())
}

fn est_text_width(txt: &str, size: u16) -> f32 {
    let em = size as f32;
    // Fira Code is monospaced: every character (including spaces)
    // takes exactly the same width. We use 0.65em to provide a safe margin.
    txt.chars().count() as f32 * (em * 0.65)
}

/// One capsule label, one segment per colour. The segments are taken by value
/// so each string moves into its widget instead of being copied on every view.
fn label<'a, Message: 'a>(segments: Vec<(String, Color)>, size: u16) -> Element<'a, Message> {
    let mut r: Row<'a, Message, iced::Theme, iced::Renderer> = Row::new();
    r = r.spacing(0).align_y(Alignment::Center);
    let mut total_w = 0.0;
    for (txt, col) in segments {
        total_w += est_text_width(&txt, size);
        if txt.is_empty() {
            continue;
        }
        r = r.push(
            text(txt)
                .size(size as f32)
                .wrapping(iced::widget::text::Wrapping::None)
                .font(shell_font(iced::font::Weight::Bold))
                .color(col),
        );
    }
    LABEL_W.with(|w| w.set(total_w));
    r.into()
}

static CAPSULE_WIDTHS: OnceLock<Mutex<std::collections::HashMap<String, f32>>> = OnceLock::new();
/// Width each capsule would take with room to spare, before the bar's fit
/// factor. Kept apart from [`CAPSULE_WIDTHS`] so the shrink factor cannot feed
/// back into itself frame after frame.
static CAPSULE_NATURAL_W: OnceLock<Mutex<std::collections::HashMap<String, f32>>> = OnceLock::new();

fn natural_map() -> &'static Mutex<std::collections::HashMap<String, f32>> {
    CAPSULE_NATURAL_W.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

pub fn record_natural_width(id: &str, w: f32) {
    if let Ok(mut m) = natural_map().lock() {
        if m.get(id).copied() == Some(w) {
            return;
        }
        m.insert(id.to_string(), w);
    }
}

/// Unsqueezed width of a capsule: what it needs for its label. The bar sums
/// these to decide how much it has to shrink, and falls back to the drawn
/// width before the first frame has measured anything.
pub fn natural_width(id: &str) -> f32 {
    natural_map()
        .lock()
        .ok()
        .and_then(|m| m.get(id).copied())
        .unwrap_or_else(|| capsule_actual_width(id))
}

fn widths_map() -> &'static Mutex<std::collections::HashMap<String, f32>> {
    CAPSULE_WIDTHS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

pub fn record_width(id: &str, w: f32) {
    if let Ok(mut m) = widths_map().lock() {
        // Called for every capsule on every view; the width rarely changes, so
        // don't allocate an id String and rewrite the map when it hasn't.
        if m.get(id).copied() == Some(w) {
            return;
        }
        crate::dbg_log!("[capsule-width] {} = {:.1}px", id, w);
        m.insert(id.to_string(), w);
    }
}

static CAPSULE_ACCENTS: OnceLock<Mutex<std::collections::HashMap<String, Color>>> = OnceLock::new();

fn accents_map() -> &'static Mutex<std::collections::HashMap<String, Color>> {
    CAPSULE_ACCENTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// The outline colour the bar last drew a capsule with. The dropdown redraws
/// that capsule's outline while it is open and reads it back here, so the
/// normal/warning/danger accent carries over instead of being guessed.
pub fn record_accent(id: &str, color: Color) {
    if let Ok(mut m) = accents_map().lock() {
        // Same as `record_width`: only rewrite when the colour actually moved.
        if m.get(id).copied() == Some(color) {
            return;
        }
        m.insert(id.to_string(), color);
    }
}

pub fn lookup_accent(id: &str) -> Option<Color> {
    accents_map().lock().ok().and_then(|m| m.get(id).copied())
}

// ══════════════ A capsule and its tooltip ══════════════

/// Which dropdown program renders a capsule's tooltip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooltipProgram {
    Weather,
    Info,
    System,
}

/// Where a capsule's tooltip goes, measured off the same bar geometry the
/// capsule itself is drawn with.
#[derive(Debug, Clone)]
pub struct TooltipSpec {
    pub program: TooltipProgram,
    /// Output the layer is placed on; the geometry below is measured for it.
    pub output: Option<String>,
    pub width: u32,
    pub height: u32,
    /// Capsule centre in bar-local pixels.
    pub cx: i32,
    /// Width the bar laid out for this capsule's tooltip.
    pub sw: u32,
    pub cap_w: f32,
    /// Height of the capsule's box: the dropdown's body starts exactly here.
    pub cap_h: f32,
    /// Layer-surface width that holds the capsule and the widest body.
    pub surface_w: u32,
    pub grow_right: bool,
    pub slant_l: SlantSide,
    pub slant_r: SlantSide,
    /// Outline the dropdown body draws under the capsule: the module shape.
    pub shape: TooltipShape,
}

/// A bar capsule: its id, how it draws in the bar, which tooltip program serves
/// it, and the geometry its tooltip must use. Bar and tooltip both read their
/// numbers from here, so they cannot drift apart.
pub struct Capsule {
    id: String,
}

impl Capsule {
    pub fn of(id: &str) -> Self {
        Self { id: id.to_string() }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// What a press on this capsule does in the bar.
    ///
    /// A dropdown's layer surface sits in front of the bar row, so a press
    /// there cannot reach the bar's own button. It is forwarded as this action
    /// instead, which has to stay the same one the capsule's widget sends
    /// (`notify` toggles DND, `audio`/`mic` mute, `tray` expands).
    pub fn press_action(id: &str) -> CapsuleAction {
        match id {
            "notify" | "notifications" => CapsuleAction::ToggleNotificationDnd,
            "audio" => CapsuleAction::ToggleSinkMute,
            "mic" => CapsuleAction::ToggleSourceMute,
            "tray" => CapsuleAction::ToggleTrayExpanded,
            "battery" => CapsuleAction::OpenOverlay("power".into()),
            _ => CapsuleAction::OpenOverlay(id.to_string()),
        }
    }

    /// Program that renders this capsule's dropdown.
    pub fn tooltip_program(&self) -> TooltipProgram {
        if self.id == "weather" {
            return TooltipProgram::Weather;
        }
        if self.id.starts_with("custom:")
            || matches!(
                self.id.as_str(),
                "calendar" | "music" | "unified" | "net" | "custom" | "clock"
            )
        {
            return TooltipProgram::Info;
        }
        TooltipProgram::System
    }

    /// Floor on the tooltip's size that this capsule needs regardless of the
    /// configured width (e.g. the RAM panel's process table).
    fn tooltip_floor(&self) -> (u32, u32) {
        if let Some(kind) = system::Kind::of(&self.id) {
            return (kind.tooltip_min_width(), kind.tooltip_min_height());
        }
        (0, 0)
    }

    /// Everything the tooltip layer needs: size, anchor inputs and program.
    pub fn tooltip(
        &self,
        settings: &ShellSettings,
        theme: &ShellTheme,
        telemetry: &UnifiedTelemetry,
    ) -> TooltipSpec {
        let output = crate::bar::tooltip_spawn::bar_output(settings);
        let sw = crate::bar::tooltip_spawn::get_screen_width_for(output.as_deref());
        let in_left = settings.modules.bar_left.contains(&self.id);
        let in_right = settings.modules.bar_right.contains(&self.id);
        let cx = capsule_center_x(settings, sw, &self.id);
        let cap_w = capsule_actual_width(&self.id);
        let grow_right = if in_left {
            true
        } else if in_right {
            false
        } else {
            cx < (sw as i32) / 2
        };
        // The calendar sizes itself to the month it shows: seven day columns,
        // the rows that month needs and its upcoming list. A configured box
        // wastes part of the panel when the month is short and clips a week
        // out of it when the month is long.
        let calendar = (self.id == "calendar").then(|| {
            crate::overlays::info_tooltip::calendar::body_size(
                settings,
                &crate::libraries::backend::ClockBackend::compute_calendar(0, 0),
            )
        });
        let (configured_w, _) = settings.tooltip_size(&self.id);
        // A box the user dragged to a size is that size: the boost exists so
        // the default width holds the content, and adding it on top of a
        // dragged width drew the panel wider than the box the user set.
        let user_sized = settings.tooltip.tooltip_sizes.contains_key(&self.id);
        let boosted = if user_sized {
            configured_w
        } else {
            ((configured_w as f32) * TOOLTIP_WIDTH_BOOST) as u32
        };
        // Every other info dropdown measures its own rows the same way.
        // `boosted` is only used by the System and weather dropdowns below.
        let info = (self.tooltip_program() == TooltipProgram::Info && calendar.is_none())
            .then(|| crate::overlays::info_tooltip::size::tip_size(&self.id, settings, telemetry))
            .flatten();
        if let Some(i) = &info {
            crate::dbg_log!("[tip-size] id={} content={}x{}", self.id, i.w, i.h);
        }
        let (min_w, min_h) = self.tooltip_floor();
        let max_w = sw.saturating_sub(2 * settings.effective_tooltip_offset_right() as u32);
        let width = match (&calendar, &info) {
            (Some(c), _) => c.w.max(cap_w as u32),
            (None, Some(i)) => i.w.max(cap_w as u32).min(max_w),
            _ => boosted.max(cap_w as u32).max(min_w).min(max_w),
        };
        let height = match (&calendar, &info) {
            (Some(c), _) => c.h,
            (None, Some(i)) => i.h,
            _ => {
                crate::bar::tooltip_spawn::compute_height(&self.id, settings, telemetry).max(min_h)
            }
        };
        let (slant_l, slant_r, keystone_slot) =
            crate::bar::geometry::capsule_slants_for(settings, &self.id);
        let bar_h = settings.bar.bar_height.max(1) as f32;
        // The dropdown is drawn as the capsule's box plus a body under it, so
        // it needs the capsule's real box height and its own edge runs.
        let cap_h = crate::bar::geometry::capsule_box_height(bar_h);
        // Only the slant module shape draws a keystone (the trapezoid angled on
        // both edges); under any other shape the module is not one.
        let is_keystone = keystone_slot && settings.bar.module_shape == "slant";
        // The body follows the shape the bar draws this capsule with. A rounded
        // pill gets a rounded bubble, a hexagon its chamfered panel, and a flat
        // module a plain box, instead of every one of them hanging a slanted
        // parallelogram under itself.
        let shape = TooltipShape::of_capsule(
            &settings.bar.module_shape,
            theme.slant_width,
            cap_h,
            is_keystone,
        );
        let angle = crate::libraries::style::SlantAngle::for_capsules(theme.slant_width, bar_h);
        let run = angle.run((cap_h - theme.control_border_width).max(1.0));
        let run_of = |side: crate::libraries::style::shape_box::SlantSide| {
            if side == crate::libraries::style::shape_box::SlantSide::Left {
                run
            } else {
                -run
            }
        };
        // The body leans at the bar module's own angle, toward the screen
        // middle: the same run per pixel of height the capsule is drawn with.
        let lean = angle.slope() * if grow_right { 1.0 } else { -1.0 };
        let surface_w = if shape.centered() {
            // A centred panel hangs squarely under the module and never leans,
            // so the surface is exactly the panel's width.
            width.max(cap_w as u32) as f32
        } else {
            crate::overlays::tooltip_engine::capsule_item_surface_w(
                cap_w,
                cap_h,
                run_of(slant_l),
                run_of(slant_r),
                theme.control_border_width,
                grow_right,
                width as f32,
                lean,
                height as f32,
            )
        }
        .min(sw as f32);
        TooltipSpec {
            program: self.tooltip_program(),
            output,
            width,
            height,
            cx,
            sw,
            cap_w,
            cap_h,
            surface_w: surface_w.ceil() as u32,
            grow_right,
            slant_l,
            slant_r,
            shape,
        }
    }
}

/// How much wider than the configured size a tooltip is drawn.
const TOOLTIP_WIDTH_BOOST: f32 = 1.2;
pub fn lookup_width(id: &str) -> Option<f32> {
    widths_map().lock().ok().and_then(|m| m.get(id).copied())
}

pub fn compute_expanded_visible_width(settings: &ShellSettings, item_count: usize) -> f32 {
    let shown = item_count.min(8);
    let icon_size = settings.bar.tray_icon_size as f32;
    let icon_slot = icon_size + 8.0;
    let close_slot = 24.0;
    let spacing = 4.0;
    let empty_w = if item_count == 0 { 150.0 } else { 0.0 };
    let content_w = close_slot
        + if shown > 0 { spacing } else { 0.0 }
        + (icon_slot + spacing) * shown as f32
        + empty_w;
    // Added a 40px buffer so the last item doesn't get clipped
    content_w + 40.0 + 24.0
}

// ══════════════ Public API ══════════════

#[derive(Debug, Clone)]
pub enum CapsuleAction {
    OpenOverlay(String),
    ToggleSinkMute,
    ToggleSourceMute,
    CycleGpuTarget,
    ToggleNotificationDnd,
    ToggleTrayExpanded,
    TrayActivate(crate::bar::tray::TrayItem),
    TrayContextMenu(crate::bar::tray::TrayItem),
    CancelTooltip(String),
    CustomRightClick(String),
}

pub struct CapsuleRenderer;

impl CapsuleRenderer {
    pub fn render<'a, Message: 'static + Clone>(
        id: &str,
        telemetry: &'a UnifiedTelemetry,
        theme: &ShellTheme,
        settings: &ShellSettings,
        slant_left: SlantSide,
        slant_right: SlantSide,
        module_shape: &str,
        region: &str,
        on_action: impl Fn(CapsuleAction) -> Message + 'static + Copy,
    ) -> Element<'a, Message> {
        LABEL_W.with(|w| w.set(0.0));
        let (content, action, border_color): (Element<'a, Message>, CapsuleAction, Color) =
            match id {
                "calendar" => calendar::render::<Message>(theme),
                "music" => music::render::<Message>(telemetry, theme),
                "alarm" => alarm::render::<Message>(telemetry, theme),
                "weather" => weather::render::<Message>(telemetry, theme),
                "unified" => unified::render::<Message>(telemetry, theme),
                "notify" | "notifications" => notify::render::<Message>(telemetry, theme),
                "clock" => clock::render::<Message>(telemetry, theme),
                "audio" => audio::render::<Message>(telemetry, theme),
                "mic" => audio::render_mic::<Message>(telemetry, theme),
                "net" => net::render::<Message>(telemetry, theme),
                "cpu" | "gpu" | "ram" => system::render::<Message>(id, telemetry, theme, settings)
                    .expect("system capsule"),
                "battery" => battery::render::<Message>(telemetry, theme),
                "custom" => custom::render::<Message>(theme),
                "tray" => tray::render::<Message>(theme, region),
                _ => {
                    if let Some(def) = settings.custom_module(id) {
                        custom::render_user::<Message>(def, telemetry, theme)
                    } else {
                        custom::fallback::<Message>(id, theme)
                    }
                }
            };

        let text_w = LABEL_W.with(|w| w.get());
        // One lookup for the whole capsule: the id cannot change mid-render.
        let user_module = settings.custom_module(id);

        // Let all capsules dynamically size to their text content.
        // Fira Code (monospace) ensures numbers don't cause jitter.
        let natural_w = if id == "tray" {
            // The pill is drawn at the width the bar lays out for it:
            // `tray_width`, scaled with every other capsule when the row has
            // to be shrunk to fit the output.
            settings.bar.tray_width as f32
        } else if let Some(fw) = user_module.and_then(|m| m.fixed_width_px) {
            fw as f32 + theme.slant_width * 2.0
        } else {
            // Add a 16px buffer so the text never touches the slanted edges
            text_w + theme.slant_width * 2.0 + settings.bar.capsule_internal_padding as f32 + 16.0
        };
        // A bar whose modules do not fit its output shrinks every capsule by
        // one factor. The width drawn is what the dropdown geometry and the
        // press hit boxes measure against, so that one is recorded.
        record_natural_width(id, natural_w);
        let bounding_w = (natural_w * bar_fit_scale()).clamp(
            natural_w.min(crate::bar::geometry::FIT_MIN_CAPSULE_W),
            natural_w,
        );
        // The pill and its slot are the same width, so this is also the width
        // the tooltip geometry has to measure against.
        record_width(id, bounding_w);

        let border_color = if border_color == theme.border {
            theme.text
        } else {
            border_color
        };
        // The open dropdown redraws this capsule's outline; record the accent
        // so the two halves of the item never disagree on colour.
        record_accent(id, border_color);

        let shape_type = TooltipShape::of_capsule(
            module_shape,
            theme.slant_width,
            crate::bar::geometry::capsule_box_height(settings.bar.bar_height.max(1) as f32),
            false,
        )
        .as_shape_type(slant_left, slant_right);

        let background_shape = ShapeBox::new()
            .shape(shape_type)
            .background(theme.background)
            // Always drawn, even while the dropdown is open: the dropdown
            // strokes the same outline over it, and hiding it here shifted the
            // capsule's fill outward by the border width on every click.
            .border(border_color, theme.control_border_width)
            // The same angle the dropdown under this capsule draws itself at.
            .slant_angle(crate::libraries::style::SlantAngle::for_capsules(
                theme.slant_width,
                settings.bar.bar_height.max(1) as f32,
            ))
            .size(Length::Fixed(bounding_w), Length::Fill);

        // Clipped: a squeezed capsule is narrower than its label, and the text
        // must stay inside its box rather than run over its neighbours.
        let button_content = container(content)
            .width(Length::Fixed(bounding_w))
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .clip(true);

        let action_btn = button(
            Stack::new()
                .push(background_shape.view())
                .push(button_content),
        )
        .on_press(on_action(action))
        .padding(0)
        .width(Length::Fixed(bounding_w))
        .style(flat_btn);

        if id == "alarm" {
            let id_str = id.to_string();
            MouseArea::new(action_btn)
                .on_right_press(on_action(CapsuleAction::CancelTooltip(id_str)))
                .into()
        } else if id == "gpu" {
            MouseArea::new(action_btn)
                .on_right_press(on_action(CapsuleAction::CycleGpuTarget))
                .into()
        } else if user_module.is_some() {
            let id_str = id.to_string();
            MouseArea::new(action_btn)
                .on_right_press(on_action(CapsuleAction::CustomRightClick(id_str)))
                .into()
        } else {
            action_btn.into()
        }
    }

    pub fn render_tray_expanded<'a, Message: 'static + Clone>(
        items: &[crate::bar::tray::TrayItem],
        theme: &ShellTheme,
        settings: &ShellSettings,
        slant_left: SlantSide,
        slant_right: SlantSide,
        region: &str,
        display_width: f32,
        on_action: impl Fn(CapsuleAction) -> Message + 'static + Copy,
    ) -> Element<'a, Message> {
        tray::render_expanded(
            items,
            theme,
            settings,
            slant_left,
            slant_right,
            region,
            display_width,
            on_action,
        )
    }
}
