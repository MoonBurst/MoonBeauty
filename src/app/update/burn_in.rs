//! Anti-burn-in pixel and color shift for the bar.
//!
//! Every interval the bar moves a few pixels and turns its color hues by a
//! small random angle. The content moves sideways inside the bar, and the
//! whole bar layer moves down with its layer margin. Tooltip placement reads
//! the shift through `bar::geometry`, so a dropdown stays under its capsule.

use super::*;
use moonbeauty::libraries::config::settings::{BURN_IN_MAX_COLOR_SHIFT_DEG, BURN_IN_MAX_SHIFT_PX};

impl MoonBeautyApp {
    fn next_random(&mut self) -> u64 {
        let mut x = self.burn_in_rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.burn_in_rng = x;
        x
    }

    fn next_burn_in_shift(&mut self, range: i32) -> (i32, i32) {
        let x = self.next_random();
        let span = (range * 2 + 1) as u64;
        let dx = (x % span) as i32 - range;
        let dy = ((x >> 32) % (range as u64 + 1)) as i32;
        if (dx, dy) != self.bar_shift {
            return (dx, dy);
        }
        // Make sure each step changes the position.
        if range == 0 {
            return (0, 0);
        }
        let next_dy = (dy + 1) % (range + 1);
        if next_dy != dy {
            (dx, next_dy)
        } else {
            (((dx + 1 + range) % (2 * range + 1)) - range, dy)
        }
    }

    fn next_burn_in_hue(&mut self, max_deg: i32) -> f32 {
        if max_deg <= 0 {
            return 0.0;
        }
        let x = self.next_random();
        let span = (max_deg * 2 + 1) as u64;
        let deg = (x % span) as i32 - max_deg;
        if deg != 0 {
            deg as f32
        } else if self.burn_in_hue <= 0.0 {
            1.0
        } else {
            -1.0
        }
    }

    fn apply_burn_in_shift(&mut self, dx: i32, dy: i32, hue: f32) -> Command<Message> {
        self.bar_shift = (dx, dy);
        self.burn_in_hue = hue;
        self.bar_theme = self.theme.with_hue_shift(hue);
        moonbeauty::bar::geometry::set_burn_in_shift(dx, dy);
        let mut cmds = Vec::new();
        if let Some(id) = self.main_window_id {
            cmds.push(Command::done(Message::MoveNotifLayer(id, (dy, 0, 0, 0))));
        }
        if self.in_bar_tooltip.is_some() {
            cmds.push(self.sync_in_bar_tooltip());
        }
        if cmds.is_empty() {
            Command::none()
        } else {
            Command::batch(cmds)
        }
    }

    /// Rebuild the bar theme from `theme` after the base colors changed.
    pub(crate) fn refresh_bar_theme(&mut self) {
        self.bar_theme = self.theme.with_hue_shift(self.burn_in_hue);
    }

    /// Rebuild all themes from `settings` after the settings changed.
    pub(crate) fn reload_theme(&mut self) {
        self.theme = ShellTheme::from_settings(&self.settings);
        self.overlay_theme = self.theme.scaled(self.settings.overlay_scale());
        self.refresh_bar_theme();
    }

    /// True when anti-burn-in is off, or the bar shift or color turn is
    /// outside the range the settings allow.
    pub(crate) fn burn_in_out_of_range(&self) -> bool {
        let range = self.settings.bar.burn_in_shift_px.min(BURN_IN_MAX_SHIFT_PX) as i32;
        let max_deg = self
            .settings
            .bar
            .burn_in_color_shift
            .min(BURN_IN_MAX_COLOR_SHIFT_DEG) as i32;
        !self.settings.bar.burn_in_enabled
            || (range == 0 && max_deg == 0)
            || self.bar_shift.0.abs() > range
            || self.bar_shift.1.abs() > range
            || self.burn_in_hue.abs() > max_deg as f32
    }

    pub(crate) fn reset_burn_in_shift(&mut self) -> Command<Message> {
        if self.bar_shift == (0, 0) && self.burn_in_hue == 0.0 {
            return Command::none();
        }
        self.apply_burn_in_shift(0, 0, 0.0)
    }

    pub(crate) fn handle_burn_in_tick(&mut self) -> Command<Message> {
        let range = self.settings.bar.burn_in_shift_px.min(BURN_IN_MAX_SHIFT_PX) as i32;
        let max_deg = self
            .settings
            .bar
            .burn_in_color_shift
            .min(BURN_IN_MAX_COLOR_SHIFT_DEG) as i32;
        if !self.settings.bar.burn_in_enabled || (range <= 0 && max_deg <= 0) {
            return self.reset_burn_in_shift();
        }
        let (dx, dy) = if range > 0 {
            self.next_burn_in_shift(range)
        } else {
            (0, 0)
        };
        let hue = self.next_burn_in_hue(max_deg);
        self.apply_burn_in_shift(dx, dy, hue)
    }
}
