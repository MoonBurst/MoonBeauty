use super::*;

/// Ask the custom module to run its commands again and hand the new body,
/// list items and error back as one `Loaded` message.
pub(crate) fn custom_overlay_reload(
    def: crate::libraries::config::settings::CustomModuleDef,
) -> Command<Message> {
    Command::perform(
        moonbeauty::libraries::backend::custom::load_custom_overlay_data(def),
        |(body, items, err)| {
            Message::CustomOverlay(CustomOverlayMessage::Loaded { body, items, err })
        },
    )
}

impl MoonBeautyApp {
    pub(crate) fn reset_overlay_state(&mut self) {
        self.launcher = AppLauncher::new_empty();
        self.clipboard = ClipboardOverlay::new();
        self.email = EmailOverlay::empty();
        self.pass = PassOverlay::empty();
        self.dict = DictionaryOverlay::empty();
        self.notes = NotesOverlay::empty();
        self.todo = TodoOverlay::empty();
        self.calendar = CalendarOverlay::empty();
        self.reminders = RemindersOverlay::empty();
        self.settings_ui = SettingsOverlay::empty();
        self.unified_editor = UnifiedEditorOverlay::empty();
        self.annotator = AnnotatorOverlay::new();
        self.custom_overlay = CustomModuleOverlay::empty();
        self.custom_editor = CustomEditorOverlay::empty();
        #[cfg(target_os = "linux")]
        #[allow(unsafe_code)]
        unsafe {
            libc::malloc_trim(0);
        }
    }

    pub(crate) fn overlay_surface_size(&self, target: &OverlayTarget) -> (u32, u32) {
        overlay_surface_size_for(target, &self.settings)
    }

    pub(crate) fn build_overlay_init_cmd(&mut self, target: &OverlayTarget) -> Command<Message> {
        match target {
            OverlayTarget::Launcher => {
                self.launcher = AppLauncher::new();
                after_layout(
                    iced::widget::operation::focus("launcher_search").map(Message::Launcher),
                    Message::Launcher(LauncherMessage::Refocus),
                )
            }
            OverlayTarget::Calc => {
                self.calc = if let Ok(expr) = std::env::var("MBS_CALC_EXPR") {
                    CalculatorOverlay::new_with_input(&expr)
                } else {
                    CalculatorOverlay::new()
                };
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::calc::CALC_INPUT_ID)
                        .map(Message::Calc),
                    Message::Calc(CalcMessage::Refocus),
                )
            }
            OverlayTarget::Calendar => {
                self.calendar = match self.pending_calendar_date.take() {
                    Some((y, mo, day)) => CalendarOverlay::new_at(y, mo, day),
                    None => CalendarOverlay::new(),
                };
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::calendar::CALENDAR_TITLE_ID,
                    )
                    .map(Message::Calendar),
                    Message::Calendar(CalendarMessage::Refocus),
                )
            }
            OverlayTarget::Pass => {
                self.pass = PassOverlay::new();
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::pass::PASS_SEARCH_ID)
                        .map(Message::Pass),
                    Message::Pass(PassMessage::Refocus),
                )
            }
            OverlayTarget::Dictionary => {
                self.dict = DictionaryOverlay::new();
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::dictionary::DICT_SEARCH_ID,
                    )
                    .map(Message::Dict),
                    Message::Dict(DictMessage::Refocus),
                )
            }
            OverlayTarget::Clipboard => {
                self.clipboard = ClipboardOverlay::new();
                Command::batch([
                    after_layout(
                        iced::widget::operation::focus(
                            moonbeauty::overlays::clipboard::CLIPBOARD_SEARCH_ID,
                        )
                        .map(Message::Clipboard),
                        Message::Clipboard(ClipboardMessage::Refocus),
                    ),
                    Command::perform(ClipboardOverlay::reload(), |entries| {
                        Message::Clipboard(ClipboardMessage::Reloaded(entries))
                    }),
                ])
            }
            OverlayTarget::Notes => {
                self.notes = NotesOverlay::new();
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::notes::NOTES_INPUT_ID)
                        .map(Message::Notes),
                    Message::Notes(NotesMessage::Refocus),
                )
            }
            OverlayTarget::Todo => {
                self.todo = TodoOverlay::new();
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::todo::TODO_INPUT_ID)
                        .map(Message::Todo),
                    Message::Todo(TodoMessage::Refocus),
                )
            }
            OverlayTarget::Unicode => {
                self.unicode = UnicodeOverlay::new();
                after_layout(
                    iced::widget::operation::focus(moonbeauty::overlays::unicode::UNICODE_INPUT_ID)
                        .map(Message::Unicode),
                    Message::Unicode(UnicodeMessage::Refocus),
                )
            }
            OverlayTarget::Unified => {
                self.unified_editor = UnifiedEditorOverlay::new(&self.settings);
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::unified_editor::UNIFIED_NAME_ID,
                    )
                    .map(Message::UnifiedEditor),
                    Message::UnifiedEditor(UnifiedEditorMessage::Refocus),
                )
            }
            OverlayTarget::CustomEditor => {
                self.custom_editor = CustomEditorOverlay::new(&self.settings);
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::custom_editor::CUSTOM_EDITOR_NAME_ID,
                    )
                    .map(Message::CustomEditor),
                    Message::CustomEditor(CustomEditorMessage::Refocus),
                )
            }
            OverlayTarget::Custom(id) => {
                self.custom_overlay = CustomModuleOverlay::new(id, &self.settings);
                let mut cmds = Vec::new();
                if self.custom_overlay.has_input() {
                    cmds.push(after_layout(
                        iced::widget::operation::focus(
                            moonbeauty::overlays::custom_overlay::CUSTOM_OVERLAY_INPUT_ID,
                        )
                        .map(Message::CustomOverlay),
                        Message::CustomOverlay(CustomOverlayMessage::Refocus),
                    ));
                }
                if let Some(def) = self.settings.custom_module(id).cloned() {
                    cmds.push(custom_overlay_reload(def));
                }
                Command::batch(cmds)
            }
            OverlayTarget::Email => {
                self.email = EmailOverlay::new();
                Command::batch([
                    Command::done(Message::Email(EmailMessage::SetLoading)),
                    Command::perform(
                        async {
                            moonbeauty::libraries::backend::email::client::fetch_folder_list().await
                        },
                        |res| match res {
                            Ok(folders) => Message::Email(EmailMessage::FoldersLoaded(folders)),
                            Err(_) => Message::Email(EmailMessage::SyncDone),
                        },
                    ),
                    Command::perform(
                        async {
                            moonbeauty::libraries::backend::email::client::load_envelopes_cached(
                                "INBOX",
                            )
                        },
                        |envs| {
                            Message::Email(EmailMessage::EnvelopesLoaded("INBOX".to_string(), envs))
                        },
                    ),
                ])
            }
            OverlayTarget::Reminders => {
                self.reminders = RemindersOverlay::new();
                after_layout(
                    iced::widget::operation::focus(
                        moonbeauty::overlays::reminders::REMINDER_TASK_ID,
                    )
                    .map(Message::Reminders),
                    Message::Reminders(ReminderMessage::InitialFocus),
                )
            }
            OverlayTarget::NotificationsHistory => {
                self.notifs.sync_history_from_disk_if_changed();
                if self.notifs.selected_history_id.is_none() {
                    self.notifs.selected_history_id = self.notifs.history.first().map(|t| t.id);
                }
                // The history list is anchored to its bottom, so it opens
                // on the newest entry without a scroll command.
                Command::none()
            }
            OverlayTarget::Settings => {
                self.settings_ui = SettingsOverlay::new(&self.settings);
                Command::none()
            }
            OverlayTarget::Power => {
                self.power = PowerOverlay::new();
                Command::none()
            }
            OverlayTarget::Amogus => {
                self.amogus = AmogusOverlay::new();
                Command::none()
            }
            OverlayTarget::Rng => {
                self.rng = RngOverlay::new();
                Command::none()
            }
            OverlayTarget::Annotator | OverlayTarget::Lockscreen => Command::none(),
        }
    }

    pub(crate) fn open_in_process_overlay(&mut self, target: OverlayTarget) -> Command<Message> {
        if matches!(target, OverlayTarget::Lockscreen) {
            return self.start_lockscreen_service();
        }
        let tip_cmd = if matches!(target, OverlayTarget::Settings) {
            Command::none()
        } else {
            self.dismiss_tooltip_child()
        };
        if !matches!(target, OverlayTarget::Annotator) {
            self.reset_overlay_state();
        }
        let init_cmd = self.build_overlay_init_cmd(&target);
        let keyboard =
            moonbeauty::libraries::overlay_surface::overlay_keyboard_interactivity(&target);
        // A layer surface keeps the keyboard grab it was created with: layer
        // shell has no request to change it after mapping. Reusing the open
        // surface for a target that wants a different grab would leave the
        // tracker holding the keyboard the launcher asked for, so that switch
        // gets a fresh surface instead.
        let regrab = self.overlays.window().is_some() && self.overlays.keyboard() != Some(keyboard);
        let mut cmds = vec![tip_cmd, init_cmd];
        if regrab {
            if let Some(old) = self.overlays.begin_close() {
                cmds.push(Command::done(Message::CloseNotifLayer(old)));
            }
        }
        self.overlays.set_target(target.clone());
        let (surf_w, surf_h) = self.overlay_surface_size(&target);
        let wid = if let Some(wid) = self.overlays.window() {
            cmds.push(Command::done(Message::ResizeNotifSurface(
                Some(wid),
                surf_w,
                surf_h,
            )));
            wid
        } else {
            use iced_layershell::reexport::{Anchor, Layer, NewLayerShellSettings, OutputOption};
            let wid = iced::window::Id::unique();
            self.overlays.attach(wid, keyboard);
            let layer_settings = NewLayerShellSettings {
                size: Some((surf_w, surf_h)),
                exclusive_zone: Some(-1),
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: Layer::Overlay,
                margin: None,
                keyboard_interactivity: keyboard,
                // Bind to the focused monitor explicitly. `OutputOption::None`
                // leaves placement to the compositor, which picked a different
                // output from one open to the next.
                output_option: focused_output_name()
                    .map(OutputOption::TargetScreen)
                    .unwrap_or(OutputOption::None),
                events_transparent: false,
                namespace: Some(format!("mbs-overlay-{}", target.as_arg())),
            };
            cmds.push(Command::done(Message::OpenNotifLayer(wid, layer_settings)));
            wid
        };
        if matches!(target, OverlayTarget::Settings) {
            if let Some(cmd) = self.settings_input_region_cmd(wid, surf_w, surf_h) {
                cmds.push(cmd);
            }
        }
        Command::batch(cmds)
    }

    /// Keep only the settings card clickable, so the bar stays reachable
    /// while the settings surface is open.
    pub(crate) fn settings_input_region_cmd(
        &self,
        wid: iced::window::Id,
        card_w: u32,
        card_h: u32,
    ) -> Option<Command<Message>> {
        if self.is_standalone {
            return None;
        }
        // The surface can be exactly card-sized (Sway centers a sized layer
        // surface) or full-output (compositors that ignore the size on a
        // four-side anchor). Center the card in the real surface size.
        let (sw, sh) = self.overlay_surface_px.unwrap_or((card_w, card_h));
        let x = ((sw as i32 - card_w as i32) / 2).max(0);
        let y = ((sh as i32 - card_h as i32) / 2).max(0);
        Some(Command::done(Message::SetToastInputRegion(
            Some(wid),
            vec![(x, y, card_w as i32, card_h as i32)],
        )))
    }

    pub(crate) fn close_in_process_overlay(&mut self) -> Command<Message> {
        if matches!(
            self.overlays.target(),
            Some(OverlayTarget::Settings | OverlayTarget::Unified | OverlayTarget::CustomEditor)
        ) {
            let _ = self.settings.save();
        }
        self.reset_overlay_state();
        if let Some(wid) = self.overlays.begin_close() {
            return Command::done(Message::CloseNotifLayer(wid));
        }
        Command::none()
    }

    pub(crate) fn close_or_exit(&mut self) -> Command<Message> {
        if self.is_standalone {
            std::process::exit(0);
        }
        self.close_in_process_overlay()
    }

    pub(crate) fn run_and_close_or_exit(
        &mut self,
        future: impl std::future::Future<Output = ()> + Send + 'static,
    ) -> Command<Message> {
        if self.is_standalone {
            run_then_exit(future);
        }
        let close_cmd = self.close_in_process_overlay();
        Command::batch([close_cmd, Command::perform(future, |_| Message::Noop)])
    }

    pub(crate) fn sync_active_custom_streams(&self) {
        let active_streams: Vec<_> = self
            .settings
            .modules
            .custom_modules
            .iter()
            .filter(|m| self.settings.is_capsule_active(&m.id))
            .cloned()
            .collect();
        moonbeauty::libraries::backend::custom::sync_stream_workers(&active_streams);
    }

    pub(crate) fn toggle_in_process_overlay(&mut self, target: OverlayTarget) -> Command<Message> {
        if self.overlays.is_open_as(&target) {
            self.close_in_process_overlay()
        } else {
            self.open_in_process_overlay(target)
        }
    }
}
