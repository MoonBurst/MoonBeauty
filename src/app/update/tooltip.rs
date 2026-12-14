//! In-bar tooltip update handlers, extracted from `app/update.rs`.
//!
//! Covers `Message::InBarWeatherTip`, `Message::InBarSysTip`, and
//! `Message::InBarInfoTip`.

use super::*;

impl MoonBeautyApp {
    /// Drop the tooltip and close its layer surface, when one is open.
    ///
    /// If a capsule was clicked while this dropdown was retracting, that one
    /// opens as soon as the surface is free, so a hand-over leaves no gap and
    /// never shows both dropdowns at once.
    fn close_tooltip_if_needed(&mut self, should_close: bool) -> Option<Command<Message>> {
        if !should_close {
            return None;
        }
        let pending = self.pending_tooltip.take();
        let close = self.dismiss_tooltip_child();
        match pending {
            Some(id) => Some(Command::batch([close, self.toggle_tooltip(&id)])),
            None => Some(close),
        }
    }

    /// A hand-over waits for the dropdown on screen to finish closing. If that
    /// close is called off instead (its capsule pressed again), the hand-over
    /// goes with it — otherwise the other dropdown would pop open later, when
    /// this one finally closes.
    fn drop_cancelled_handover(&mut self, was_closing: bool) {
        let still_closing = self.in_bar_tooltip.as_ref().is_some_and(|t| t.is_closing());
        if was_closing && !still_closing {
            self.pending_tooltip = None;
        }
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

    /// A press on the bar row under an open dropdown: the dropdown's surface is
    /// in front of the bar there, so the press is forwarded to the module under
    /// the pointer and does whatever that module's bar capsule does.
    fn press_module_under_tooltip(&mut self, id: String) -> Command<Message> {
        crate::dbg_log!("[tooltip] bar press under dropdown: {:?}", id);
        self.handle_capsule_action(moonbeauty::bar::capsules::Capsule::press_action(&id))
    }

    pub(crate) fn handle_in_bar_weather_tip(
        &mut self,
        m: moonbeauty::bar::weather::tooltip::Message,
    ) -> Command<Message> {
        if let moonbeauty::bar::weather::tooltip::Message::CapsulePress(id) = m {
            return self.press_module_under_tooltip(id);
        }
        // A place from the address lookup is already written to the settings
        // by the dropdown. Fetch its weather here too, so the bar capsule
        // changes as soon as the address lands instead of at the next tick.
        let set_location = matches!(
            m,
            moonbeauty::bar::weather::tooltip::Message::Located(Ok(_))
        );
        let was_closing = self.in_bar_tooltip.as_ref().is_some_and(|t| t.is_closing());
        let (mut cmd, should_close) = {
            let Some(InBarTooltip::Weather(ref mut app)) = self.in_bar_tooltip else {
                return Command::none();
            };
            (
                app.update(m).map(Message::InBarWeatherTip),
                app.shell.should_close,
            )
        };
        if set_location {
            cmd = Command::batch([cmd, self.handle_tick_weather()]);
        }
        self.drop_cancelled_handover(was_closing);
        self.finish_simple_tooltip(cmd, should_close)
    }

    pub(crate) fn handle_in_bar_sys_tip(
        &mut self,
        m: moonbeauty::overlays::system_tooltip::Message,
    ) -> Command<Message> {
        if let moonbeauty::overlays::system_tooltip::Message::CapsulePress(id) = m {
            return self.press_module_under_tooltip(id);
        }
        let was_closing = self.in_bar_tooltip.as_ref().is_some_and(|t| t.is_closing());
        let (cmd, should_close) = {
            let Some(InBarTooltip::System(ref mut app)) = self.in_bar_tooltip else {
                return Command::none();
            };
            (
                app.update(m).map(Message::InBarSysTip),
                app.shell.should_close,
            )
        };
        self.drop_cancelled_handover(was_closing);
        self.finish_simple_tooltip(cmd, should_close)
    }

    pub(crate) fn handle_in_bar_info_tip(
        &mut self,
        m: moonbeauty::overlays::info_tooltip::Message,
    ) -> Command<Message> {
        if let moonbeauty::overlays::info_tooltip::Message::CapsulePress(id) = m {
            return self.press_module_under_tooltip(id);
        }
        let was_closing = self.in_bar_tooltip.as_ref().is_some_and(|t| t.is_closing());
        let Some(InBarTooltip::Info(ref mut app)) = self.in_bar_tooltip else {
            return Command::none();
        };
        let cmd = app.update(m).map(Message::InBarInfoTip);
        let open_cal = app.take_open_calendar_editor();
        let open_unified = app.take_open_unified_editor();
        let open_custom = app.take_open_custom_editor();
        let should_close = app.shell.should_close;
        self.drop_cancelled_handover(was_closing);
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
