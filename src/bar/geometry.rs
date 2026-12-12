//! Bar layout geometry — capsule positions and widths.
//!
//! These functions translate `ShellSettings` into pixel coordinates for
//! capsule centers. They're used by the `Message::TopBar` handler to
//! anchor tooltips under the correct capsule.

use crate::libraries::config::ShellSettings;
use crate::libraries::style::shape_box::SlantSide;

/// Horizontal padding the bar's content row takes on each side. Capsule x
/// positions must include it or every dropdown lands left of its capsule.
pub const BAR_PADDING_X: f32 = 24.0;
/// Vertical padding of the bar's content row.
pub const BAR_PADDING_Y: f32 = 4.0;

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

pub fn capsule_center_x(s: &ShellSettings, sw: u32, target: &str) -> i32 {
    let sw_f = sw as f32;
    let sp = s.bar.capsule_spacing as f32;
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
            return (x + w / 2.0) as i32;
        }
        x += w + if i + 1 < left_items.len() { sp } else { 0.0 };
    }

    // 2. bar_center
    let left_w = row_width(&left_items, sp);
    let right_w = row_width(&right_items, sp);
    let center_w = row_width(&center_items, sp);
    let avail = sw_f - 2.0 * pad;
    let fill_w = ((avail - left_w - center_w - right_w) / 2.0).max(0.0);
    let mut x = pad + left_w + fill_w;
    for (i, id) in center_items.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32;
        }
        x += w + if i + 1 < center_items.len() { sp } else { 0.0 };
    }

    // 3. bar_right
    let mut x = pad + avail - right_w;
    for (i, id) in right_items.iter().enumerate() {
        let w = w_of(id.as_str());
        if id.as_str() == target {
            return (x + w / 2.0) as i32;
        }
        x += w + if i + 1 < right_items.len() { sp } else { 0.0 };
    }

    200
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

        // Rearrange: move clock to bar_left and weather to center keystone.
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
