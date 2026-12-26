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
    let n = items.len();
    if n < 3 || n.is_multiple_of(2) {
        return 0.0;
    }
    let mid = n / 2;
    let mut total = 0.0_f32;
    for (i, id) in items.iter().enumerate() {
        total += capsule_actual_width(id.as_str());
        if i + 1 < n {
            total += sp;
        }
    }
    let mut before = 0.0_f32;
    for id in items.iter().take(mid) {
        before += capsule_actual_width(id.as_str()) + sp;
    }
    let mid_w = capsule_actual_width(items[mid].as_str());
    (before + mid_w / 2.0) - total / 2.0
}

/// Width of a whole row: its capsules plus the spacing between them, taken
/// from the widths the bar actually laid out.
pub fn row_width(items: &[&String], sp: f32) -> f32 {
    let n = items.len();
    items
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let w = capsule_actual_width(id.as_str());
            if i + 1 < n {
                w + sp
            } else {
                w
            }
        })
        .sum()
}

/// Horizontal gap the bar draws between capsules. Spacing scales with the
/// capsules when the bar is squeezed, overlap included.
pub fn capsule_spacing(s: &ShellSettings) -> f32 {
    let raw = s.bar.safe_capsule_spacing() as f32;
    raw * crate::bar::capsules::current_fit_scale()
}

/// Top edge of a capsule inside the bar surface: 0 for the main row,
/// `bar_height` for the second row.
pub fn capsule_row_top(s: &ShellSettings, id: &str) -> f32 {
    let top = if s.modules.bar_bottom.iter().any(|x| x == id) && s.capsule_enabled(id) {
        s.bar.bar_height as f32
    } else {
        0.0
    };
    top + burn_in_shift().1 as f32
}

pub fn capsule_center_x(s: &ShellSettings, sw: u32, target: &str) -> i32 {
    let dx = burn_in_shift().0;
    let sw_f = sw as f32;
    let sp = capsule_spacing(s);
    let pad = BAR_PADDING_X;

    let visible = |id: &String| s.capsule_enabled(id);
    let left_items: Vec<&String> = s.modules.bar_left.iter().filter(|id| visible(id)).collect();
    let center_items: Vec<&String> = s
        .modules
        .bar_center
        .iter()
        .filter(|id| visible(id))
        .collect();
    let right_items: Vec<&String> = s
        .modules
        .bar_right
        .iter()
        .filter(|id| visible(id))
        .collect();

    let w_of = capsule_actual_width;

    // 1. bar_left
    let mut x = pad;
    for (i, id) in left_items.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32 + dx;
        }
        x += w + if i + 1 < left_items.len() { sp } else { 0.0 };
    }

    // 2. bar_center: centered on the screen itself, independent of the
    // widths of the left and right groups. For an odd group the middle
    // capsule is the one that sits on the screen center.
    let right_w = row_width(&right_items, sp);
    let center_w = row_width(&center_items, sp);
    let avail = sw_f - 2.0 * pad;
    let center_shift = group_center_shift(&center_items, sp);
    let mut x = (sw_f - center_w) / 2.0 - center_shift;
    for (i, id) in center_items.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32 + dx;
        }
        x += w + if i + 1 < center_items.len() { sp } else { 0.0 };
    }

    // 3. bar_right
    let mut x = pad + avail - right_w;
    for (i, id) in right_items.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32 + dx;
        }
        x += w + if i + 1 < right_items.len() { sp } else { 0.0 };
    }

    // 4. bar_bottom: left, centre and right groups on the second row.
    let bottom_pad = bottom_row_padding_x(s, &ShellTheme::from_settings(s));
    let bottom_left: Vec<&String> = s
        .modules
        .bar_bottom
        .iter()
        .filter(|id| visible(id) && s.bottom_align(id) == "left")
        .collect();
    let bottom_center: Vec<&String> = s
        .modules
        .bar_bottom
        .iter()
        .filter(|id| visible(id) && s.bottom_align(id) == "center")
        .collect();
    let bottom_right: Vec<&String> = s
        .modules
        .bar_bottom
        .iter()
        .filter(|id| visible(id) && s.bottom_align(id) == "right")
        .collect();
    let bottom_center_w = row_width(&bottom_center, sp);
    let bottom_right_w = row_width(&bottom_right, sp);
    let bottom_center_shift = group_center_shift(&bottom_center, sp);

    let mut x = bottom_pad;
    for (i, id) in bottom_left.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32 + dx;
        }
        x += w + if i + 1 < bottom_left.len() { sp } else { 0.0 };
    }

    let mut x = (sw_f - bottom_center_w) / 2.0 - bottom_center_shift;
    for (i, id) in bottom_center.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32 + dx;
        }
        x += w + if i + 1 < bottom_center.len() { sp } else { 0.0 };
    }

    let mut x = sw_f - bottom_pad - bottom_right_w;
    for (i, id) in bottom_right.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32 + dx;
        }
        x += w + if i + 1 < bottom_right.len() { sp } else { 0.0 };
    }

    200 + dx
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
