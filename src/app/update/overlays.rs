//! Small overlay handlers, extracted from `app/update.rs`.
//!
//! These overlays are individually small (~10-40 lines each); grouping them
//! in one file keeps `app/update/` from becoming 10 nearly-empty files.
//! Larger overlays (music, notifications, reminders, email, lockscreen,
//! clipboard, settings) have their own files.

#![allow(clippy::collapsible_match)]

use super::*;

async fn copy_pass_key(key: String) {
    let clean = key.trim();
    if clean.is_empty() {
        return;
    }
    let _ = tokio::process::Command::new("pass")
        .args(["-c", clean])
        .status()
        .await;
    let _ = tokio::process::Command::new("notify-send")
        .args(["-a", "Password Store", "Credential Copied", clean])
        .spawn();
}

async fn execute_power_action(action: PowerAction) {
    use tokio::process::Command as TokioCommand;
    match action {
        PowerAction::Lock => {
            // Triggers session lockscreen
        }
        PowerAction::Sleep => {
            let _ = TokioCommand::new("systemctl").arg("suspend").status().await;
        }
        PowerAction::Reboot => {
            let _ = TokioCommand::new("systemctl").arg("reboot").status().await;
        }
        PowerAction::Shutdown => {
            let _ = TokioCommand::new("systemctl").arg("poweroff").status().await;
        }
        PowerAction::Logout => {
            if std::env::var("HYPRLAND_INSTANCE_SIGNATURE").is_ok() {
                let _ = TokioCommand::new("hyprctl")
                    .args(["dispatch", "exit"])
                    .status()
                    .await;
            } else if std::env::var("SWAYSOCK").is_ok() {
                let _ = TokioCommand::new("swaymsg").arg("exit").status().await;
            } else {
                let _ = TokioCommand::new("loginctl")
                    .args(["terminate-session", "self"])
                    .status()
                    .await;
            }
        }
    }
}

impl MoonBeautyShellApp {
    pub(crate) fn handle_calc(&mut self, msg: CalcMessage) -> Command<Message> {
        match msg {
            CalcMessage::Dismiss => return self.close_or_exit(),
            CalcMessage::Refocus => {
                return iced::widget::operation::focus(moonbeauty::overlays::calc::CALC_INPUT_ID)
                    .map(Message::Calc);
            }
            CalcMessage::CopyResult(val) => {
                return self.run_and_close_or_exit(async move {
                    CalculatorOverlay::copy_to_clipboard(&val).await;
                });
            }
            _ => self.calc.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_notes(&mut self, msg: NotesMessage) -> Command<Message> {
        match msg {
            NotesMessage::Dismiss => return self.close_or_exit(),
            NotesMessage::Refocus => {
                return iced::widget::operation::focus(moonbeauty::overlays::notes::NOTES_INPUT_ID)
                    .map(Message::Notes);
            }
            NotesMessage::CopyNote(content) => {
                return Command::perform(
                    async move {
                        let _ = tokio::process::Command::new("wl-copy")
                            .arg(&content)
                            .status()
                            .await;
                        let _ = tokio::process::Command::new("notify-send")
                            .args(["-a", "Notes", "Note Copied", &content])
                            .spawn();
                    },
                    |_| Message::Noop,
                );
            }
            _ => self.notes.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_todo(&mut self, msg: TodoMessage) -> Command<Message> {
        match msg {
            TodoMessage::Dismiss => return self.close_or_exit(),
            TodoMessage::Refocus => {
                return iced::widget::operation::focus(moonbeauty::overlays::todo::TODO_INPUT_ID)
                    .map(Message::Todo);
            }
            TodoMessage::EditSelected | TodoMessage::EditTask(_) => {
                self.todo.update(msg);
                // Refocus the input so the user can type immediately
                // after clicking ✎ or pressing F2.
                return iced::widget::operation::focus(moonbeauty::overlays::todo::TODO_INPUT_ID)
                    .map(Message::Todo);
            }
            TodoMessage::TaskSelectPrev | TodoMessage::TaskSelectNext => {
                self.todo.update(msg);
                if let Some(sel_id) = self.todo.selected_task_id {
                    // Scroll to selected task using row height of ~40px.
                    let visible = self.todo.visible_task_ids();
                    let idx = visible.iter().position(|v| *v == sel_id).unwrap_or(0);
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("todo_list"),
                        iced::widget::operation::AbsoluteOffset {
                            x: 0.0,
                            y: (idx as f32 * 40.0 - 100.0).max(0.0),
                        },
                    );
                }
            }
            _ => self.todo.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_dict(&mut self, msg: DictMessage) -> Command<Message> {
        match msg {
            DictMessage::Dismiss => return self.close_or_exit(),
            DictMessage::Refocus => {
                return iced::widget::operation::focus(
                    moonbeauty::overlays::dictionary::DICT_SEARCH_ID,
                )
                .map(Message::Dict);
            }
            DictMessage::SearchWord => {
                let w = self.dict.word_query.clone();
                // Check cache first
                if let Some(cached) = self.dict.cache.get(&w.to_lowercase()).cloned() {
                    self.dict.update(DictMessage::DefinitionsLoaded(w, cached));
                    return Command::none();
                }
                return Command::perform(
                    async move { (w.clone(), DictionaryOverlay::lookup_word(&w).await) },
                    |(w, defs)| Message::Dict(DictMessage::DefinitionsLoaded(w, defs)),
                );
            }
            DictMessage::CopyDefinition(def) => {
                return self.run_and_close_or_exit(async move {
                    let _ = tokio::process::Command::new("wl-copy")
                        .arg(&def)
                        .status()
                        .await;
                });
            }
            _ => self.dict.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_unicode(&mut self, msg: UnicodeMessage) -> Command<Message> {
        match msg {
            UnicodeMessage::Dismiss => return self.close_or_exit(),
            UnicodeMessage::Refocus => {
                return iced::widget::operation::focus(
                    moonbeauty::overlays::unicode::UNICODE_INPUT_ID,
                )
                .map(Message::Unicode);
            }
            UnicodeMessage::CopySymbol(sym) => {
                return self.run_and_close_or_exit(UnicodeOverlay::copy(sym));
            }
            UnicodeMessage::SelectNext
            | UnicodeMessage::SelectPrev
            | UnicodeMessage::SelectNextRow
            | UnicodeMessage::SelectPrevRow => {
                self.unicode.update(msg);
                // Auto-scroll to selected item. Grid is 5 columns,
                // item height = 66 + 8 gap = 74. Scroll so selected
                // is roughly centered vertically.
                if let Some(idx) = self.unicode.selected_idx {
                    let row = idx / 5;
                    let y = (row as f32) * 74.0 - 200.0;
                    return iced::widget::operation::scroll_to(
                        iced::widget::Id::new("unicode_grid"),
                        iced::widget::operation::AbsoluteOffset {
                            x: 0.0,
                            y: y.max(0.0),
                        },
                    );
                }
            }
            UnicodeMessage::CopySelected => {
                if let Some(sym) = self.unicode.selected_symbol() {
                    return self.handle_unicode(UnicodeMessage::CopySymbol(sym));
                }
            }
            _ => self.unicode.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_web(&mut self, msg: WebSearchMessage) -> Command<Message> {
        match msg {
            WebSearchMessage::Dismiss => return self.close_or_exit(),
            WebSearchMessage::ExecuteSearch => {
                if let Some(url) = WebSearchOverlay::build_url(&self.web.query) {
                    return self.run_and_close_or_exit(async move {
                        WebSearchOverlay::launch_browser(&url).await;
                    });
                }
            }
            _ => self.web.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_power(&mut self, msg: PowerMessage) -> Command<Message> {
        match msg {
            PowerMessage::Dismiss => {
                let _ = self.power.update(PowerMessage::Dismiss);
                return self.close_or_exit();
            }
            _ => {
                if let Some(action) = self.power.update(msg) {
                    return self.run_and_close_or_exit(execute_power_action(action));
                }
            }
        }
        Command::none()
    }

    pub(crate) fn handle_amogus(&mut self, msg: AmogusMessage) -> Command<Message> {
        match msg {
            AmogusMessage::Dismiss => return self.close_or_exit(),
            AmogusMessage::TriggerScan => {
                self.amogus.update(AmogusMessage::TriggerScan);
                return Command::perform(AmogusOverlay::run_scan(), |cols| {
                    Message::Amogus(AmogusMessage::ScanFinished(cols))
                });
            }
            _ => self.amogus.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_rng(&mut self, msg: RngMessage) -> Command<Message> {
        match msg {
            RngMessage::Dismiss => return self.close_or_exit(),
            _ => self.rng.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_pass(&mut self, msg: PassMessage) -> Command<Message> {
        match msg {
            PassMessage::Dismiss => return self.close_or_exit(),
            PassMessage::Refocus => {
                return iced::widget::operation::focus(moonbeauty::overlays::pass::PASS_SEARCH_ID)
                    .map(Message::Pass);
            }
            PassMessage::CopyKey(k) => {
                return self.run_and_close_or_exit(copy_pass_key(k));
            }
            _ => self.pass.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_calendar(&mut self, msg: CalendarMessage) -> Command<Message> {
        match msg {
            CalendarMessage::Dismiss => return self.close_or_exit(),
            CalendarMessage::Refocus => {
                return iced::widget::operation::focus(
                    moonbeauty::overlays::calendar::CALENDAR_TITLE_ID,
                )
                .map(Message::Calendar);
            }
            CalendarMessage::SelectDay(_, _) => {
                self.calendar.update(msg);
                return iced::widget::operation::focus(
                    moonbeauty::overlays::calendar::CALENDAR_TITLE_ID,
                )
                .map(Message::Calendar);
            }
            _ => self.calendar.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_unified_editor(
        &mut self,
        msg: UnifiedEditorMessage,
    ) -> Command<Message> {
        match msg {
            UnifiedEditorMessage::Dismiss => {
                let _ = self.settings.save();
                return self.close_or_exit();
            }
            UnifiedEditorMessage::Refocus => {
                return iced::widget::operation::focus(
                    moonbeauty::overlays::unified_editor::UNIFIED_NAME_ID,
                )
                .map(Message::UnifiedEditor);
            }
            UnifiedEditorMessage::TestCurrent => match self.unified_editor.build_item_from_draft() {
                Ok(item) => {
                    self.unified_editor.error = None;
                    return Command::perform(
                        async move {
                            moonbeauty::libraries::backend::unified::checks::check_unified_items(
                                &[item],
                            )
                            .await
                            .into_iter()
                            .next()
                        },
                        |res| Message::UnifiedEditor(UnifiedEditorMessage::TestResult(res)),
                    );
                }
                Err(e) => {
                    self.unified_editor.error = Some(e);
                    self.unified_editor.test_result = None;
                }
            },
            UnifiedEditorMessage::SaveItem
            | UnifiedEditorMessage::DeleteItem(_)
            | UnifiedEditorMessage::MoveUp(_)
            | UnifiedEditorMessage::MoveDown(_) => {
                self.unified_editor.update(msg, &mut self.settings);
                if self.is_standalone {
                    tokio::spawn(async {
                        let _ = send_client_command(IpcCommand::ReloadSettings).await;
                    });
                }
            }
            UnifiedEditorMessage::NewItem => {
                self.unified_editor.update(msg, &mut self.settings);
                return iced::widget::operation::focus(
                    moonbeauty::overlays::unified_editor::UNIFIED_NAME_ID,
                )
                .map(Message::UnifiedEditor);
            }
            _ => self.unified_editor.update(msg, &mut self.settings),
        }
        Command::none()
    }

    pub(crate) fn handle_custom_overlay(&mut self, msg: CustomOverlayMessage) -> Command<Message> {
        match msg {
            CustomOverlayMessage::Dismiss => return self.close_in_process_overlay(),
            CustomOverlayMessage::Refocus => {
                return iced::widget::operation::focus(
                    moonbeauty::overlays::custom_overlay::CUSTOM_OVERLAY_INPUT_ID,
                )
                .map(Message::CustomOverlay);
            }
            CustomOverlayMessage::OpenEditor => {
                let id = self.custom_overlay.module_id.clone();
                let cmd = self.open_in_process_overlay(OverlayTarget::CustomEditor);
                self.custom_editor.select_by_id(&id, &self.settings);
                return cmd;
            }
            CustomOverlayMessage::Refresh => {
                self.custom_overlay.update(CustomOverlayMessage::Refresh);
                if let Some(def) = self.custom_overlay.def.clone() {
                    return Command::perform(
                        moonbeauty::libraries::backend::custom::load_custom_overlay_data(def),
                        |(body, items, err)| {
                            Message::CustomOverlay(CustomOverlayMessage::Loaded { body, items, err })
                        },
                    );
                }
            }
            CustomOverlayMessage::InputSubmit => {
                if let Some(cmd_str) = self
                    .custom_overlay
                    .def
                    .as_ref()
                    .and_then(|d| d.input_cmd.clone())
                {
                    let input = self.custom_overlay.input_text.clone();
                    return Command::perform(
                        async move {
                            moonbeauty::libraries::backend::custom::run_command_capture(
                                &cmd_str,
                                Some(&input),
                            )
                            .await
                        },
                        |res| Message::CustomOverlay(CustomOverlayMessage::InputDone(res)),
                    );
                }
            }
            CustomOverlayMessage::SelectListItem(idx) => {
                self.custom_overlay
                    .update(CustomOverlayMessage::SelectListItem(idx));
                return self.handle_custom_overlay(CustomOverlayMessage::ActivateSelected);
            }
            CustomOverlayMessage::ActivateSelected => {
                if let (Some(idx), Some(act_cmd)) = (
                    self.custom_overlay.selected_idx,
                    self.custom_overlay
                        .def
                        .as_ref()
                        .and_then(|d| d.list_action_cmd.clone()),
                ) {
                    if let Some(item) = self.custom_overlay.list_items.get(idx).cloned() {
                        return Command::perform(
                            async move {
                                moonbeauty::libraries::backend::custom::run_command_capture(
                                    &act_cmd,
                                    Some(&item),
                                )
                                .await
                            },
                            |res| Message::CustomOverlay(CustomOverlayMessage::ListActionDone(res)),
                        );
                    }
                }
            }
            CustomOverlayMessage::PressButton(btn_idx) => {
                if let Some(def) = self.custom_overlay.def.clone() {
                    if let Some(btn) = def.buttons.get(btn_idx).cloned() {
                        self.custom_overlay.active_btn = Some(btn_idx);
                        return Command::perform(
                            async move {
                                moonbeauty::libraries::backend::custom::trigger_custom_button(
                                    &def, &btn,
                                )
                                .await
                                .err()
                            },
                            |err| Message::CustomOverlay(CustomOverlayMessage::ButtonDone(err)),
                        );
                    }
                }
            }
            CustomOverlayMessage::ButtonDone(err) => {
                self.custom_overlay
                    .update(CustomOverlayMessage::ButtonDone(err));
                if let Some(def) = self.custom_overlay.def.clone() {
                    return Command::batch([
                        Command::done(Message::TickHardware),
                        Command::perform(
                            moonbeauty::libraries::backend::custom::load_custom_overlay_data(def),
                            |(body, items, err)| {
                                Message::CustomOverlay(CustomOverlayMessage::Loaded {
                                    body,
                                    items,
                                    err,
                                })
                            },
                        ),
                    ]);
                }
            }
            _ => self.custom_overlay.update(msg),
        }
        Command::none()
    }

    pub(crate) fn handle_custom_editor(&mut self, msg: CustomEditorMessage) -> Command<Message> {
        match msg {
            CustomEditorMessage::Dismiss => {
                let _ = self.settings.save();
                return self.close_in_process_overlay();
            }
            CustomEditorMessage::Refocus => {
                return iced::widget::operation::focus(
                    moonbeauty::overlays::custom_editor::CUSTOM_EDITOR_NAME_ID,
                )
                .map(Message::CustomEditor);
            }
            CustomEditorMessage::TestCurrent => {
                match self
                    .custom_editor
                    .build_item_from_draft(&self.settings.custom_modules)
                {
                    Ok(def) => {
                        self.custom_editor.error = None;
                        return Command::perform(
                            async move {
                                moonbeauty::libraries::backend::custom::run_poll_command(&def).await
                            },
                            |st| Message::CustomEditor(CustomEditorMessage::TestResult(st)),
                        );
                    }
                    Err(e) => self.custom_editor.error = Some(e),
                }
            }
            CustomEditorMessage::SaveItem
            | CustomEditorMessage::DeleteItem(_)
            | CustomEditorMessage::MoveUp(_)
            | CustomEditorMessage::MoveDown(_) => {
                self.custom_editor.update(msg, &mut self.settings);
                self.sync_active_custom_streams();
                return Command::done(Message::TickHardware);
            }
            CustomEditorMessage::NewItem => {
                self.custom_editor.update(msg, &mut self.settings);
                return iced::widget::operation::focus(
                    moonbeauty::overlays::custom_editor::CUSTOM_EDITOR_NAME_ID,
                )
                .map(Message::CustomEditor);
            }
            _ => self.custom_editor.update(msg, &mut self.settings),
        }
        Command::none()
    }
}
