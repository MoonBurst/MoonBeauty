use super::*;

impl MoonBeautyApp {
    pub fn compute_toast_rects(&self) -> Vec<(i32, i32, i32, i32)> {
        let s = &self.settings;
        let is_right = s.notifications.notif_corner.contains("right");
        let is_top = s.notifications.notif_corner.contains("top");

        let card_w = s.notifications.notif_card_width as i32;
        let card_h = s.notifications.notif_card_height as i32;
        let margin_x = s.notifications.notif_margin_x.max(16);
        let baseline = s.notifications.notif_baseline_y;
        let surface_w = (s.notifications.notif_card_width as i32 + 2 * s.notifications.notif_margin_x + 100).max(200);

        let pad_top = if is_top { baseline } else { 0 };
        let pad_left = if is_right { 0 } else { margin_x };
        let pad_right = if is_right { margin_x } else { 0 };

        let peek = s.notifications.notif_stack_overlap.abs().max(4);
        let drop_dist = s.notifications.notif_drop_distance_px as i32;
        let fixed_base = drop_dist + 4 * peek;

        let x_surface = if is_right {
            surface_w - pad_right - card_w
        } else {
            pad_left
        };

        let n = self.notifs.active_toasts.len();
        let mut rects = Vec::with_capacity(n);
        for i in 0..n {
            let y_surface = pad_top + fixed_base - (i as i32) * peek;
            rects.push((x_surface, y_surface, card_w, card_h));
        }
        rects
    }

    pub fn build_notif_layer_settings(&self) -> iced_layershell::reexport::NewLayerShellSettings {
        use iced_layershell::reexport::{
            Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption,
        };
        let corner = &self.settings.notifications.notif_corner;
        let is_top = corner.contains("top");
        let is_right = corner.contains("right");
        let anchor = match (is_top, is_right) {
            (true, true) => Anchor::Top | Anchor::Right,
            (true, false) => Anchor::Top | Anchor::Left,
            (false, true) => Anchor::Bottom | Anchor::Right,
            (false, false) => Anchor::Bottom | Anchor::Left,
        };
        let target = self.settings.notifications.notif_screen_name.trim();
        let output_option =
            if !target.is_empty() && target != "Auto" && target != "Auto (Primary)" {
                OutputOption::TargetScreen(target.to_string())
            } else if let Some(primary) = moonbeauty::bar::tooltip_spawn::resolve_primary_output()
            {
                OutputOption::TargetScreen(primary)
            } else {
                OutputOption::None
            };
        NewLayerShellSettings {
            size: Some((1, 1)),
            exclusive_zone: Some(-1),
            anchor,
            layer: Layer::Overlay,
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::None,
            output_option,
            events_transparent: false,
            namespace: Some("mbs-notif-surface".to_string()),
        }
    }

    pub(crate) fn recreate_notif_layer(&mut self) -> Command<Message> {
        let mut cmds = Vec::new();
        if let Some(old_id) = self.notif_window_id.take() {
            self.closing_notif_id = Some(old_id);
            cmds.push(Command::done(Message::CloseNotifLayer(old_id)));
        }
        let new_id = iced::window::Id::unique();
        self.notif_window_id = Some(new_id);
        self.notif_surface_size = (1, 1);
        self.last_toast_count = 0;
        cmds.push(Command::done(Message::OpenNotifLayer(
            new_id,
            self.build_notif_layer_settings(),
        )));
        Command::batch(cmds)
    }

}
