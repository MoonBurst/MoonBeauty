//! Window lifecycle update handlers, extracted from `app/update.rs`.
//!
//! Covers `Message::WindowClosed(wid)`.

use super::*;

impl MoonBeautyApp {
    pub(crate) fn handle_window_closed(&mut self, wid: iced::window::Id) -> Command<Message> {
        if self.closing_tooltip_id == Some(wid) {
            self.closing_tooltip_id = None;
        }
        if self.closing_notif_id == Some(wid) {
            self.closing_notif_id = None;
        }
        if self.closing_overlay_id == Some(wid) {
            self.closing_overlay_id = None;
        }
        if self.overlay_window_id == Some(wid) {
            self.overlay_window_id = None;
            self.active_overlay = None;
            self.reset_overlay_state();
        }
        if self.tooltip_window_id == Some(wid) {
            self.tooltip_window_id = None;
            self.in_bar_tooltip = None;
            self.tooltip_placement = None;
        }
        Command::none()
    }
}
