use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Element, Length};

use crate::libraries::backend::custom::CustomModuleStatus;
use crate::libraries::config::settings::{
    CustomExecMode, CustomModuleDef, CustomOpenMode, ShellSettings,
};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::{overlay_input_style, shell_font, TextExt};
use crate::overlays::editor_shell::{self, ButtonEdit, DraftButton, EditorDraft};

pub const CUSTOM_EDITOR_NAME_ID: &str = "custom_editor_name";

#[derive(Debug, Clone)]
pub enum CustomEditorMessage {
    SelectItem(usize),
    NewItem,
    NameChanged(String),
    ExecChanged(String),
    ToggleExecMode,
    PollMsChanged(String),
    ToggleJsonOutput,
    FixedWidthChanged(String),
    CycleOpenMode,
    LeftClickCmdChanged(String),
    RightClickCmdChanged(String),
    BodyCmdChanged(String),
    InputPromptChanged(String),
    InputCmdChanged(String),
    ListCmdChanged(String),
    ListActionCmdChanged(String),
    AddButton,
    RemoveButton(usize),
    ButtonLabelChanged(usize, String),
    ButtonCmdChanged(usize, String),
    ButtonElseChanged(usize, String),
    SaveItem,
    DeleteItem(usize),
    MoveUp(usize),
    MoveDown(usize),
    TestCurrent,
    TestResult(CustomModuleStatus),
    Refocus,
    Dismiss,
}

pub struct CustomEditorOverlay {
    pub editing_idx: Option<usize>,
    pub draft_id: String,
    pub draft_name: String,
    pub draft_exec: String,
    pub draft_exec_mode: CustomExecMode,
    pub draft_poll_ms: String,
    pub draft_json_output: bool,
    pub draft_fixed_width: String,
    pub draft_open_mode: CustomOpenMode,
    pub draft_left_click_cmd: String,
    pub draft_right_click_cmd: String,
    pub draft_body_cmd: String,
    pub draft_input_prompt: String,
    pub draft_input_cmd: String,
    pub draft_list_cmd: String,
    pub draft_list_action_cmd: String,
    pub draft_buttons: Vec<DraftButton>,
    pub test_result: Option<CustomModuleStatus>,
    pub error: Option<String>,
    pub status: Option<String>,
}

impl Default for CustomEditorOverlay {
    fn default() -> Self {
        Self::empty()
    }
}

impl EditorDraft for CustomEditorOverlay {
    fn draft_buttons_mut(&mut self) -> &mut Vec<DraftButton> {
        &mut self.draft_buttons
    }

    fn editing_idx_mut(&mut self) -> &mut Option<usize> {
        &mut self.editing_idx
    }
}

impl CustomEditorOverlay {
    pub fn empty() -> Self {
        Self {
            editing_idx: None,
            draft_id: String::new(),
            draft_name: String::new(),
            draft_exec: String::new(),
            draft_exec_mode: CustomExecMode::Poll,
            draft_poll_ms: "2000".into(),
            draft_json_output: false,
            draft_fixed_width: String::new(),
            draft_open_mode: CustomOpenMode::Tooltip,
            draft_left_click_cmd: String::new(),
            draft_right_click_cmd: String::new(),
            draft_body_cmd: String::new(),
            draft_input_prompt: String::new(),
            draft_input_cmd: String::new(),
            draft_list_cmd: String::new(),
            draft_list_action_cmd: String::new(),
            draft_buttons: Vec::new(),
            test_result: None,
            error: None,
            status: None,
        }
    }

    pub fn new(settings: &ShellSettings) -> Self {
        let mut ov = Self::empty();
        if let Some(first) = settings.modules.custom_modules.first() {
            ov.load_item(0, first);
        }
        ov
    }

    pub fn select_by_id(&mut self, id: &str, settings: &ShellSettings) {
        if let Some((idx, item)) = settings
            .modules
            .custom_modules
            .iter()
            .enumerate()
            .find(|(_, m)| m.id == id)
        {
            self.load_item(idx, item);
        }
    }

    fn load_item(&mut self, idx: usize, item: &CustomModuleDef) {
        self.editing_idx = Some(idx);
        self.draft_id = item.id.clone();
        self.draft_name = item.name.clone();
        self.draft_exec = item.exec.clone();
        self.draft_exec_mode = item.exec_mode;
        self.draft_poll_ms = item.poll_ms.to_string();
        self.draft_json_output = item.json_output;
        self.draft_fixed_width = item
            .fixed_width_px
            .map(|w| w.to_string())
            .unwrap_or_default();
        self.draft_open_mode = item.open_mode;
        self.draft_left_click_cmd = item.left_click_cmd.clone().unwrap_or_default();
        self.draft_right_click_cmd = item.right_click_cmd.clone().unwrap_or_default();
        self.draft_body_cmd = item.body_cmd.clone().unwrap_or_default();
        self.draft_input_prompt = item.input_prompt.clone().unwrap_or_default();
        self.draft_input_cmd = item.input_cmd.clone().unwrap_or_default();
        self.draft_list_cmd = item.list_cmd.clone().unwrap_or_default();
        self.draft_list_action_cmd = item.list_action_cmd.clone().unwrap_or_default();
        self.draft_buttons = item
            .buttons
            .iter()
            .map(|b| DraftButton::new(&b.label, &b.command, b.else_command.clone()))
            .collect();
        self.test_result = None;
        self.error = None;
        self.status = None;
    }

    fn clear_draft(&mut self) {
        *self = Self::empty();
    }

    fn slugify_id(name: &str, existing: &[CustomModuleDef]) -> String {
        // One pass: lower-case letters, keep `-` and `_`, map the rest to `-`.
        let slug: String = name
            .trim()
            .chars()
            .map(|c| match c {
                c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
                '-' | '_' => c,
                _ => '-',
            })
            .collect::<String>()
            .trim_matches('-')
            .chars()
            .take(48)
            .collect();
        let base = if slug.is_empty() { "module" } else { &slug };
        let mut cand = format!("custom:{}", base);
        let mut n = 2usize;
        while existing.iter().any(|m| m.id == cand) {
            cand = format!("custom:{}-{}", base, n);
            n += 1;
        }
        cand
    }

    pub fn build_item_from_draft(
        &self,
        existing: &[CustomModuleDef],
    ) -> Result<CustomModuleDef, String> {
        let name = self.draft_name.trim().to_string();
        if name.is_empty() {
            return Err("Module name cannot be empty".into());
        }
        let poll_ms = self
            .draft_poll_ms
            .trim()
            .parse::<u64>()
            .unwrap_or(2000)
            .clamp(250, 3_600_000);
        let fixed_width_px = if self.draft_fixed_width.trim().is_empty() {
            None
        } else {
            let w = self
                .draft_fixed_width
                .trim()
                .parse::<u32>()
                .map_err(|_| "Fixed width must be a number (e.g. 140)".to_string())?;
            Some(w.clamp(24, 600))
        };

        let buttons = editor_shell::draft_buttons_to_unified(
            &self.draft_buttons,
            "Cmd / If OK",
            "Else / If Fail",
        )?;

        let opt = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        };

        let id = if self.draft_id.trim().is_empty() {
            Self::slugify_id(&name, existing)
        } else {
            self.draft_id.clone()
        };

        Ok(CustomModuleDef {
            id,
            name,
            exec: self.draft_exec.trim().to_string(),
            exec_mode: self.draft_exec_mode,
            poll_ms,
            json_output: self.draft_json_output,
            fixed_width_px,
            open_mode: self.draft_open_mode,
            left_click_cmd: opt(&self.draft_left_click_cmd),
            right_click_cmd: opt(&self.draft_right_click_cmd),
            body_cmd: opt(&self.draft_body_cmd),
            input_prompt: opt(&self.draft_input_prompt),
            input_cmd: opt(&self.draft_input_cmd),
            list_cmd: opt(&self.draft_list_cmd),
            list_action_cmd: opt(&self.draft_list_action_cmd),
            buttons,
        })
    }

    pub fn update(&mut self, message: CustomEditorMessage, settings: &mut ShellSettings) {
        match message {
            CustomEditorMessage::SelectItem(idx) => {
                if let Some(item) = settings.modules.custom_modules.get(idx) {
                    self.load_item(idx, item);
                }
            }
            CustomEditorMessage::NewItem => self.clear_draft(),
            CustomEditorMessage::NameChanged(s) => {
                self.draft_name = s;
                self.error = None;
            }
            CustomEditorMessage::ExecChanged(s) => {
                self.draft_exec = s;
                self.error = None;
            }
            CustomEditorMessage::ToggleExecMode => {
                self.draft_exec_mode = match self.draft_exec_mode {
                    CustomExecMode::Poll => CustomExecMode::Stream,
                    CustomExecMode::Stream => CustomExecMode::Poll,
                };
            }
            CustomEditorMessage::PollMsChanged(s) => self.draft_poll_ms = s,
            CustomEditorMessage::ToggleJsonOutput => {
                self.draft_json_output = !self.draft_json_output;
            }
            CustomEditorMessage::FixedWidthChanged(s) => self.draft_fixed_width = s,
            CustomEditorMessage::CycleOpenMode => {
                self.draft_open_mode = match self.draft_open_mode {
                    CustomOpenMode::Tooltip => CustomOpenMode::Overlay,
                    CustomOpenMode::Overlay => CustomOpenMode::CommandOnly,
                    CustomOpenMode::CommandOnly => CustomOpenMode::Tooltip,
                };
            }
            CustomEditorMessage::LeftClickCmdChanged(s) => self.draft_left_click_cmd = s,
            CustomEditorMessage::RightClickCmdChanged(s) => self.draft_right_click_cmd = s,
            CustomEditorMessage::BodyCmdChanged(s) => self.draft_body_cmd = s,
            CustomEditorMessage::InputPromptChanged(s) => self.draft_input_prompt = s,
            CustomEditorMessage::InputCmdChanged(s) => self.draft_input_cmd = s,
            CustomEditorMessage::ListCmdChanged(s) => self.draft_list_cmd = s,
            CustomEditorMessage::ListActionCmdChanged(s) => self.draft_list_action_cmd = s,
            CustomEditorMessage::AddButton => self.edit_button(ButtonEdit::Add),
            CustomEditorMessage::RemoveButton(i) => self.edit_button(ButtonEdit::Remove(i)),
            CustomEditorMessage::ButtonLabelChanged(i, s) => {
                self.edit_button(ButtonEdit::Label(i, s))
            }
            CustomEditorMessage::ButtonCmdChanged(i, s) => {
                self.edit_button(ButtonEdit::Command(i, s))
            }
            CustomEditorMessage::ButtonElseChanged(i, s) => {
                self.edit_button(ButtonEdit::Else(i, s))
            }
            CustomEditorMessage::SaveItem => {
                match self.build_item_from_draft(&settings.modules.custom_modules) {
                    Ok(item) => {
                        let new_id = item.id.clone();
                        let (replaced, name) = editor_shell::store_item(
                            &mut settings.modules.custom_modules,
                            &mut self.editing_idx,
                            item,
                        );
                        if replaced {
                            self.status = Some(format!("Saved \"{name}\""));
                        } else {
                            self.draft_id = new_id.clone();
                            let in_bar = settings.modules.bar_left.contains(&new_id)
                                || settings.modules.bar_center.contains(&new_id)
                                || settings.modules.bar_right.contains(&new_id)
                                || settings.modules.bar_bottom.contains(&new_id);
                            if !in_bar {
                                settings.modules.bar_right.push(new_id.clone());
                            }
                            settings.modules.visible_capsules.insert(new_id, true);
                            self.status = Some(format!("Added \"{name}\" to bar"));
                        }
                        self.error = None;
                        let _ = settings.save();
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.status = None;
                    }
                }
            }
            CustomEditorMessage::DeleteItem(idx) => {
                if let Some((removed, clear)) = editor_shell::remove_item(
                    &mut settings.modules.custom_modules,
                    &mut self.editing_idx,
                    idx,
                ) {
                    settings.modules.bar_left.retain(|x| x != &removed.id);
                    settings.modules.bar_center.retain(|x| x != &removed.id);
                    settings.modules.bar_right.retain(|x| x != &removed.id);
                    settings.modules.bar_bottom.retain(|x| x != &removed.id);
                    settings.modules.bar_bottom_align.remove(&removed.id);
                    settings.modules.visible_capsules.remove(&removed.id);
                    settings.tooltip.tooltip_sizes.remove(&removed.id);
                    let _ = settings.save();
                    if clear {
                        self.clear_draft();
                    }
                    self.status = Some(format!("Removed \"{}\"", removed.name));
                }
            }
            CustomEditorMessage::MoveUp(idx) => {
                self.move_selection(settings, |s| &mut s.modules.custom_modules, idx, true)
            }
            CustomEditorMessage::MoveDown(idx) => {
                self.move_selection(settings, |s| &mut s.modules.custom_modules, idx, false)
            }
            CustomEditorMessage::TestResult(res) => self.test_result = Some(res),
            CustomEditorMessage::TestCurrent
            | CustomEditorMessage::Refocus
            | CustomEditorMessage::Dismiss => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        settings: &'a ShellSettings,
        theme: &'a ShellTheme,
    ) -> Element<'a, CustomEditorMessage> {
        use CustomEditorMessage as Msg;

        let l = editor_shell::EditorLayout::new(settings, theme, "custom-editor", 1120, 760);
        let scale = l.scale;

        let header = editor_shell::header(
            "🧩 CUSTOM BAR & OVERLAY MODULES",
            Msg::NewItem,
            Msg::Dismiss,
            &l,
        );

        let rows: Vec<editor_shell::DraftRow<'a, Msg>> = settings
            .modules
            .custom_modules
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let mode_tag = match item.exec_mode {
                    CustomExecMode::Stream => "STREAM",
                    CustomExecMode::Poll => "POLL",
                };
                let info = column![
                    text(&item.name).size(l.fs_sm).bold().color(l.text),
                    text(format!("{} · {}", item.id, mode_tag))
                        .size(l.fs_xs)
                        .font(iced::Font::MONOSPACE)
                        .color(l.muted),
                ]
                .spacing(2.0 * scale)
                .width(Length::Fill)
                .into();
                editor_shell::DraftRow {
                    info,
                    selected: self.editing_idx == Some(idx),
                    select: Msg::SelectItem(idx),
                    up: Msg::MoveUp(idx),
                    down: Msg::MoveDown(idx),
                    delete: Msg::DeleteItem(idx),
                }
            })
            .collect();
        let left = editor_shell::draft_list(
            format!("CUSTOM MODULES ({})", settings.modules.custom_modules.len()),
            "No custom modules yet.\nFill out the form on the right and click + Add.",
            rows,
            &l,
        );

        let exec_mode_lbl = match self.draft_exec_mode {
            CustomExecMode::Poll => "Mode: Poll",
            CustomExecMode::Stream => "Mode: Stream",
        };
        let open_mode_lbl = match self.draft_open_mode {
            CustomOpenMode::Tooltip => "Click: Tooltip",
            CustomOpenMode::Overlay => "Click: Overlay",
            CustomOpenMode::CommandOnly => "Click: Run Cmd",
        };
        let json_lbl = if self.draft_json_output {
            "JSON: On"
        } else {
            "JSON: Off"
        };

        let chip = |label, msg, col| editor_shell::chip(label, msg, col, col, &l);
        let mut form_col = column![
            row![
                text(if self.editing_idx.is_some() {
                    "EDIT MODULE"
                } else {
                    "NEW MODULE"
                })
                .size(l.fs_sm)
                .bold()
                .color(l.success),
                iced::widget::space::horizontal(),
                chip(exec_mode_lbl, Msg::ToggleExecMode, l.text),
                chip(json_lbl, Msg::ToggleJsonOutput, l.text),
                chip(open_mode_lbl, Msg::CycleOpenMode, l.success),
            ]
            .spacing(6.0 * scale)
            .align_y(Alignment::Center),
            text("Name:").size(l.fs_xs).color(l.muted),
            text_input("e.g. VPN Status, Audio Bars, Updates", &self.draft_name)
                .id(CUSTOM_EDITOR_NAME_ID)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(Msg::NameChanged)
                .on_submit(Msg::SaveItem)
                .padding(8.0 * scale)
                .size(l.fs_sm)
                .style(overlay_input_style(l.theme)),
            text("Bar Command (stdout lines for Stream; stdout/JSON for Poll):")
                .size(l.fs_xs)
                .color(l.muted),
            text_input(
                "e.g. echo \"VPN On\"  or  streaming script",
                &self.draft_exec
            )
            .on_input(Msg::ExecChanged)
            .on_submit(Msg::SaveItem)
            .font(iced::Font::MONOSPACE)
            .padding(8.0 * scale)
            .size(l.fs_sm)
            .style(overlay_input_style(l.theme)),
            row![
                text("Poll (ms):").size(l.fs_xs).color(l.muted),
                text_input("2000", &self.draft_poll_ms)
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(Msg::PollMsChanged)
                    .padding(6.0 * scale)
                    .size(l.fs_xs)
                    .width(Length::Fixed(90.0 * scale))
                    .style(overlay_input_style(l.theme)),
                text("Fixed Width (px):").size(l.fs_xs).color(l.muted),
                text_input("auto", &self.draft_fixed_width)
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(Msg::FixedWidthChanged)
                    .padding(6.0 * scale)
                    .size(l.fs_xs)
                    .width(Length::Fixed(80.0 * scale))
                    .style(overlay_input_style(l.theme)),
            ]
            .spacing(8.0 * scale)
            .align_y(Alignment::Center),
        ]
        .spacing(8.0 * scale);

        form_col = form_col
            .push(editor_shell::monospace_row(
                "Left Click Cmd:",
                "optional command (when Click: Run Cmd)",
                &self.draft_left_click_cmd,
                Msg::LeftClickCmdChanged,
                None,
                110.0,
                &l,
            ))
            .push(editor_shell::monospace_row(
                "Right Click Cmd:",
                "optional right-click shell command",
                &self.draft_right_click_cmd,
                Msg::RightClickCmdChanged,
                None,
                110.0,
                &l,
            ))
            .push(editor_shell::monospace_row(
                "Body Cmd:",
                "optional tooltip/overlay body command",
                &self.draft_body_cmd,
                Msg::BodyCmdChanged,
                None,
                110.0,
                &l,
            ));

        if self.draft_open_mode == CustomOpenMode::Overlay {
            form_col = form_col
                .push(editor_shell::field_row(
                    "Input Prompt:",
                    text_input(
                        "optional search/input placeholder",
                        &self.draft_input_prompt,
                    )
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(Msg::InputPromptChanged)
                    .padding(6.0 * scale)
                    .size(l.fs_xs)
                    .style(overlay_input_style(l.theme))
                    .width(Length::Fill)
                    .into(),
                    110.0,
                    &l,
                ))
                .push(editor_shell::monospace_row(
                    "Input Cmd:",
                    "optional cmd using $1 / $MBS_INPUT (blank = filter list)",
                    &self.draft_input_cmd,
                    Msg::InputCmdChanged,
                    None,
                    110.0,
                    &l,
                ))
                .push(editor_shell::monospace_row(
                    "List Cmd:",
                    "optional cmd outputting one row per line",
                    &self.draft_list_cmd,
                    Msg::ListCmdChanged,
                    None,
                    110.0,
                    &l,
                ))
                .push(editor_shell::monospace_row(
                    "On Select Cmd:",
                    "cmd run with selected line as $1 / $MBS_INPUT",
                    &self.draft_list_action_cmd,
                    Msg::ListActionCmdChanged,
                    None,
                    110.0,
                    &l,
                ));
        }

        form_col = form_col.push(editor_shell::add_section(
            format!("BUTTONS ({})", self.draft_buttons.len()),
            "+ Add Button",
            Msg::AddButton,
            &l,
        ));

        for (i, db) in self.draft_buttons.iter().enumerate() {
            form_col = form_col.push(editor_shell::button_card(
                db,
                move |s| Msg::ButtonLabelChanged(i, s),
                move |s| Msg::ButtonCmdChanged(i, s),
                move |s| Msg::ButtonElseChanged(i, s),
                Msg::RemoveButton(i),
                editor_shell::ButtonHints {
                    ok_label: "Cmd / If OK:",
                    ok_hint: "command run when the check passes",
                    fail_label: "Else / If Fail:",
                    fail_hint: "optional branch when the check fails",
                },
                None,
                &l,
            ));
        }

        if let Some(ref res) = self.test_result {
            let sev_col = editor_shell::severity_color(res.severity, &l);
            form_col = form_col.push(
                text(format!("Preview: {:?}", res.bar_text))
                    .size(l.fs_xs)
                    .font(iced::Font::MONOSPACE)
                    .color(sev_col),
            );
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
        form_col = form_col.push(editor_shell::action_row(
            "▶ Test",
            Msg::TestCurrent,
            Vec::new(),
            save_label,
            Msg::SaveItem,
            &l,
        ));

        editor_shell::card(
            header,
            left,
            editor_shell::form_pane(form_col, &l),
            "Use Fixed Width for streaming modules  •  Bind overlays with --toggle custom:<slug>",
            &l,
        )
    }
}
