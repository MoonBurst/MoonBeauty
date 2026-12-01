use iced::widget::{button, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length, Padding};

use crate::libraries::backend::unified::checks::{effective_buttons, UnifiedItemStatus};
use crate::libraries::config::settings::{
    BarDisplay, ReadoutSeverity, ReadoutTrigger, ShellSettings, UnifiedButton, UnifiedCheck,
    UnifiedEventRule, UnifiedItem,
};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{AngledHexGeometry, ShapeBox, ShapeType};
use crate::libraries::style::TextExt;

pub const UNIFIED_NAME_ID: &str = "unified_module_name";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftButton {
    pub label: String,
    pub command: String,
    pub else_command: String,
}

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
        if !settings.unified_items.is_empty() {
            ov.load_item(0, &settings.unified_items[0]);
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
            .map(|b| DraftButton {
                label: b.label,
                command: b.command,
                else_command: b.else_command.unwrap_or_default(),
            })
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

        let mut buttons = Vec::with_capacity(self.draft_buttons.len());
        for (i, db) in self.draft_buttons.iter().enumerate() {
            let lbl = db.label.trim().to_string();
            if lbl.is_empty() {
                return Err(format!("Button {} label cannot be empty", i + 1));
            }
            let cmd = db.command.trim().to_string();
            let else_cmd = db.else_command.trim().to_string();
            if cmd.is_empty() && !else_cmd.is_empty() {
                return Err(format!(
                    "Button {:?}: fill 'Cmd / If ●' before adding an 'Else / If ○' branch",
                    lbl
                ));
            }
            buttons.push(UnifiedButton {
                label: lbl,
                command: cmd,
                else_command: if else_cmd.is_empty() {
                    None
                } else {
                    Some(else_cmd)
                },
            });
        }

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
                return Err(format!("Event rule {}: readout text cannot be empty", i + 1));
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
                if let Some(item) = settings.unified_items.get(idx).cloned() {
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
                    if let Some(idx) = self.editing_idx.filter(|&i| i < settings.unified_items.len())
                    {
                        settings.unified_items[idx] = item.clone();
                        self.status = Some(format!("Saved \"{}\"", item.name));
                    } else {
                        settings.unified_items.push(item.clone());
                        self.editing_idx = Some(settings.unified_items.len() - 1);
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
                if idx < settings.unified_items.len() {
                    let removed = settings.unified_items.remove(idx);
                    let _ = settings.save();
                    match self.editing_idx {
                        Some(cur) if cur == idx => self.clear_draft(),
                        Some(cur) if cur > idx => self.editing_idx = Some(cur - 1),
                        _ => {}
                    }
                    self.status = Some(format!("Removed \"{}\"", removed.name));
                    self.error = None;
                    self.test_result = None;
                }
            }
            UnifiedEditorMessage::MoveUp(idx) => {
                if idx > 0 && idx < settings.unified_items.len() {
                    settings.unified_items.swap(idx, idx - 1);
                    if self.editing_idx == Some(idx) {
                        self.editing_idx = Some(idx - 1);
                    } else if self.editing_idx == Some(idx - 1) {
                        self.editing_idx = Some(idx);
                    }
                    let _ = settings.save();
                }
            }
            UnifiedEditorMessage::MoveDown(idx) => {
                if idx + 1 < settings.unified_items.len() {
                    settings.unified_items.swap(idx, idx + 1);
                    if self.editing_idx == Some(idx) {
                        self.editing_idx = Some(idx + 1);
                    } else if self.editing_idx == Some(idx + 1) {
                        self.editing_idx = Some(idx);
                    }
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
        let (win_w, win_h) = settings.get_window_size("unified", 1080, 740);
        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 20.0_f32;
        let pad_bottom = 20.0_f32;
        let (header_inset, body_inset, footer_inset) =
            AngledHexGeometry::new(win_w, win_h, cut_f, angle_deg).standard_insets();

        let fs = theme.font_size_overlay as f32;
        let fs_sm = (fs * 0.82).max(11.0);
        let fs_xs = (fs * 0.72).max(10.0);

        let surf_col = theme.surface_alt;
        let bg_col = theme.background;
        let border_col = theme.border;
        let text_col = theme.text;
        let muted_col = theme.muted;
        let suc_col = theme.success;
        let danger_col = theme.danger;
        let warn_col = theme.warning;
        let focus_col = theme.focus;

        let new_btn = button(text("+ New Module").size(fs_sm).bold().color(suc_col))
            .on_press(UnifiedEditorMessage::NewItem)
            .padding([6, 12])
            .style(move |_t, _s| button::Style {
                background: Some(iced::Background::Color(surf_col)),
                border: iced::Border {
                    color: suc_col,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });

        let close_btn = button(text("✕").size(fs).bold().color(danger_col))
            .on_press(UnifiedEditorMessage::Dismiss)
            .padding([4, 10])
            .style(|_t, _s| button::Style {
                background: None,
                ..Default::default()
            });

        let header_row = container(
            row![
                text("⚙ UNIFIED READOUT MODULES")
                    .size(fs * 1.1)
                    .bold()
                    .color(text_col),
                iced::widget::space::horizontal(),
                new_btn,
                close_btn,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: header_inset,
            bottom: 0.0,
            left: header_inset,
        });

        let mut list_col = column![].spacing(8).width(Length::Fill);
        if settings.unified_items.is_empty() {
            list_col = list_col.push(
                container(
                    text("No custom modules yet.\nFill in the boxes on the right and click + Add.")
                        .size(fs_sm)
                        .color(muted_col)
                        .align_x(Alignment::Center),
                )
                .padding(20)
                .width(Length::Fill)
                .center_x(Length::Fill),
            );
        } else {
            for (idx, item) in settings.unified_items.iter().enumerate() {
                let is_sel = self.editing_idx == Some(idx);
                let item_bg = if is_sel { surf_col } else { bg_col };
                let item_bc = if is_sel { focus_col } else { border_col };
                let item_bw = if is_sel { 2.0 } else { 1.0 };

                let check_preview: String = Self::check_to_command(&item.check)
                    .chars()
                    .take(40)
                    .collect();
                let btns = effective_buttons(item);

                let mut info_col = column![
                    text(&item.name).size(fs_sm).bold().color(text_col),
                    text(check_preview)
                        .size(fs_xs)
                        .font(iced::Font::MONOSPACE)
                        .color(muted_col),
                ]
                .spacing(2)
                .width(Length::Fill);
                if !btns.is_empty() {
                    let labels: Vec<String> = btns.iter().map(|b| format!("[{}]", b.label)).collect();
                    info_col = info_col.push(
                        text(labels.join(" "))
                            .size(fs_xs)
                            .font(iced::Font::MONOSPACE)
                            .color(suc_col),
                    );
                }

                let up_btn = button(text("▲").size(fs_xs).color(text_col))
                    .on_press(UnifiedEditorMessage::MoveUp(idx))
                    .padding([2, 6])
                    .style(|_t, _s| button::Style {
                        background: None,
                        ..Default::default()
                    });
                let down_btn = button(text("▼").size(fs_xs).color(text_col))
                    .on_press(UnifiedEditorMessage::MoveDown(idx))
                    .padding([2, 6])
                    .style(|_t, _s| button::Style {
                        background: None,
                        ..Default::default()
                    });
                let del_btn = button(text("✕").size(fs_sm).bold().color(danger_col))
                    .on_press(UnifiedEditorMessage::DeleteItem(idx))
                    .padding([2, 6])
                    .style(|_t, _s| button::Style {
                        background: None,
                        ..Default::default()
                    });

                let select_btn = button(
                    row![info_col, up_btn, down_btn, del_btn]
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                )
                .on_press(UnifiedEditorMessage::SelectItem(idx))
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_t, _s| button::Style {
                    background: Some(iced::Background::Color(item_bg)),
                    border: iced::Border {
                        color: item_bc,
                        width: item_bw,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                });

                list_col = list_col.push(select_btn);
            }
        }

        let left_pane = container(
            column![
                text(format!("MODULES ({})", settings.unified_items.len()))
                    .size(fs_sm)
                    .bold()
                    .color(suc_col),
                scrollable(list_col).height(Length::Fill).width(Length::Fill),
            ]
            .spacing(8),
        )
        .width(Length::FillPortion(4))
        .height(Length::Fill);

        let mode_label = match self.editing_idx {
            Some(idx) => settings
                .unified_items
                .get(idx)
                .map(|it| format!("EDITING: {}", it.name.to_uppercase()))
                .unwrap_or_else(|| "EDITING MODULE".into()),
            None => "ADD MODULE".to_string(),
        };

        let add_btn_btn = button(text("+ Add Button").size(fs_xs).bold().color(suc_col))
            .on_press(UnifiedEditorMessage::AddButton)
            .padding([4, 10])
            .style(move |_t, _s| button::Style {
                background: Some(iced::Background::Color(bg_col)),
                border: iced::Border {
                    color: suc_col,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });

        let add_rule_btn = button(text("+ Add Event Readout").size(fs_xs).bold().color(suc_col))
            .on_press(UnifiedEditorMessage::AddEventRule)
            .padding([4, 10])
            .style(move |_t, _s| button::Style {
                background: Some(iced::Background::Color(bg_col)),
                border: iced::Border {
                    color: suc_col,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });

        let bar_lbl = match self.draft_bar_display {
            BarDisplay::WhenOk => "Bar: When ●",
            BarDisplay::Always => "Bar: Always",
            BarDisplay::Off => "Bar: Off",
        };
        let bar_btn = button(text(bar_lbl).size(fs_xs).bold().color(text_col))
            .on_press(UnifiedEditorMessage::CycleBarDisplay)
            .padding([4, 10])
            .style(move |_t, _s| button::Style {
                background: Some(iced::Background::Color(bg_col)),
                border: iced::Border {
                    color: border_col,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });
        let mut form_col = column![
            row![
                text(mode_label).size(fs_sm).bold().color(suc_col),
                iced::widget::space::horizontal(),
                bar_btn,
            ]
            .align_y(Alignment::Center),
            text("Name:").size(fs_xs).color(muted_col),
            text_input("e.g. Borg Backup", &self.draft_name)
                .id(UNIFIED_NAME_ID)
                .on_input(UnifiedEditorMessage::NameChanged)
                .on_submit(UnifiedEditorMessage::SaveItem)
                .padding(8)
                .size(fs_sm),
            text("Check Command (exit 0 = ●, non-zero = ○; stdout = status label):")
                .size(fs_xs)
                .color(muted_col),
            text_input(
                "mountpoint -q /tmp/borg-mount && echo Mounted || { echo Unmounted; exit 1; }",
                &self.draft_check_cmd,
            )
            .on_input(UnifiedEditorMessage::CheckCmdChanged)
            .on_submit(UnifiedEditorMessage::SaveItem)
            .font(iced::Font::MONOSPACE)
            .padding(8)
            .size(fs_sm),
            row![
                text(format!("BUTTONS ({})", self.draft_buttons.len()))
                    .size(fs_xs)
                    .bold()
                    .color(suc_col),
                iced::widget::space::horizontal(),
                add_btn_btn,
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        if self.draft_buttons.is_empty() {
            form_col = form_col.push(
                text("No buttons yet — click '+ Add Button' for Mount/Umount, Open Folder, Reload, etc.")
                    .size(fs_xs)
                    .color(muted_col),
            );
        } else {
            for (b_idx, db) in self.draft_buttons.iter().enumerate() {
                let btn_card = container(
                    column![
                        row![
                            text(format!("Button {} Label:", b_idx + 1))
                                .size(fs_xs)
                                .color(muted_col),
                            text_input("e.g. Umount|Mount, Open Folder, Reload", &db.label)
                                .on_input(move |s| {
                                    UnifiedEditorMessage::ButtonLabelChanged(b_idx, s)
                                })
                                .on_submit(UnifiedEditorMessage::SaveItem)
                                .padding(6)
                                .size(fs_xs)
                                .width(Length::Fill),
                            button(text("✕").size(fs_xs).bold().color(danger_col))
                                .on_press(UnifiedEditorMessage::RemoveButton(b_idx))
                                .padding([4, 8])
                                .style(|_t, _s| button::Style {
                                    background: None,
                                    ..Default::default()
                                }),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        row![
                            text("Cmd / If ●:")
                                .size(fs_xs)
                                .color(muted_col)
                                .width(Length::Fixed(84.0)),
                            text_input(
                                "command or /path (leave blank for Reload)",
                                &db.command,
                            )
                            .on_input(move |s| UnifiedEditorMessage::ButtonCmdChanged(b_idx, s))
                            .on_submit(UnifiedEditorMessage::SaveItem)
                            .font(iced::Font::MONOSPACE)
                            .padding(6)
                            .size(fs_xs)
                            .width(Length::Fill),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        row![
                            text("Else / If ○:")
                                .size(fs_xs)
                                .color(muted_col)
                                .width(Length::Fixed(84.0)),
                            text_input(
                                "optional branch when check fails (blank = always run Cmd)",
                                &db.else_command,
                            )
                            .on_input(move |s| UnifiedEditorMessage::ButtonElseChanged(b_idx, s))
                            .on_submit(UnifiedEditorMessage::SaveItem)
                            .font(iced::Font::MONOSPACE)
                            .padding(6)
                            .size(fs_xs)
                            .width(Length::Fill),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(6),
                )
                .padding(10)
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    background: Some(iced::Background::Color(bg_col)),
                    border: iced::Border {
                        color: border_col,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                });
                form_col = form_col.push(btn_card);
            }
        }

        form_col = form_col.push(
            row![
                text(format!("BAR EVENT READOUTS ({})", self.draft_event_rules.len()))
                    .size(fs_xs)
                    .bold()
                    .color(suc_col),
                iced::widget::space::horizontal(),
                add_rule_btn,
            ]
            .align_y(Alignment::Center),
        );

        if self.draft_event_rules.is_empty() {
            form_col = form_col.push(
                text("Optional: add custom bar text for events (e.g. pgrep -x borg -> \"Borg: Backing Up\")")
                    .size(fs_xs)
                    .color(muted_col),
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
                    ReadoutSeverity::Success => ("Color: Success", suc_col),
                    ReadoutSeverity::Warning => ("Color: Warning", warn_col),
                    ReadoutSeverity::Danger => ("Color: Danger", danger_col),
                    ReadoutSeverity::Normal => ("Color: Normal", text_col),
                };
                let cond_placeholder = match dr.trigger {
                    ReadoutTrigger::Command => "shell cmd (exit 0 = match, e.g. pgrep -x borg >/dev/null)",
                    ReadoutTrigger::OutputContains => "substring to match in check output",
                    ReadoutTrigger::WhenOk | ReadoutTrigger::WhenFail => {
                        "optional output substring filter (leave blank for always)"
                    }
                };
                let rule_card = container(
                    column![
                        row![
                            button(text(trig_lbl).size(fs_xs).bold().color(text_col))
                                .on_press(UnifiedEditorMessage::CycleRuleTrigger(r_idx))
                                .padding([4, 8])
                                .style(move |_t, _s| button::Style {
                                    background: Some(iced::Background::Color(surf_col)),
                                    border: iced::Border {
                                        color: border_col,
                                        width: 1.0,
                                        radius: 4.0.into(),
                                    },
                                    ..Default::default()
                                }),
                            button(text(sev_lbl).size(fs_xs).bold().color(sev_col))
                                .on_press(UnifiedEditorMessage::CycleRuleSeverity(r_idx))
                                .padding([4, 8])
                                .style(move |_t, _s| button::Style {
                                    background: Some(iced::Background::Color(surf_col)),
                                    border: iced::Border {
                                        color: sev_col,
                                        width: 1.0,
                                        radius: 4.0.into(),
                                    },
                                    ..Default::default()
                                }),
                            iced::widget::space::horizontal(),
                            button(text("✕").size(fs_xs).bold().color(danger_col))
                                .on_press(UnifiedEditorMessage::RemoveEventRule(r_idx))
                                .padding([4, 8])
                                .style(|_t, _s| button::Style {
                                    background: None,
                                    ..Default::default()
                                }),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        row![
                            text("Match:").size(fs_xs).color(muted_col).width(Length::Fixed(64.0)),
                            text_input(cond_placeholder, &dr.condition)
                                .on_input(move |s| UnifiedEditorMessage::RuleConditionChanged(r_idx, s))
                                .on_submit(UnifiedEditorMessage::SaveItem)
                                .font(iced::Font::MONOSPACE)
                                .padding(6)
                                .size(fs_xs)
                                .width(Length::Fill),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        row![
                            text("Readout:").size(fs_xs).color(muted_col).width(Length::Fixed(64.0)),
                            text_input("e.g. Borg: Running  or  {name}: {output}", &dr.readout)
                                .on_input(move |s| UnifiedEditorMessage::RuleReadoutChanged(r_idx, s))
                                .on_submit(UnifiedEditorMessage::SaveItem)
                                .padding(6)
                                .size(fs_xs)
                                .width(Length::Fill),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(6),
                )
                .padding(10)
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    background: Some(iced::Background::Color(bg_col)),
                    border: iced::Border {
                        color: border_col,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                });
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
                ("●", suc_col, msg)
            } else {
                let msg = if res.message.is_empty() {
                    "Failed (non-zero exit)".to_string()
                } else {
                    format!("Failed ({})", res.message)
                };
                ("○", danger_col, msg)
            };
            form_col = form_col.push(
                row![
                    text(dot).size(fs_sm).color(col),
                    text(txt).size(fs_xs).color(col),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
            if let Some((ref bar_txt, sev)) = res.bar_readout {
                let bcol = match sev {
                    ReadoutSeverity::Danger => danger_col,
                    ReadoutSeverity::Warning => warn_col,
                    ReadoutSeverity::Success => suc_col,
                    ReadoutSeverity::Normal => text_col,
                };
                form_col = form_col.push(
                    text(format!("Bar Readout Preview: {}", bar_txt))
                        .size(fs_xs)
                        .bold()
                        .color(bcol),
                );
            }
        }

        if let Some(ref err) = self.error {
            form_col = form_col.push(text(err).size(fs_xs).color(danger_col));
        } else if let Some(ref st) = self.status {
            form_col = form_col.push(text(st).size(fs_xs).color(suc_col));
        }

        let save_label = if self.editing_idx.is_some() {
            "✓ Save"
        } else {
            "+ Add"
        };

        let mut btn_row = row![
            button(text("▶ Test Check").size(fs_sm).bold().color(text_col))
                .on_press(UnifiedEditorMessage::TestCurrent)
                .padding([6, 12])
                .style(move |_t, _s| button::Style {
                    background: Some(iced::Background::Color(bg_col)),
                    border: iced::Border {
                        color: border_col,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }),
            iced::widget::space::horizontal(),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if let Some(idx) = self.editing_idx {
            btn_row = btn_row.push(
                button(text("✕ Remove").size(fs_sm).bold().color(danger_col))
                    .on_press(UnifiedEditorMessage::DeleteItem(idx))
                    .padding([6, 12])
                    .style(move |_t, _s| button::Style {
                        background: Some(iced::Background::Color(bg_col)),
                        border: iced::Border {
                            color: danger_col,
                            width: 1.0,
                            radius: 4.0.into(),
                        },
                        ..Default::default()
                    }),
            );
        }

        btn_row = btn_row.push(
            button(text(save_label).size(fs_sm).bold().color(bg_col))
                .on_press(UnifiedEditorMessage::SaveItem)
                .padding([6, 16])
                .style(move |_t, _s| button::Style {
                    background: Some(iced::Background::Color(suc_col)),
                    border: iced::Border {
                        color: suc_col,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }),
        );

        form_col = form_col.push(btn_row);

        let right_pane = container(scrollable(form_col).height(Length::Fill).width(Length::Fill))
            .padding(16)
            .width(Length::FillPortion(6))
            .height(Length::Fill)
            .style(move |_t| container::Style {
                background: Some(iced::Background::Color(surf_col)),
                border: iced::Border {
                    color: border_col,
                    width: 1.5,
                    radius: 6.0.into(),
                },
                ..Default::default()
            });

        let body_row = container(
            row![left_pane, right_pane]
                .spacing(16)
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: body_inset,
            bottom: 0.0,
            left: body_inset,
        });

        let footer_row = container(
            text("Use On|Off in Label + Else / If ○ for branched buttons  •  Blank Cmd = Reload  •  Enter saves")
                .size(fs_xs)
                .color(muted_col)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: footer_inset,
            bottom: 0.0,
            left: footer_inset,
        });

        let card_bg = ShapeBox::new()
            .shape(ShapeType::AngledHexagon {
                cut: cut_f,
                angle_deg,
            })
            .background(bg_col)
            .border(border_col, theme.border_width)
            .size(Length::Fixed(win_w), Length::Fixed(win_h));

        let card_content = container(
            column![header_row, body_row, footer_row]
                .spacing(12)
                .padding(Padding {
                    top: pad_top,
                    right: 0.0,
                    bottom: pad_bottom,
                    left: 0.0,
                }),
        )
        .width(Length::Fixed(win_w))
        .height(Length::Fixed(win_h));

        let card = Stack::new().push(card_bg.view()).push(card_content);

        container(card)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libraries::ipc::OverlayTarget;

    #[test]
    fn overlay_target_parses_unified() {
        assert_eq!(OverlayTarget::from_str("unified"), Some(OverlayTarget::Unified));
        assert_eq!(OverlayTarget::Unified.as_arg(), "unified");
    }

    #[test]
    fn multi_button_with_branches_saves_and_reloads() {
        let mut settings = ShellSettings::default();
        let mut ov = UnifiedEditorOverlay::empty();

        ov.update(UnifiedEditorMessage::NameChanged("Borg".into()), &mut settings);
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
        assert_eq!(settings.unified_items.len(), 1);
        assert_eq!(settings.unified_items[0].buttons.len(), 3);
        assert_eq!(
            settings.unified_items[0].buttons[0].else_command.as_deref(),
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

        ov.update(UnifiedEditorMessage::NameChanged("Test".into()), &mut settings);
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

        ov.update(UnifiedEditorMessage::NameChanged("Borg".into()), &mut settings);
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
        assert_eq!(settings.unified_items.len(), 1);
        assert_eq!(settings.unified_items[0].event_rules.len(), 1);
        assert_eq!(
            settings.unified_items[0].event_rules[0].readout,
            "Borg: Backing Up"
        );
        assert_eq!(
            settings.unified_items[0].event_rules[0].severity,
            ReadoutSeverity::Warning
        );

        let reloaded = UnifiedEditorOverlay::new(&settings);
        assert_eq!(reloaded.draft_event_rules.len(), 1);
    }
}
