//! Bar layout geometry — capsule positions and widths.
//!
//! These functions translate `ShellSettings` into pixel coordinates for
//! capsule centers. They're used by the `Message::TopBar` handler to
//! anchor tooltips under the correct capsule.

use crate::libraries::config::{ShellSettings, ShellTheme};
use crate::libraries::style::shape_box::SlantSide;

/// Horizontal padding the bar's content row takes on each side. Capsule x
/// positions must include it or every dropdown lands left of its capsule.
pub const BAR_PADDING_X: f32 = 24.0;
/// Vertical padding of the bar's content row.
pub const BAR_PADDING_Y: f32 = 4.0;

/// Pixel shift of the anti-burn-in feature: (sideways, down). The bar moves
/// its content sideways inside its window, and moves the window itself down
/// with its layer margin. Tooltip placement reads this shift so a dropdown
/// stays under its capsule.
static BURN_IN_SHIFT: [std::sync::atomic::AtomicI32; 2] = [
    std::sync::atomic::AtomicI32::new(0),
    std::sync::atomic::AtomicI32::new(0),
];

pub fn set_burn_in_shift(dx: i32, dy: i32) {
    use std::sync::atomic::Ordering;
    BURN_IN_SHIFT[0].store(dx, Ordering::Relaxed);
    BURN_IN_SHIFT[1].store(dy, Ordering::Relaxed);
}

pub fn burn_in_shift() -> (i32, i32) {
    use std::sync::atomic::Ordering;
    (
        BURN_IN_SHIFT[0].load(Ordering::Relaxed),
        BURN_IN_SHIFT[1].load(Ordering::Relaxed),
    )
}

/// How far the bar squeezes its capsules before it lets them clip. A bar whose
/// modules add up to more than its output shrinks all of them by one factor
/// instead of drawing the last ones past the screen edge, where they cannot be
/// seen or clicked.
pub const MIN_FIT_SCALE: f32 = 0.55;
/// Floor on a squeezed capsule's width, so it stays a clickable box.
pub const FIT_MIN_CAPSULE_W: f32 = 48.0;

/// Width scale the bar has to draw its capsules at to fit `natural` pixels of
/// modules into `avail` pixels of bar. 1.0 when they already fit.
pub fn fit_scale(natural: f32, avail: f32) -> f32 {
    if natural <= avail || natural <= 0.0 {
        return 1.0;
    }
    (avail / natural).clamp(MIN_FIT_SCALE, 1.0)
}

/// Vertical space a capsule gives up to the bar's row padding and its own slot
/// inset. A capsule box is therefore `bar_height - CAPSULE_VERTICAL_INSET`
/// tall, and its slanted edge cuts `slant_width` over that height — not over
/// the bar's full height.
pub const CAPSULE_VERTICAL_INSET: f32 = 12.0;

/// Height of a capsule box inside the bar row, which sets the capsule's slant
/// angle. A tooltip that continues that edge must use the same height.
///
/// This is the *path* height: the box minus the border, which is the distance
/// the slant run is measured over.
pub fn capsule_height(bar_height: f32) -> f32 {
    (bar_height - CAPSULE_VERTICAL_INSET).max(1.0)
}

/// The capsule's actual box: the bar row is `bar_height` tall with
/// `BAR_PADDING_Y` of padding at the top and bottom, and the capsule fills what
/// is left. Anything that has to sit flush against the capsule (its dropdown)
/// must start at [`capsule_box_top`] and use this height.
pub fn capsule_box_height(bar_height: f32) -> f32 {
    (bar_height - 2.0 * BAR_PADDING_Y).max(1.0)
}

pub fn capsule_box_top() -> f32 {
    BAR_PADDING_Y
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarRegion {
    Left,
    Center,
    Right,
}

/// Resolve `(slant_left, slant_right, is_keystone)` for a capsule at `center_idx`
/// (among `visible_center_len` visible center capsules) in `region`.
pub fn region_capsule_slants(
    slant_mode: &str,
    region: BarRegion,
    center_idx: usize,
    visible_center_len: usize,
) -> (SlantSide, SlantSide, bool) {
    match slant_mode {
        "left" => (SlantSide::Left, SlantSide::Left, false),
        "right" => (SlantSide::Right, SlantSide::Right, false),
        _ => match region {
            BarRegion::Left => (SlantSide::Left, SlantSide::Left, false),
            BarRegion::Right => (SlantSide::Right, SlantSide::Right, false),
            BarRegion::Center => {
                let keystone_idx = visible_center_len / 2;
                if center_idx == keystone_idx {
                    (SlantSide::Left, SlantSide::Right, true)
                } else if center_idx < keystone_idx {
                    (SlantSide::Left, SlantSide::Left, false)
                } else {
                    (SlantSide::Right, SlantSide::Right, false)
                }
            }
        },
    }
}

/// Resolve `(slant_left, slant_right, is_keystone)` for capsule `id` given `settings`.
pub fn capsule_slants_for(settings: &ShellSettings, id: &str) -> (SlantSide, SlantSide, bool) {
    let visible = |x: &String| settings.capsule_enabled(x);
    let bottom_align = settings.bottom_align(id);
    let visible_bottom: Vec<&String> = settings
        .modules
        .bar_bottom
        .iter()
        .filter(|x| visible(x) && settings.bottom_align(x) == bottom_align)
        .collect();
    if let Some(i) = visible_bottom.iter().position(|x| x.as_str() == id) {
        let region = match bottom_align {
            "left" => BarRegion::Left,
            "right" => BarRegion::Right,
            _ => BarRegion::Center,
        };
        return region_capsule_slants(&settings.bar.slant_mode, region, i, visible_bottom.len());
    }
    let visible_center: Vec<&String> = settings
        .modules
        .bar_center
        .iter()
        .filter(|x| visible(x))
        .collect();
    if let Some(i) = visible_center.iter().position(|x| x.as_str() == id) {
        return region_capsule_slants(
            &settings.bar.slant_mode,
            BarRegion::Center,
            i,
            visible_center.len(),
        );
    }
    if settings.modules.bar_right.iter().any(|x| x == id) {
        return region_capsule_slants(&settings.bar.slant_mode, BarRegion::Right, 0, 0);
    }
    region_capsule_slants(&settings.bar.slant_mode, BarRegion::Left, 0, 0)
}

/// Side padding the second row needs. When the bar is one tall slanted box,
/// its outline leans inward over the second row. The row's left and right
/// groups move in with it, so their capsules stay inside the border.
pub fn bottom_row_padding_x(s: &ShellSettings, theme: &ShellTheme) -> f32 {
    let pad = BAR_PADDING_X;
    if !s.has_second_bar_row() || s.bar.bar_shape != "slant" {
        return pad;
    }
    let bar_h = s.bar.bar_height.max(1) as f32;
    let total_h = s.bar_total_height() as f32;
    // Horizontal run of the tall background's slanted edge.
    let run = theme.slant_width * 1.5 * (total_h / bar_h);
    let border = theme.border_width.max(0.0);
    let half = border / 2.0;
    let span = (total_h - border).max(1.0);
    // Inner edge of the tall outline's border at height y.
    let inner_x = |y: f32| border + run * ((y - half) / span).clamp(0.0, 1.0);
    let cap_top = bar_h + BAR_PADDING_Y;
    let cap_bottom = total_h - BAR_PADDING_Y;
    let cap_run = if s.bar.module_shape == "slant" {
        let cap_h = capsule_box_height(bar_h);
        theme.slant_width * ((cap_h - theme.control_border_width).max(0.0) / capsule_height(bar_h))
    } else {
        0.0
    };
    let visible = |id: &String| s.capsule_enabled(id);
    let group = |align: &str| -> Vec<&String> {
        s.modules
            .bar_bottom
            .iter()
            .filter(|id| visible(id) && s.bottom_align(id) == align)
            .collect()
    };
    let mut needed = pad;
    if let Some(first) = group("left").first() {
        let (sl, _, _) = capsule_slants_for(s, first.as_str());
        let r = if sl == SlantSide::Left {
            cap_run
        } else {
            -cap_run
        };
        let (top_off, bot_off) = if r >= 0.0 { (0.0, r) } else { (-r, 0.0) };
        needed = needed
            .max(inner_x(cap_top) - top_off)
            .max(inner_x(cap_bottom) - bot_off);
    }
    if let Some(last) = group("right").last() {
        let (_, sr, _) = capsule_slants_for(s, last.as_str());
        let r = if sr == SlantSide::Right {
            -cap_run
        } else {
            cap_run
        };
        let (rt, rb) = if r >= 0.0 { (r, 0.0) } else { (0.0, -r) };
        needed = needed
            .max(inner_x(cap_top) - rt)
            .max(inner_x(cap_bottom) - rb);
    }
    // Leave a small gap between the capsules and the blue border. The
    // outline's bottom corner is wider than its edge alone, so this is a bit
    // more than the visible gap at the side.
    const EDGE_GAP: f32 = 10.0;
    (needed + EDGE_GAP).ceil().max(pad)
}

pub fn capsule_min_width(id: &str) -> f32 {
    match id {
        "calendar" => 110.0,
        "music" => 140.0,
        "alarm" => 90.0,
        "weather" => 95.0,
        "unified" => 80.0,
        "notify" => 120.0,
        "clock" => 85.0,
        "audio" => 95.0,
        "mic" => 80.0,
        "net" => 145.0,
        "cpu" => 115.0,
        "gpu" => 150.0,
        "ram" => 105.0,
        "battery" => 85.0,
        _ => 80.0,
    }
}

/// Width the bar laid this capsule out with. The tray's recorded width is
/// its animated width, so expanding it moves every dropdown that is measured
/// after it — exactly as the bar itself moved.
pub fn capsule_actual_width(id: &str) -> f32 {
    crate::bar::capsules::lookup_width(id).unwrap_or_else(|| capsule_min_width(id))
}

/// How far the middle capsule of an odd-sized group sits right of the group's
/// center. Use it to shift the group so its middle capsule lands on the screen
/// center. Small or even groups have no single middle capsule: shift 0.
pub fn group_center_shift(items: &[&String], sp: f32) -> f32 {
    group_center_shift_with(items, sp, &capsule_actual_width)
}

fn group_center_shift_with(
    items: &[&String],
    sp: f32,
    w_of: &dyn Fn(&str) -> f32,
) -> f32 {
    let n = items.len();
    if n < 3 || n.is_multiple_of(2) {
        return 0.0;
    }
    let mid = n / 2;
    let mut total = 0.0_f32;
    for (i, id) in items.iter().enumerate() {
        total += w_of(id.as_str());
        if i + 1 < n {
            total += sp;
        }
    }
    let mut before = 0.0_f32;
    for id in items.iter().take(mid) {
        before += w_of(id.as_str()) + sp;
    }
    let mid_w = w_of(items[mid].as_str());
    (before + mid_w / 2.0) - total / 2.0
}

/// Horizontal gap the bar draws between capsules. Spacing scales with the
/// capsules when the bar is squeezed, overlap included.
pub fn capsule_spacing(s: &ShellSettings) -> f32 {
    let raw = s.bar.safe_capsule_spacing() as f32;
    raw * crate::bar::capsules::current_fit_scale()
}

/// Side where a tall module is drawn when `span_rows` is set. It only spans
/// both rows when the bar has a second row and the module is on the left or
/// right side. Center modules stay on one row.
pub fn tall_module_side(s: &ShellSettings, id: &str) -> Option<BarRegion> {
    if !s.has_second_bar_row() || !s.module_spans_rows(id) {
        return None;
    }
    if s.modules.bar_left.iter().any(|x| x == id) {
        return Some(BarRegion::Left);
    }
    if s.modules.bar_right.iter().any(|x| x == id) {
        return Some(BarRegion::Right);
    }
    if s.modules.bar_bottom.iter().any(|x| x == id) {
        return match s.bottom_align(id) {
            "left" => Some(BarRegion::Left),
            "right" => Some(BarRegion::Right),
            _ => None,
        };
    }
    None
}

/// True when the bar draws this module across both rows.
pub fn is_tall_module(s: &ShellSettings, id: &str) -> bool {
    tall_module_side(s, id).is_some()
}

/// Top edge of a capsule inside the bar surface: 0 for the main row,
/// `bar_height` for the second row. A tall module starts at the top row.
pub fn capsule_row_top(s: &ShellSettings, id: &str) -> f32 {
    let top = if is_tall_module(s, id) {
        0.0
    } else if s.modules.bar_bottom.iter().any(|x| x == id) && s.capsule_enabled(id) {
        s.bar.bar_height as f32
    } else {
        0.0
    };
    top + burn_in_shift().1 as f32
}

/// Top edge of a capsule's box in bar-surface pixels, including the row's
/// vertical padding and the burn-in shift.
pub fn capsule_box_top_for(s: &ShellSettings, id: &str) -> f32 {
    capsule_row_top(s, id) + BAR_PADDING_Y
}

/// Height of a capsule's box: one row, or both rows for a tall module.
pub fn capsule_box_height_for(s: &ShellSettings, id: &str) -> f32 {
    let bar_h = if is_tall_module(s, id) {
        s.bar_total_height() as f32
    } else {
        s.bar.bar_height.max(1) as f32
    };
    capsule_box_height(bar_h)
}

pub(crate) fn side_entries<'s>(
    settings: &'s ShellSettings,
    ids: &'s [String],
    side: BarRegion,
    align: Option<&str>,
) -> Vec<(&'s String, bool)> {
    ids.iter()
        .filter(|id| {
            settings.capsule_enabled(id) && align.is_none_or(|a| settings.bottom_align(id) == a)
        })
        .filter_map(|id| match tall_module_side(settings, id) {
            Some(tall_side) => (tall_side == side).then_some((id, true)),
            None => Some((id, false)),
        })
        .collect()
}

pub(crate) fn left_tall_positions<'s>(
    entries: &[(&'s String, bool)],
    group_pad: f32,
    spacing: f32,
    width: &dyn Fn(&String) -> f32,
) -> Vec<(&'s String, f32, f32)> {
    let mut x = group_pad;
    let mut out = Vec::new();
    for (id, tall) in entries {
        let w = width(id);
        if *tall {
            out.push((*id, x, w));
        }
        x += w + spacing;
    }
    out
}

pub(crate) fn right_tall_positions<'s>(
    entries: &[(&'s String, bool)],
    group_pad: f32,
    screen_w: f32,
    spacing: f32,
    total_w: f32,
    width: &dyn Fn(&String) -> f32,
) -> Vec<(&'s String, f32, f32)> {
    let mut x = screen_w - group_pad - total_w;
    let mut out = Vec::new();
    for (id, tall) in entries {
        let w = width(id);
        if *tall {
            out.push((*id, x, w));
        }
        x += w + spacing;
    }
    out
}

pub(crate) enum SideSlot<'s> {
    Capsule(&'s String),
    Spacer(f32),
}

/// Lay out the items of a left side group in order. When the other row has a
/// tall module, items that would hit it jump to after its right edge, so the
/// group wraps around the tall slot instead of shifting the whole group.
pub(crate) fn left_children<'s>(
    own: &[(&'s String, bool)],
    obstacles: &[(&'s String, f32, f32)],
    row_pad: f32,
    spacing: f32,
    width: &dyn Fn(&String) -> f32,
) -> Vec<SideSlot<'s>> {
    if obstacles.is_empty() || own.iter().any(|(_, tall)| *tall) {
        return own
            .iter()
            .map(|(id, tall)| {
                if *tall {
                    SideSlot::Spacer(width(id))
                } else {
                    SideSlot::Capsule(id)
                }
            })
            .collect();
    }
    let obs: Vec<(f32, f32)> = obstacles
        .iter()
        .map(|(_, x, w)| (*x, *x + *w))
        .collect();
    let mut out = Vec::new();
    let mut next_pos = 0.0_f32;
    for (id, _) in own {
        let w = width(id);
        let mut rel = next_pos;
        loop {
            let global_x = row_pad + rel;
            let hit = obs
                .iter()
                .find(|(left, right)| global_x < *right && global_x + w > *left);
            let Some((_, right)) = hit else {
                break;
            };
            let target = right + spacing - row_pad;
            rel = target.max(rel + 0.5);
        }
        if rel > next_pos + 0.5 {
            out.push(SideSlot::Spacer((rel - next_pos - spacing).max(0.0)));
        }
        out.push(SideSlot::Capsule(id));
        next_pos = rel + w + spacing;
    }
    out
}

pub(crate) fn right_children<'s>(
    entries: &[(&'s String, bool)],
    clear: f32,
    width: &dyn Fn(&String) -> f32,
) -> Vec<SideSlot<'s>> {
    let mut slots: Vec<SideSlot<'s>> = entries
        .iter()
        .map(|(id, tall)| {
            if *tall {
                SideSlot::Spacer(width(id))
            } else {
                SideSlot::Capsule(id)
            }
        })
        .collect();
    if clear > 0.5 {
        slots.push(SideSlot::Spacer(clear));
    }
    slots
}

pub(crate) fn slots_width<'s>(
    slots: &[SideSlot<'s>],
    spacing: f32,
    width: &dyn Fn(&String) -> f32,
) -> f32 {
    if slots.is_empty() {
        return 0.0;
    }
    let sum: f32 = slots
        .iter()
        .map(|slot| match slot {
            SideSlot::Capsule(id) => width(id),
            SideSlot::Spacer(w) => *w,
        })
        .sum();
    sum + spacing * (slots.len() - 1) as f32
}

fn center_x_with(
    s: &ShellSettings,
    sw: u32,
    target: &str,
    sp: f32,
    w_of: &dyn Fn(&str) -> f32,
) -> i32 {
    let dx = burn_in_shift().0;
    let sw_f = sw as f32;
    let pad = BAR_PADDING_X;
    let visible = |id: &String| s.capsule_enabled(id);
    let has_bottom = s.has_second_bar_row();
    let bottom_pad = if has_bottom {
        bottom_row_padding_x(s, &ShellTheme::from_settings(s))
    } else {
        pad
    };

    // Same entries and slot rules the bar uses in `TopBar::view`.
    let r1_left = side_entries(s, &s.modules.bar_left, BarRegion::Left, None);
    let r1_right = side_entries(s, &s.modules.bar_right, BarRegion::Right, None);
    let r2_left = if has_bottom {
        side_entries(s, &s.modules.bar_bottom, BarRegion::Left, Some("left"))
    } else {
        Vec::new()
    };
    let r2_right = if has_bottom {
        side_entries(s, &s.modules.bar_bottom, BarRegion::Right, Some("right"))
    } else {
        Vec::new()
    };
    let width_of = |id: &String| w_of(id.as_str());
    let entries_w = |entries: &[(&String, bool)]| -> f32 {
        if entries.is_empty() {
            return 0.0;
        }
        let sum: f32 = entries.iter().map(|(id, _)| w_of(id.as_str())).sum();
        sum + sp * (entries.len() - 1) as f32
    };
    let r1_left_tall = left_tall_positions(&r1_left, pad, sp, &width_of);
    let r2_left_tall = left_tall_positions(&r2_left, bottom_pad, sp, &width_of);
    let r1_right_tall = right_tall_positions(
        &r1_right,
        pad,
        sw_f,
        sp,
        entries_w(&r1_right),
        &width_of,
    );
    let r2_right_tall = right_tall_positions(
        &r2_right,
        bottom_pad,
        sw_f,
        sp,
        entries_w(&r2_right),
        &width_of,
    );
    let right_clear =
        |own: &[(&String, bool)], other: &[(&String, f32, f32)], row_pad: f32| -> f32 {
            if own.is_empty() || own.iter().any(|(_, tall)| *tall) || other.is_empty() {
                return 0.0;
            }
            let min_left = other
                .iter()
                .map(|(_, x, _)| *x)
                .fold(f32::INFINITY, f32::min);
            ((sw_f - row_pad) - min_left).max(0.0)
        };
    let slot_center = |slots: &[SideSlot], start: f32| -> Option<f32> {
        let mut x = start;
        for (i, slot) in slots.iter().enumerate() {
            if i > 0 {
                x += sp;
            }
            match slot {
                SideSlot::Capsule(id) => {
                    let w = w_of(id.as_str());
                    if id.as_str() == target {
                        return Some(x + w * 0.5);
                    }
                    x += w;
                }
                SideSlot::Spacer(w) => x += *w,
            }
        }
        None
    };
    let tall_center = |tall: &[(&String, f32, f32)]| -> Option<f32> {
        tall.iter()
            .find(|(id, _, _)| id.as_str() == target)
            .map(|(_, x, w)| *x + *w * 0.5)
    };
    let center_group = |ids: &[&String]| -> Option<f32> {
        if !ids.iter().any(|id| id.as_str() == target) {
            return None;
        }
        let group_w: f32 = ids.iter().map(|id| w_of(id.as_str())).sum::<f32>()
            + if ids.len() > 1 {
                sp * (ids.len() - 1) as f32
            } else {
                0.0
            };
        let shift = group_center_shift_with(ids, sp, w_of);
        let mut x = (sw_f - group_w) / 2.0 - shift;
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                x += sp;
            }
            let w = w_of(id.as_str());
            if id.as_str() == target {
                return Some(x + w * 0.5);
            }
            x += w;
        }
        None
    };

    if s.modules.bar_left.iter().any(|x| x == target) && s.capsule_enabled(target) {
        if let Some(c) = tall_center(&r1_left_tall) {
            return (c + dx as f32) as i32;
        }
        let slots = left_children(&r1_left, &r2_left_tall, pad, sp, &width_of);
        if let Some(c) = slot_center(&slots, pad) {
            return (c + dx as f32) as i32;
        }
    }

    if s.modules.bar_center.iter().any(|x| x == target) && s.capsule_enabled(target) {
        let ids: Vec<&String> = s
            .modules
            .bar_center
            .iter()
            .filter(|id| visible(id) && !is_tall_module(s, id))
            .collect();
        if let Some(c) = center_group(&ids) {
            return (c + dx as f32) as i32;
        }
    }

    if s.modules.bar_right.iter().any(|x| x == target) && s.capsule_enabled(target) {
        if let Some(c) = tall_center(&r1_right_tall) {
            return (c + dx as f32) as i32;
        }
        let clear = right_clear(&r1_right, &r2_right_tall, pad);
        let slots = right_children(&r1_right, clear, &width_of);
        let total = slots_width(&slots, sp, &width_of);
        if let Some(c) = slot_center(&slots, sw_f - pad - total) {
            return (c + dx as f32) as i32;
        }
    }

    if has_bottom
        && s.modules.bar_bottom.iter().any(|x| x == target)
        && s.capsule_enabled(target)
    {
        match s.bottom_align(target) {
            "left" => {
                if let Some(c) = tall_center(&r2_left_tall) {
                    return (c + dx as f32) as i32;
                }
                let slots = left_children(&r2_left, &r1_left_tall, bottom_pad, sp, &width_of);
                if let Some(c) = slot_center(&slots, bottom_pad) {
                    return (c + dx as f32) as i32;
                }
            }
            "right" => {
                if let Some(c) = tall_center(&r2_right_tall) {
                    return (c + dx as f32) as i32;
                }
                let clear = right_clear(&r2_right, &r1_right_tall, bottom_pad);
                let slots = right_children(&r2_right, clear, &width_of);
                let total = slots_width(&slots, sp, &width_of);
                if let Some(c) = slot_center(&slots, sw_f - bottom_pad - total) {
                    return (c + dx as f32) as i32;
                }
            }
            _ => {
                let ids: Vec<&String> = s
                    .modules
                    .bar_bottom
                    .iter()
                    .filter(|id| {
                        visible(id)
                            && !is_tall_module(s, id)
                            && s.bottom_align(id) == "center"
                    })
                    .collect();
                if let Some(c) = center_group(&ids) {
                    return (c + dx as f32) as i32;
                }
            }
        }
    }

    200 + dx
}

pub fn capsule_center_x(s: &ShellSettings, sw: u32, target: &str) -> i32 {
    let sp = capsule_spacing(s);
    let width = |id: &str| -> f32 {
        if id == "tray" {
            let nw = s.bar.tray_width as f32;
            let fit = crate::bar::capsules::current_fit_scale();
            (nw * fit).clamp(nw.min(FIT_MIN_CAPSULE_W), nw)
        } else {
            capsule_actual_width(id)
        }
    };
    center_x_with(s, sw, target, sp, &width)
}

#[cfg(test)]
mod tests {
    use super::{capsule_height, capsule_slants_for};
    use crate::libraries::config::ShellSettings;
    use crate::libraries::style::shape_box::SlantSide;

    #[test]
    fn keystone_follows_center_slot_not_clock_id() {
        let mut s = ShellSettings::default();
        s.bar.slant_mode = "center".into();
        s.modules.bar_left = vec!["weather".into()];
        s.modules.bar_center = vec!["audio".into(), "clock".into(), "mic".into()];
        s.modules.bar_right = vec!["cpu".into()];

        assert_eq!(
            capsule_slants_for(&s, "clock"),
            (SlantSide::Left, SlantSide::Right, true)
        );
        assert_eq!(
            capsule_slants_for(&s, "weather"),
            (SlantSide::Left, SlantSide::Left, false)
        );

        s.modules.bar_left = vec!["clock".into()];
        s.modules.bar_center = vec!["audio".into(), "weather".into(), "mic".into()];

        assert_eq!(
            capsule_slants_for(&s, "clock"),
            (SlantSide::Left, SlantSide::Left, false)
        );
        assert_eq!(
            capsule_slants_for(&s, "weather"),
            (SlantSide::Left, SlantSide::Right, true)
        );
        assert_eq!(
            capsule_slants_for(&s, "audio"),
            (SlantSide::Left, SlantSide::Left, false)
        );
        assert_eq!(
            capsule_slants_for(&s, "mic"),
            (SlantSide::Right, SlantSide::Right, false)
        );
    }

    #[test]
    fn the_bar_squeezes_its_capsules_only_when_they_do_not_fit() {
        // Modules that fit are drawn at their natural width.
        assert_eq!(super::fit_scale(1800.0, 2512.0), 1.0);
        // More modules than the output holds: everything shrinks by one factor,
        // so the last capsule lands inside the bar instead of off the edge.
        let s = super::fit_scale(2500.0, 1872.0);
        assert!((s - 0.7488).abs() < 0.001);
        assert!(2500.0 * s <= 1872.0 + 0.01);
        // ...but only so far: past the floor the labels would be illegible.
        assert_eq!(super::fit_scale(10_000.0, 1872.0), super::MIN_FIT_SCALE);
        // Nothing measured yet: leave the width alone.
        assert_eq!(super::fit_scale(0.0, 1872.0), 1.0);
    }

    #[test]
    fn capsule_height_is_the_bar_minus_row_padding() {
        assert_eq!(capsule_height(50.0), 38.0);
        assert_eq!(capsule_height(4.0), 1.0);
    }

    #[test]
    fn second_row_aligns_modules_left_center_right() {
        let mut s = ShellSettings::default();
        s.bar.slant_mode = "center".into();
        s.modules.bar_bottom = vec!["audio".into(), "clock".into(), "mic".into()];
        s.modules
            .bar_bottom_align
            .insert("audio".into(), "left".into());
        s.modules
            .bar_bottom_align
            .insert("mic".into(), "right".into());

        assert_eq!(
            capsule_slants_for(&s, "audio"),
            (SlantSide::Left, SlantSide::Left, false)
        );
        assert_eq!(
            capsule_slants_for(&s, "clock"),
            (SlantSide::Left, SlantSide::Right, true)
        );
        assert_eq!(
            capsule_slants_for(&s, "mic"),
            (SlantSide::Right, SlantSide::Right, false)
        );
    }

    #[test]
    fn tall_module_needs_a_second_row_and_a_side() {
        let mut s: ShellSettings = serde_json::from_str(
            r#"{"bar_bottom":["custom:tall"],"bar_bottom_align":{"custom:tall":"left"},"custom_modules":[{"id":"custom:tall","name":"Tall","span_rows":true}]}"#,
        )
        .expect("parse settings");
        assert_eq!(
            super::tall_module_side(&s, "custom:tall"),
            Some(super::BarRegion::Left)
        );
        s.modules
            .bar_bottom_align
            .insert("custom:tall".into(), "center".into());
        assert_eq!(super::tall_module_side(&s, "custom:tall"), None);
        s.modules.bar_bottom.clear();
        assert_eq!(super::tall_module_side(&s, "custom:tall"), None);
    }

    #[test]
    fn builtin_module_can_span_both_rows() {
        let mut s: ShellSettings = serde_json::from_str(
            r#"{"bar_height":50,"bar_shape":"flat","bar_left":["cpu"],"bar_bottom":["clock"],"bar_bottom_align":{"clock":"left"},"span_rows":{"clock":true}}"#,
        )
        .expect("parse settings");
        assert_eq!(
            super::tall_module_side(&s, "clock"),
            Some(super::BarRegion::Left)
        );
        assert!(super::is_tall_module(&s, "clock"));
        assert!(!super::is_tall_module(&s, "cpu"));
        assert_eq!(super::capsule_box_height_for(&s, "clock"), 92.0);
        assert_eq!(super::capsule_box_height_for(&s, "cpu"), 42.0);
        let (_, dy) = super::burn_in_shift();
        assert_eq!(super::capsule_row_top(&s, "clock"), dy as f32);
        assert_eq!(super::capsule_row_top(&s, "cpu"), dy as f32);
        assert_eq!(super::capsule_box_top_for(&s, "clock"), 4.0 + dy as f32);
        assert_eq!(super::capsule_box_top_for(&s, "cpu"), 4.0 + dy as f32);
        s.modules.span_rows.clear();
        assert_eq!(super::tall_module_side(&s, "clock"), None);
    }

    #[test]
    fn wrapped_and_tall_slots_match_the_bar_layout() {
        let mut s: ShellSettings = serde_json::from_str(
            r#"{"bar_height":50,"bar_shape":"flat","bar_left":["weather","cpu","ram"],"bar_center":[],"bar_right":[],"bar_bottom":["clock"],"bar_bottom_align":{"clock":"left"},"span_rows":{"clock":true}}"#,
        )
        .expect("parse settings");
        let widths = |id: &str| match id {
            "weather" | "cpu" | "ram" => 100.0,
            "clock" => 80.0,
            _ => 80.0,
        };
        let (dx, _) = super::burn_in_shift();
        let sp = 10.0;
        // The tall clock sits at the left edge, so the main-row items wrap
        // past its right edge instead of drawing over it.
        assert_eq!(super::center_x_with(&s, 1000, "clock", sp, &widths), 64 + dx);
        assert_eq!(
            super::center_x_with(&s, 1000, "weather", sp, &widths),
            164 + dx
        );
        assert_eq!(super::center_x_with(&s, 1000, "cpu", sp, &widths), 274 + dx);
        assert_eq!(super::center_x_with(&s, 1000, "ram", sp, &widths), 384 + dx);

        // A tall module on the bottom right pushes the main-row right group
        // left so it stays clear of the tall slot.
        s.modules.bar_left.clear();
        s.modules.bar_right = vec!["weather".into(), "cpu".into()];
        s.modules
            .bar_bottom_align
            .insert("clock".into(), "right".into());
        assert_eq!(super::center_x_with(&s, 1000, "clock", sp, &widths), 936 + dx);
        assert_eq!(
            super::center_x_with(&s, 1000, "weather", sp, &widths),
            726 + dx
        );
        assert_eq!(super::center_x_with(&s, 1000, "cpu", sp, &widths), 836 + dx);
    }

    #[test]
    fn left_or_right_slant_mode_has_no_keystone_hexagon() {
        let mut s = ShellSettings::default();
        s.modules.bar_center = vec!["audio".into(), "clock".into(), "mic".into()];
        s.bar.slant_mode = "left".into();
        assert_eq!(
            capsule_slants_for(&s, "clock"),
            (SlantSide::Left, SlantSide::Left, false)
        );
        s.bar.slant_mode = "right".into();
        assert_eq!(
            capsule_slants_for(&s, "clock"),
            (SlantSide::Right, SlantSide::Right, false)
        );
    }
}
