use iced::widget::{button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length};

use crate::libraries::backend::unified::checks::{effective_buttons, UnifiedItemStatus};
use crate::libraries::config::settings::{
    BarDisplay, ReadoutSeverity, ReadoutTrigger, ShellSettings, UnifiedCheck, UnifiedEventRule,
    UnifiedItem,
};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::{bordered_box, close_button, solid_btn, TextExt};
use crate::overlays::editor_shell::{self, DraftButton};

pub const UNIFIED_NAME_ID: &str = "unified_module_name";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftEventRule {
    pub trigger: ReadoutTrigger,
    pub condition: String,
    pub readout: String,
    pub severity: ReadoutSeverity,
}

#[derive(Debug, Clone)]
pub enum UnifiedEditorMessage {
    SelectItem(usize),
    NewItem,
    NameChanged(String),
    CheckCmdChanged(String),
    CycleBarDisplay,
    AddButton,
    RemoveButton(usize),
    ButtonLabelChanged(usize, String),
    ButtonCmdChanged(usize, String),
    ButtonElseChanged(usize, String),
    AddEventRule,
    RemoveEventRule(usize),
    CycleRuleTrigger(usize),
    RuleConditionChanged(usize, String),
    RuleReadoutChanged(usize, String),
    CycleRuleSeverity(usize),
    SaveItem,
    DeleteItem(usize),
    MoveUp(usize),
    MoveDown(usize),
    TestCurrent,
    TestResult(Option<UnifiedItemStatus>),
    Refocus,
    Dismiss,
}

pub struct UnifiedEditorOverlay {
    pub editing_idx: Option<usize>,
    pub draft_name: String,
    pub draft_check_cmd: String,
    pub draft_bar_display: BarDisplay,
    pub draft_buttons: Vec<DraftButton>,
    pub draft_event_rules: Vec<DraftEventRule>,
    pub error: Option<String>,
    pub status: Option<String>,
    pub test_result: Option<UnifiedItemStatus>,
}

impl Default for UnifiedEditorOverlay {
    fn default() -> Self {
        Self::empty()
    }
}

impl UnifiedEditorOverlay {
    pub fn empty() -> Self {
        Self {
            editing_idx: None,
            draft_name: String::new(),
            draft_check_cmd: String::new(),
            draft_bar_display: BarDisplay::WhenOk,
            draft_buttons: Vec::new(),
            draft_event_rules: Vec::new(),
            error: None,
            status: None,
            test_result: None,
        }
    }

    pub fn new(settings: &ShellSettings) -> Self {
        let mut ov = Self::empty();
        if !settings.modules.unified_items.is_empty() {
            ov.load_item(0, &settings.modules.unified_items[0]);
        }
        ov
    }

    pub fn check_to_command(check: &UnifiedCheck) -> String {
        match check {
            UnifiedCheck::Command { command } => command.clone(),
            UnifiedCheck::Process { name } => format!("pgrep -x '{}' >/dev/null", name),
            UnifiedCheck::PortOpen { port } => format!("ss -tln | grep -q ':{} '", port),
            UnifiedCheck::SystemdActive { unit } => {
                format!("systemctl is-active --quiet '{}'", unit)
            }
            UnifiedCheck::SystemdInactive { unit } => {
                format!("! systemctl is-active --quiet '{}'", unit)
            }
            UnifiedCheck::File { path } => format!("test -f '{}'", path),
            UnifiedCheck::Directory { path } => format!("test -d '{}'", path),
            UnifiedCheck::Mounted { path } => format!(
                "grep -qs ' {} ' /proc/mounts && echo Mounted || {{ echo Unmounted; exit 1; }}",
                path.trim().trim_end_matches('/')
            ),
        }
    }

    fn load_item(&mut self, idx: usize, item: &UnifiedItem) {
        self.editing_idx = Some(idx);
        self.draft_name = item.name.clone();
        self.draft_check_cmd = Self::check_to_command(&item.check);
        self.draft_bar_display = item.bar_display;
        self.draft_buttons = effective_buttons(item)
            .into_iter()
            .map(|b| DraftButton::new(b.label, b.command, b.else_command))
            .collect();
        self.draft_event_rules = item
            .event_rules
            .iter()
            .map(|r| DraftEventRule {
                trigger: r.trigger,
                condition: r.condition.clone(),
                readout: r.readout.clone(),
                severity: r.severity,
            })
            .collect();
        self.error = None;
        self.status = None;
        self.test_result = None;
    }

    fn clear_draft(&mut self) {
        self.editing_idx = None;
        self.draft_name.clear();
        self.draft_check_cmd.clear();
        self.draft_bar_display = BarDisplay::WhenOk;
        self.draft_buttons.clear();
        self.draft_event_rules.clear();
        self.error = None;
        self.status = None;
        self.test_result = None;
    }

    pub fn build_item_from_draft(&self) -> Result<UnifiedItem, String> {
        let name = self.draft_name.trim().to_string();
        if name.is_empty() {
            return Err("Module name cannot be empty".into());
        }
        let check_cmd = self.draft_check_cmd.trim().to_string();
        if check_cmd.is_empty()
            && self.draft_buttons.is_empty()
            && self.draft_event_rules.is_empty()
        {
            return Err("Enter a check command or add at least one button".into());
        }

        let check = UnifiedCheck::Command {
            command: if check_cmd.is_empty() {
                "true".to_string()
            } else {
                check_cmd
            },
        };

        let buttons = editor_shell::draft_buttons_to_unified(
            &self.draft_buttons,
            "Cmd / If ●",
            "Else / If ○",
        )?;

        let mut event_rules = Vec::with_capacity(self.draft_event_rules.len());
        for (i, dr) in self.draft_event_rules.iter().enumerate() {
            let cond = dr.condition.trim().to_string();
            let readout = dr.readout.trim().to_string();
            if matches!(
                dr.trigger,
                ReadoutTrigger::Command | ReadoutTrigger::OutputContains
            ) && cond.is_empty()
            {
                return Err(format!(
                    "Event rule {}: condition/pattern cannot be empty for this trigger",
                    i + 1
                ));
            }
            if readout.is_empty() {
                return Err(format!(
                    "Event rule {}: readout text cannot be empty",
                    i + 1
                ));
            }
            event_rules.push(UnifiedEventRule {
                trigger: dr.trigger,
                condition: cond,
                readout,
                severity: dr.severity,
            });
        }

        Ok(UnifiedItem {
            name,
            check,
            toggle: None,
            toggle_label: None,
            open_cmd: None,
            buttons,
            bar_display: self.draft_bar_display,
            event_rules,
        })
    }

    pub fn update(&mut self, message: UnifiedEditorMessage, settings: &mut ShellSettings) {
        match message {
            UnifiedEditorMessage::SelectItem(idx) => {
                if let Some(item) = settings.modules.unified_items.get(idx).cloned() {
                    self.load_item(idx, &item);
                }
            }
            UnifiedEditorMessage::NewItem => {
                self.clear_draft();
            }
            UnifiedEditorMessage::NameChanged(s) => {
                self.draft_name = s;
                self.error = None;
            }
            UnifiedEditorMessage::CycleBarDisplay => {
                self.draft_bar_display = match self.draft_bar_display {
                    BarDisplay::WhenOk => BarDisplay::Always,
                    BarDisplay::Always => BarDisplay::Off,
                    BarDisplay::Off => BarDisplay::WhenOk,
                };
                self.error = None;
            }
            UnifiedEditorMessage::CheckCmdChanged(s) => {
                self.draft_check_cmd = s;
                self.error = None;
                self.test_result = None;
            }
            UnifiedEditorMessage::AddButton => {
                self.draft_buttons.push(DraftButton::default());
                self.error = None;
            }
            UnifiedEditorMessage::RemoveButton(b_idx) => {
                if b_idx < self.draft_buttons.len() {
                    self.draft_buttons.remove(b_idx);
                    self.error = None;
                }
            }
            UnifiedEditorMessage::ButtonLabelChanged(b_idx, s) => {
                if let Some(b) = self.draft_buttons.get_mut(b_idx) {
                    b.label = s;
                    self.error = None;
                }
            }
            UnifiedEditorMessage::ButtonCmdChanged(b_idx, s) => {
                if let Some(b) = self.draft_buttons.get_mut(b_idx) {
                    b.command = s;
                    self.error = None;
                }
            }
            UnifiedEditorMessage::ButtonElseChanged(b_idx, s) => {
                if let Some(b) = self.draft_buttons.get_mut(b_idx) {
                    b.else_command = s;
                    self.error = None;
                }
            }
            UnifiedEditorMessage::AddEventRule => {
                self.draft_event_rules.push(DraftEventRule::default());
                self.error = None;
            }
            UnifiedEditorMessage::RemoveEventRule(r_idx) => {
                if r_idx < self.draft_event_rules.len() {
                    self.draft_event_rules.remove(r_idx);
                    self.error = None;
                }
            }
            UnifiedEditorMessage::CycleRuleTrigger(r_idx) => {
                if let Some(r) = self.draft_event_rules.get_mut(r_idx) {
                    r.trigger = match r.trigger {
                        ReadoutTrigger::Command => ReadoutTrigger::WhenOk,
                        ReadoutTrigger::WhenOk => ReadoutTrigger::WhenFail,
                        ReadoutTrigger::WhenFail => ReadoutTrigger::OutputContains,
                        ReadoutTrigger::OutputContains => ReadoutTrigger::Command,
                    };
                    self.error = None;
                }
            }
            UnifiedEditorMessage::RuleConditionChanged(r_idx, s) => {
                if let Some(r) = self.draft_event_rules.get_mut(r_idx) {
                    r.condition = s;
                    self.error = None;
                }
            }
            UnifiedEditorMessage::RuleReadoutChanged(r_idx, s) => {
                if let Some(r) = self.draft_event_rules.get_mut(r_idx) {
                    r.readout = s;
                    self.error = None;
                }
            }
            UnifiedEditorMessage::CycleRuleSeverity(r_idx) => {
                if let Some(r) = self.draft_event_rules.get_mut(r_idx) {
                    r.severity = match r.severity {
                        ReadoutSeverity::Success => ReadoutSeverity::Warning,
                        ReadoutSeverity::Warning => ReadoutSeverity::Danger,
                        ReadoutSeverity::Danger => ReadoutSeverity::Normal,
                        ReadoutSeverity::Normal => ReadoutSeverity::Success,
                    };
                    self.error = None;
                }
            }
            UnifiedEditorMessage::SaveItem => match self.build_item_from_draft() {
                Ok(item) => {
                    if let Some(idx) = self
                        .editing_idx
                        .filter(|&i| i < settings.modules.unified_items.len())
                    {
                        settings.modules.unified_items[idx] = item.clone();
                        self.status = Some(format!("Saved \"{}\"", item.name));
                    } else {
                        settings.modules.unified_items.push(item.clone());
                        self.editing_idx = Some(settings.modules.unified_items.len() - 1);
                        self.status = Some(format!("Added \"{}\"", item.name));
                    }
                    self.error = None;
                    let _ = settings.save();
                }
                Err(e) => {
                    self.error = Some(e);
                    self.status = None;
                }
            },
            UnifiedEditorMessage::DeleteItem(idx) => {
                if idx < settings.modules.unified_items.len() {
                    let removed = settings.modules.unified_items.remove(idx);
                    let _ = settings.save();
                    if editor_shell::after_remove(&mut self.editing_idx, idx) {
                        self.clear_draft();
                    }
                    self.status = Some(format!("Removed \"{}\"", removed.name));
                    self.error = None;
                    self.test_result = None;
                }
            }
            UnifiedEditorMessage::MoveUp(idx) => {
                if editor_shell::move_item(
                    &mut settings.modules.unified_items,
                    &mut self.editing_idx,
                    idx,
                    true,
                ) {
                    let _ = settings.save();
                }
            }
            UnifiedEditorMessage::MoveDown(idx) => {
                if editor_shell::move_item(
                    &mut settings.modules.unified_items,
                    &mut self.editing_idx,
                    idx,
                    false,
                ) {
                    let _ = settings.save();
                }
            }
            UnifiedEditorMessage::TestResult(res) => {
                self.test_result = res;
            }
            UnifiedEditorMessage::TestCurrent
            | UnifiedEditorMessage::Refocus
            | UnifiedEditorMessage::Dismiss => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, UnifiedEditorMessage> {
        use UnifiedEditorMessage as Msg;

        let l = editor_shell::EditorLayout::new(settings, theme, "unified", 1080, 740);
        let scale = l.scale;

        let header =
            editor_shell::header("⚙ UNIFIED READOUT MODULES", Msg::NewItem, Msg::Dismiss, &l);

        let rows: Vec<editor_shell::DraftRow<'a, Msg>> = settings
            .modules
            .unified_items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let check_preview: String = Self::check_to_command(&item.check)
                    .chars()
                    .take(40)
                    .collect();
                let mut info_col = column![
                    text(&item.name).size(l.fs_sm).bold().color(l.text),
                    text(check_preview)
                        .size(l.fs_xs)
                        .font(iced::Font::MONOSPACE)
                        .color(l.muted),
                ]
                .spacing(2.0 * scale)
                .width(Length::Fill);
                let btns = effective_buttons(item);
                if !btns.is_empty() {
                    let labels: Vec<String> =
                        btns.iter().map(|b| format!("[{}]", b.label)).collect();
                    info_col = info_col.push(
                        text(labels.join(" "))
                            .size(l.fs_xs)
                            .font(iced::Font::MONOSPACE)
                            .color(l.success),
                    );
                }
                editor_shell::DraftRow {
                    info: info_col.into(),
                    selected: self.editing_idx == Some(idx),
                    select: Msg::SelectItem(idx),
                    up: Msg::MoveUp(idx),
                    down: Msg::MoveDown(idx),
                    delete: Msg::DeleteItem(idx),
                }
            })
            .collect();
        let left = editor_shell::draft_list(
            format!("MODULES ({})", settings.modules.unified_items.len()),
            "No custom modules yet.\nFill in the boxes on the right and click + Add.",
            rows,
            &l,
        );

        let mode_label = match self.editing_idx {
            Some(idx) => settings
                .modules
                .unified_items
                .get(idx)
                .map(|it| format!("EDITING: {}", it.name.to_uppercase()))
                .unwrap_or_else(|| "EDITING MODULE".into()),
            None => "ADD MODULE".to_string(),
        };
        let bar_lbl = match self.draft_bar_display {
            BarDisplay::WhenOk => "Bar: When ●",
            BarDisplay::Always => "Bar: Always",
            BarDisplay::Off => "Bar: Off",
        };
        let chip = |label, msg, col, border| editor_shell::chip(label, msg, col, border, &l);

        let mut form_col = column![
            row![
                text(mode_label).size(l.fs_sm).bold().color(l.success),
                iced::widget::space::horizontal(),
                chip(bar_lbl, Msg::CycleBarDisplay, l.text, l.border),
            ]
            .align_y(Alignment::Center),
            text("Name:").size(l.fs_xs).color(l.muted),
            text_input("e.g. Borg Backup", &self.draft_name)
                .id(UNIFIED_NAME_ID)
                .on_input(Msg::NameChanged)
                .on_submit(Msg::SaveItem)
                .padding(8.0 * scale)
                .size(l.fs_sm),
            text("Check Command (exit 0 = ●, non-zero = ○; stdout = status label):")
                .size(l.fs_xs)
                .color(l.muted),
            text_input(
                "mountpoint -q /tmp/borg-mount && echo Mounted || { echo Unmounted; exit 1; }",
                &self.draft_check_cmd,
            )
            .on_input(Msg::CheckCmdChanged)
            .on_submit(Msg::SaveItem)
            .font(iced::Font::MONOSPACE)
            .padding(8.0 * scale)
            .size(l.fs_sm),
            row![
                text(format!("BUTTONS ({})", self.draft_buttons.len()))
                    .size(l.fs_xs)
                    .bold()
                    .color(l.success),
                iced::widget::space::horizontal(),
                chip("+ Add Button", Msg::AddButton, l.success, l.success),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8.0 * scale);

        if self.draft_buttons.is_empty() {
            form_col = form_col.push(
                text("No buttons yet — click '+ Add Button' for Mount/Umount, Open Folder, Reload, etc.")
                    .size(l.fs_xs)
                    .color(l.muted),
            );
        } else {
            for (b_idx, db) in self.draft_buttons.iter().enumerate() {
                let btn_card = container(
                    column![
                        row![
                            text(format!("Button {} Label:", b_idx + 1))
                                .size(l.fs_xs)
                                .color(l.muted),
                            text_input("e.g. Umount|Mount, Open Folder, Reload", &db.label)
                                .on_input(move |s| Msg::ButtonLabelChanged(b_idx, s))
                                .on_submit(Msg::SaveItem)
                                .padding(6.0 * scale)
                                .size(l.fs_xs)
                                .width(Length::Fill),
                            close_button(
                                Msg::RemoveButton(b_idx),
                                l.fs_xs,
                                [4.0 * scale, 8.0 * scale],
                                l.danger,
                            ),
                        ]
                        .spacing(8.0 * scale)
                        .align_y(Alignment::Center),
                        editor_shell::monospace_row(
                            "Cmd / If ●:",
                            "command or /path (leave blank for Reload)",
                            &db.command,
                            move |s| Msg::ButtonCmdChanged(b_idx, s),
                            Some(Msg::SaveItem),
                            84.0,
                            &l,
                        ),
                        editor_shell::monospace_row(
                            "Else / If ○:",
                            "optional branch when check fails (blank = always run Cmd)",
                            &db.else_command,
                            move |s| Msg::ButtonElseChanged(b_idx, s),
                            Some(Msg::SaveItem),
                            84.0,
                            &l,
                        ),
                    ]
                    .spacing(6.0 * scale),
                )
                .padding(10.0 * scale)
                .width(Length::Fill)
                .style(bordered_box(l.bg, l.border, 1.0, 6.0));
                form_col = form_col.push(btn_card);
            }
        }

        form_col = form_col.push(
            row![
                text(format!(
                    "BAR EVENT READOUTS ({})",
                    self.draft_event_rules.len()
                ))
                .size(l.fs_xs)
                .bold()
                .color(l.success),
                iced::widget::space::horizontal(),
                chip(
                    "+ Add Event Readout",
                    Msg::AddEventRule,
                    l.success,
                    l.success
                ),
            ]
            .align_y(Alignment::Center),
        );

        if self.draft_event_rules.is_empty() {
            form_col = form_col.push(
                text("Optional: add custom bar text for events (e.g. pgrep -x borg -> \"Borg: Backing Up\")")
                    .size(l.fs_xs)
                    .color(l.muted),
            );
        } else {
            for (r_idx, dr) in self.draft_event_rules.iter().enumerate() {
                let trig_lbl = match dr.trigger {
                    ReadoutTrigger::Command => "Trigger: Command",
                    ReadoutTrigger::WhenOk => "Trigger: When ●",
                    ReadoutTrigger::WhenFail => "Trigger: When ○",
                    ReadoutTrigger::OutputContains => "Trigger: Output",
                };
                let (sev_lbl, sev_col) = match dr.severity {
                    ReadoutSeverity::Success => ("Color: Success", l.success),
                    ReadoutSeverity::Warning => ("Color: Warning", l.warning),
                    ReadoutSeverity::Danger => ("Color: Danger", l.danger),
                    ReadoutSeverity::Normal => ("Color: Normal", l.text),
                };
                let cond_placeholder = match dr.trigger {
                    ReadoutTrigger::Command => {
                        "shell cmd (exit 0 = match, e.g. pgrep -x borg >/dev/null)"
                    }
                    ReadoutTrigger::OutputContains => "substring to match in check output",
                    ReadoutTrigger::WhenOk | ReadoutTrigger::WhenFail => {
                        "optional output substring filter (leave blank for always)"
                    }
                };
                let rule_card = container(
                    column![
                        row![
                            button(text(trig_lbl).size(l.fs_xs).bold().color(l.text))
                                .on_press(Msg::CycleRuleTrigger(r_idx))
                                .padding([4.0 * scale, 8.0 * scale])
                                .style(solid_btn(l.surf, l.border, 1.0, 4.0)),
                            button(text(sev_lbl).size(l.fs_xs).bold().color(sev_col))
                                .on_press(Msg::CycleRuleSeverity(r_idx))
                                .padding([4.0 * scale, 8.0 * scale])
                                .style(solid_btn(l.surf, sev_col, 1.0, 4.0)),
                            iced::widget::space::horizontal(),
                            close_button(
                                Msg::RemoveEventRule(r_idx),
                                l.fs_xs,
                                [4.0 * scale, 8.0 * scale],
                                l.danger,
                            ),
                        ]
                        .spacing(8.0 * scale)
                        .align_y(Alignment::Center),
                        editor_shell::field_row(
                            "Match:",
                            text_input(cond_placeholder, &dr.condition)
                                .on_input(move |s| Msg::RuleConditionChanged(r_idx, s))
                                .on_submit(Msg::SaveItem)
                                .font(iced::Font::MONOSPACE)
                                .padding(6.0 * scale)
                                .size(l.fs_xs)
                                .width(Length::Fill)
                                .into(),
                            64.0,
                            &l,
                        ),
                        editor_shell::field_row(
                            "Readout:",
                            text_input("e.g. Borg: Running  or  {name}: {output}", &dr.readout)
                                .on_input(move |s| Msg::RuleReadoutChanged(r_idx, s))
                                .on_submit(Msg::SaveItem)
                                .padding(6.0 * scale)
                                .size(l.fs_xs)
                                .width(Length::Fill)
                                .into(),
                            64.0,
                            &l,
                        ),
                    ]
                    .spacing(6.0 * scale),
                )
                .padding(10.0 * scale)
                .width(Length::Fill)
                .style(bordered_box(l.bg, l.border, 1.0, 6.0));
                form_col = form_col.push(rule_card);
            }
        }

        if let Some(ref res) = self.test_result {
            let (dot, col, txt) = if res.is_ok {
                let msg = if res.message.is_empty() {
                    "Passed (exit 0)".to_string()
                } else {
                    format!("Passed ({})", res.message)
                };
                ("●", l.success, msg)
            } else {
                let msg = if res.message.is_empty() {
                    "Failed (non-zero exit)".to_string()
                } else {
                    format!("Failed ({})", res.message)
                };
                ("○", l.danger, msg)
            };
            form_col = form_col.push(
                row![
                    text(dot).size(l.fs_sm).color(col),
                    text(txt).size(l.fs_xs).color(col),
                ]
                .spacing(6.0 * scale)
                .align_y(Alignment::Center),
            );
            if let Some((ref bar_txt, sev)) = res.bar_readout {
                let bcol = match sev {
                    ReadoutSeverity::Danger => l.danger,
                    ReadoutSeverity::Warning => l.warning,
                    ReadoutSeverity::Success => l.success,
                    ReadoutSeverity::Normal => l.text,
                };
                form_col = form_col.push(
                    text(format!("Bar Readout Preview: {}", bar_txt))
                        .size(l.fs_xs)
                        .bold()
                        .color(bcol),
                );
            }
        }

        if let Some(line) = editor_shell::status(self.error.as_deref(), self.status.as_deref(), &l)
        {
            form_col = form_col.push(line);
        }

        let save_label = if self.editing_idx.is_some() {
            "✓ Save"
        } else {
            "+ Add"
        };
        let mut extras: Vec<Element<'a, Msg>> = Vec::new();
        if let Some(idx) = self.editing_idx {
            extras.push(
                button(text("✕ Remove").size(l.fs_sm).bold().color(l.danger))
                    .on_press(Msg::DeleteItem(idx))
                    .padding([6.0 * scale, 12.0 * scale])
                    .style(solid_btn(l.bg, l.danger, 1.0, 4.0))
                    .into(),
            );
        }
        form_col = form_col.push(editor_shell::action_row(
            "▶ Test Check",
            Msg::TestCurrent,
            extras,
            save_label,
            Msg::SaveItem,
            &l,
        ));

        editor_shell::card(
            header,
            left,
            editor_shell::form_pane(form_col, &l),
            "Use On|Off in Label + Else / If ○ for branched buttons  •  Blank Cmd = Reload  •  Enter saves",
            &l,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libraries::ipc::OverlayTarget;

    #[test]
    fn overlay_target_parses_unified() {
        assert_eq!(
            OverlayTarget::from_str("unified"),
            Some(OverlayTarget::Unified)
        );
        assert_eq!(OverlayTarget::Unified.as_arg(), "unified");
    }

    #[test]
    fn multi_button_with_branches_saves_and_reloads() {
        let mut settings = ShellSettings::default();
        let mut ov = UnifiedEditorOverlay::empty();

        ov.update(
            UnifiedEditorMessage::NameChanged("Borg".into()),
            &mut settings,
        );
        ov.update(
            UnifiedEditorMessage::CheckCmdChanged("mountpoint -q /tmp/borg-mount".into()),
            &mut settings,
        );
        // Button 0: branched mount/unmount
        ov.update(UnifiedEditorMessage::AddButton, &mut settings);
        ov.update(
            UnifiedEditorMessage::ButtonLabelChanged(0, "Umount|Mount".into()),
            &mut settings,
        );
        ov.update(
            UnifiedEditorMessage::ButtonCmdChanged(0, "sudo umount /tmp/borg-mount".into()),
            &mut settings,
        );
        ov.update(
            UnifiedEditorMessage::ButtonElseChanged(0, "sudo borg-mount".into()),
            &mut settings,
        );
        // Button 1: open folder
        ov.update(UnifiedEditorMessage::AddButton, &mut settings);
        ov.update(
            UnifiedEditorMessage::ButtonLabelChanged(1, "Open Folder".into()),
            &mut settings,
        );
        ov.update(
            UnifiedEditorMessage::ButtonCmdChanged(1, "/tmp/borg-mount".into()),
            &mut settings,
        );
        // Button 2: reload (empty command)
        ov.update(UnifiedEditorMessage::AddButton, &mut settings);
        ov.update(
            UnifiedEditorMessage::ButtonLabelChanged(2, "Reload".into()),
            &mut settings,
        );

        ov.update(UnifiedEditorMessage::SaveItem, &mut settings);
        assert!(ov.error.is_none());
        assert_eq!(settings.modules.unified_items.len(), 1);
        assert_eq!(settings.modules.unified_items[0].buttons.len(), 3);
        assert_eq!(
            settings.modules.unified_items[0].buttons[0]
                .else_command
                .as_deref(),
            Some("sudo borg-mount")
        );

        let reloaded = UnifiedEditorOverlay::new(&settings);
        assert_eq!(reloaded.draft_buttons.len(), 3);
        assert_eq!(reloaded.draft_buttons[2].label, "Reload");
    }

    #[test]
    fn validation_rejects_empty_button_label_or_else_without_cmd() {
        let mut settings = ShellSettings::default();
        let mut ov = UnifiedEditorOverlay::empty();

        ov.update(
            UnifiedEditorMessage::NameChanged("Test".into()),
            &mut settings,
        );
        ov.update(UnifiedEditorMessage::AddButton, &mut settings);
        ov.update(UnifiedEditorMessage::SaveItem, &mut settings);
        assert!(ov.error.is_some());

        ov.update(
            UnifiedEditorMessage::ButtonLabelChanged(0, "Act".into()),
            &mut settings,
        );
        ov.update(
            UnifiedEditorMessage::ButtonElseChanged(0, "echo fallback".into()),
            &mut settings,
        );
        ov.update(UnifiedEditorMessage::SaveItem, &mut settings);
        assert!(ov.error.is_some());

        ov.update(UnifiedEditorMessage::RemoveButton(0), &mut settings);
        ov.update(
            UnifiedEditorMessage::CheckCmdChanged("true".into()),
            &mut settings,
        );
        ov.update(UnifiedEditorMessage::SaveItem, &mut settings);
        assert!(ov.error.is_none());
    }

    #[test]
    fn event_rule_saves_and_reloads() {
        let mut settings = ShellSettings::default();
        let mut ov = UnifiedEditorOverlay::empty();

        ov.update(
            UnifiedEditorMessage::NameChanged("Borg".into()),
            &mut settings,
        );
        ov.update(UnifiedEditorMessage::AddEventRule, &mut settings);
        ov.update(
            UnifiedEditorMessage::RuleConditionChanged(0, "pgrep -x borg >/dev/null".into()),
            &mut settings,
        );
        ov.update(
            UnifiedEditorMessage::RuleReadoutChanged(0, "Borg: Backing Up".into()),
            &mut settings,
        );
        ov.update(UnifiedEditorMessage::CycleRuleSeverity(0), &mut settings);
        ov.update(UnifiedEditorMessage::SaveItem, &mut settings);

        assert!(ov.error.is_none());
        assert_eq!(settings.modules.unified_items.len(), 1);
        assert_eq!(settings.modules.unified_items[0].event_rules.len(), 1);
        assert_eq!(
            settings.modules.unified_items[0].event_rules[0].readout,
            "Borg: Backing Up"
        );
        assert_eq!(
            settings.modules.unified_items[0].event_rules[0].severity,
            ReadoutSeverity::Warning
        );

        let reloaded = UnifiedEditorOverlay::new(&settings);
        assert_eq!(reloaded.draft_event_rules.len(), 1);
    }
}
