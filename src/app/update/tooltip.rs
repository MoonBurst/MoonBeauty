//! In-bar tooltip update handlers, extracted from `app/update.rs`.
//!
//! Covers `Message::InBarWeatherTip`, `Message::InBarSysTip`, and
//! `Message::InBarInfoTip`.

use super::*;

impl MoonBeautyApp {
    fn close_tooltip_if_needed(&mut self, should_close: bool) -> Option<Command<Message>> {
        if !should_close {
            return None;
        }
        self.in_bar_tooltip = None;
        self.tooltip_capsule = None;
        self.tooltip_window_id.take().map(|wid| {
            self.closing_tooltip_id = Some(wid);
            Command::done(Message::CloseNotifLayer(wid))
        })
    }

    fn finish_simple_tooltip(
        &mut self,
        cmd: Command<Message>,
        should_close: bool,
    ) -> Command<Message> {
        if let Some(close_cmd) = self.close_tooltip_if_needed(should_close) {
            return Command::batch([cmd, close_cmd]);
        }
        cmd
    }

    pub(crate) fn handle_in_bar_weather_tip(
        &mut self,
        m: moonbeauty::bar::weather::tooltip::Message,
    ) -> Command<Message> {
        let Some(InBarTooltip::Weather(ref mut app)) = self.in_bar_tooltip else {
            return Command::none();
        };
        let cmd = app.update(m).map(Message::InBarWeatherTip);
        let should_close = app.shell.should_close;
        self.finish_simple_tooltip(cmd, should_close)
    }

    pub(crate) fn handle_in_bar_sys_tip(
        &mut self,
        m: moonbeauty::overlays::system_tooltip::Message,
    ) -> Command<Message> {
        let Some(InBarTooltip::System(ref mut app)) = self.in_bar_tooltip else {
            return Command::none();
        };
        let cmd = app.update(m).map(Message::InBarSysTip);
        let should_close = app.shell.should_close;
        self.finish_simple_tooltip(cmd, should_close)
    }

    pub(crate) fn handle_in_bar_info_tip(
        &mut self,
        m: moonbeauty::overlays::info_tooltip::Message,
    ) -> Command<Message> {
        let Some(InBarTooltip::Info(ref mut app)) = self.in_bar_tooltip else {
            return Command::none();
        };
        let cmd = app.update(m).map(Message::InBarInfoTip);
        let open_cal = app.take_open_calendar_editor();
        let open_unified = app.take_open_unified_editor();
        let open_custom = app.take_open_custom_editor();
        let should_close = app.shell.should_close;
        let close_cmd = self.close_tooltip_if_needed(should_close);

        let mut batch = vec![cmd];
        if let Some((y, mo, day_opt)) = open_cal {
            if let Some(d) = day_opt {
                std::env::set_var("MBS_CALENDAR_DATE", format!("{y}:{mo}:{d}"));
            } else {
                std::env::set_var("MBS_CALENDAR_DATE", format!("{y}:{mo}"));
            }
            let ov_cmd = self.open_in_process_overlay(OverlayTarget::Calendar);
            std::env::remove_var("MBS_CALENDAR_DATE");
            batch.push(ov_cmd);
        } else if open_unified {
            batch.push(self.open_in_process_overlay(OverlayTarget::Unified));
        } else if let Some(id_opt) = open_custom {
            let ov_cmd = self.open_in_process_overlay(OverlayTarget::CustomEditor);
            if let Some(id) = id_opt {
                self.custom_editor.select_by_id(&id, &self.settings);
            }
            batch.push(ov_cmd);
        }

        if let Some(c) = close_cmd {
            batch.push(c);
        }
        if batch.len() == 1 {
            batch.pop().unwrap()
        } else {
            Command::batch(batch)
        }
    }
}
