use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Padding};

use crate::libraries::backend::custom::CustomModuleStatus;
use crate::libraries::config::settings::{
    CustomExecMode, CustomModuleDef, CustomOpenMode, ReadoutSeverity, ShellSettings, UnifiedButton,
};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{angled_hex_card, AngledHexGeometry};
use crate::libraries::style::{bordered_box, flat_btn, solid_btn, TextExt};

pub const CUSTOM_EDITOR_NAME_ID: &str = "custom_editor_name";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomDraftButton {
    pub label: String,
    pub command: String,
    pub else_command: String,
}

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
    pub draft_buttons: Vec<CustomDraftButton>,
    pub test_result: Option<CustomModuleStatus>,
    pub error: Option<String>,
    pub status: Option<String>,
}

impl Default for CustomEditorOverlay {
    fn default() -> Self {
        Self::empty()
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
        if let Some(first) = settings.custom_modules.first() {
            ov.load_item(0, first);
        }
        ov
    }

    pub fn select_by_id(&mut self, id: &str, settings: &ShellSettings) {
        if let Some((idx, item)) = settings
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
            .map(|b| CustomDraftButton {
                label: b.label.clone(),
                command: b.command.clone(),
                else_command: b.else_command.clone().unwrap_or_default(),
            })
            .collect();
        self.test_result = None;
        self.error = None;
        self.status = None;
    }

    fn clear_draft(&mut self) {
        *self = Self::empty();
    }

    fn slugify_id(name: &str, existing: &[CustomModuleDef]) -> String {
        let slug: String = name
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .chars()
            .take(48)
            .collect();
        let base = if slug.is_empty() {
            "module".to_string()
        } else {
            slug
        };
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
                    "Button {:?}: fill 'Cmd / If OK' before adding an 'Else / If Fail' branch",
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
                if let Some(item) = settings.custom_modules.get(idx).cloned() {
                    self.load_item(idx, &item);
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
            CustomEditorMessage::AddButton => self.draft_buttons.push(CustomDraftButton::default()),
            CustomEditorMessage::RemoveButton(idx) => {
                if idx < self.draft_buttons.len() {
                    self.draft_buttons.remove(idx);
                }
            }
            CustomEditorMessage::ButtonLabelChanged(i, s) => {
                if let Some(b) = self.draft_buttons.get_mut(i) {
                    b.label = s;
                }
            }
            CustomEditorMessage::ButtonCmdChanged(i, s) => {
                if let Some(b) = self.draft_buttons.get_mut(i) {
                    b.command = s;
                }
            }
            CustomEditorMessage::ButtonElseChanged(i, s) => {
                if let Some(b) = self.draft_buttons.get_mut(i) {
                    b.else_command = s;
                }
            }
            CustomEditorMessage::SaveItem => {
                match self.build_item_from_draft(&settings.custom_modules) {
                    Ok(item) => {
                        if let Some(idx) = self
                            .editing_idx
                            .filter(|&i| i < settings.custom_modules.len())
                        {
                            settings.custom_modules[idx] = item.clone();
                            self.status = Some(format!("Saved \"{}\"", item.name));
                        } else {
                            let id = item.id.clone();
                            settings.custom_modules.push(item.clone());
                            self.editing_idx = Some(settings.custom_modules.len() - 1);
                            self.draft_id = id.clone();
                            if !settings.bar_left.contains(&id)
                                && !settings.bar_center.contains(&id)
                                && !settings.bar_right.contains(&id)
                            {
                                settings.bar_right.push(id.clone());
                            }
                            settings.visible_capsules.insert(id, true);
                            self.status = Some(format!("Added \"{}\" to bar", item.name));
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
                if idx < settings.custom_modules.len() {
                    let removed = settings.custom_modules.remove(idx);
                    settings.bar_left.retain(|x| x != &removed.id);
                    settings.bar_center.retain(|x| x != &removed.id);
                    settings.bar_right.retain(|x| x != &removed.id);
                    settings.visible_capsules.remove(&removed.id);
                    settings.tooltip_sizes.remove(&removed.id);
                    let _ = settings.save();
                    match self.editing_idx {
                        Some(cur) if cur == idx => self.clear_draft(),
                        Some(cur) if cur > idx => self.editing_idx = Some(cur - 1),
                        _ => {}
                    }
                    self.status = Some(format!("Removed \"{}\"", removed.name));
                }
            }
            CustomEditorMessage::MoveUp(idx) => {
                if idx > 0 && idx < settings.custom_modules.len() {
                    settings.custom_modules.swap(idx, idx - 1);
                    if self.editing_idx == Some(idx) {
                        self.editing_idx = Some(idx - 1);
                    } else if self.editing_idx == Some(idx - 1) {
                        self.editing_idx = Some(idx);
                    }
                    let _ = settings.save();
                }
            }
            CustomEditorMessage::MoveDown(idx) => {
                if idx + 1 < settings.custom_modules.len() {
                    settings.custom_modules.swap(idx, idx + 1);
                    if self.editing_idx == Some(idx) {
                        self.editing_idx = Some(idx + 1);
                    } else if self.editing_idx == Some(idx + 1) {
                        self.editing_idx = Some(idx);
                    }
                    let _ = settings.save();
                }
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
        let (win_w, win_h) = settings.get_window_size("custom-editor", 1120, 760);
        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let (header_inset, body_inset, footer_inset) =
            AngledHexGeometry::new(win_w, win_h, cut_f, angle_deg).standard_insets();

        let fs = theme.font_size_overlay as f32;
        let fs_sm = (fs * 0.82).max(11.0);
        let fs_xs = (fs * 0.72).max(10.0);

        let bg_col = theme.background;
        let surf_col = theme.surface_alt;
        let border_col = theme.border;
        let text_col = theme.text;
        let muted_col = theme.muted;
        let suc_col = theme.success;
        let danger_col = theme.danger;
        let warn_col = theme.warning;
        let focus_col = theme.focus;

        let header_row = container(
            row![
                text("🧩 CUSTOM BAR & OVERLAY MODULES")
                    .size(fs * 1.1)
                    .bold()
                    .color(text_col),
                iced::widget::space::horizontal(),
                button(text("+ New Module").size(fs_sm).bold().color(suc_col))
                    .on_press(CustomEditorMessage::NewItem)
                    .padding([6.0 * theme.scale, 12.0 * theme.scale])
                    .style(solid_btn(surf_col, suc_col, 1.0, 4.0)),
                button(text("✕").size(fs).bold().color(danger_col))
                    .on_press(CustomEditorMessage::Dismiss)
                    .padding([4.0 * theme.scale, 10.0 * theme.scale])
                    .style(flat_btn),
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: header_inset,
            bottom: 0.0,
            left: header_inset,
        });

        let mut list_col = column![].spacing(8.0 * theme.scale).width(Length::Fill);
        if settings.custom_modules.is_empty() {
            list_col = list_col.push(
                container(
                    text("No custom modules yet.\nFill out the form on the right and click + Add.")
                        .size(fs_sm)
                        .color(muted_col)
                        .align_x(Alignment::Center),
                )
                .padding(20.0 * theme.scale)
                .width(Length::Fill)
                .center_x(Length::Fill),
            );
        } else {
            for (idx, item) in settings.custom_modules.iter().enumerate() {
                let is_sel = self.editing_idx == Some(idx);
                let item_bg = if is_sel { surf_col } else { bg_col };
                let item_bc = if is_sel { focus_col } else { border_col };
                let item_bw = if is_sel { 2.0 } else { 1.0 };
                let mode_tag = match item.exec_mode {
                    CustomExecMode::Stream => "STREAM",
                    CustomExecMode::Poll => "POLL",
                };
                let info_col = column![
                    text(&item.name).size(fs_sm).bold().color(text_col),
                    text(format!("{} · {}", item.id, mode_tag))
                        .size(fs_xs)
                        .font(iced::Font::MONOSPACE)
                        .color(muted_col),
                ]
                .spacing(2.0 * theme.scale)
                .width(Length::Fill);

                let select_btn = button(
                    row![
                        info_col,
                        button(text("▲").size(fs_xs).color(text_col))
                            .on_press(CustomEditorMessage::MoveUp(idx))
                            .padding([2.0 * theme.scale, 6.0 * theme.scale])
                            .style(flat_btn),
                        button(text("▼").size(fs_xs).color(text_col))
                            .on_press(CustomEditorMessage::MoveDown(idx))
                            .padding([2.0 * theme.scale, 6.0 * theme.scale])
                            .style(flat_btn),
                        button(text("✕").size(fs_sm).bold().color(danger_col))
                            .on_press(CustomEditorMessage::DeleteItem(idx))
                            .padding([2.0 * theme.scale, 6.0 * theme.scale])
                            .style(flat_btn),
                    ]
                    .spacing(4.0 * theme.scale)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .on_press(CustomEditorMessage::SelectItem(idx))
                .padding([8.0 * theme.scale, 12.0 * theme.scale])
                .width(Length::Fill)
                .style(solid_btn(item_bg, item_bc, item_bw, 6.0));
                list_col = list_col.push(select_btn);
            }
        }

        let left_pane = container(
            column![
                text(format!("CUSTOM MODULES ({})", settings.custom_modules.len()))
                    .size(fs_sm)
                    .bold()
                    .color(suc_col),
                scrollable(list_col).height(Length::Fill).width(Length::Fill),
            ]
            .spacing(8.0 * theme.scale),
        )
        .width(Length::FillPortion(4))
        .height(Length::Fill);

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

        let chip_btn = |lbl: &'static str, msg: CustomEditorMessage, col: iced::Color| {
            button(text(lbl).size(fs_xs).bold().color(col))
                .on_press(msg)
                .padding([4.0 * theme.scale, 10.0 * theme.scale])
                .style(solid_btn(bg_col, col, 1.0, 4.0))
        };

        let mut form_col = column![
            row![
                text(if self.editing_idx.is_some() {
                    "EDIT MODULE"
                } else {
                    "NEW MODULE"
                })
                .size(fs_sm)
                .bold()
                .color(suc_col),
                iced::widget::space::horizontal(),
                chip_btn(exec_mode_lbl, CustomEditorMessage::ToggleExecMode, text_col),
                chip_btn(json_lbl, CustomEditorMessage::ToggleJsonOutput, text_col),
                chip_btn(open_mode_lbl, CustomEditorMessage::CycleOpenMode, suc_col),
            ]
            .spacing(6.0 * theme.scale)
            .align_y(Alignment::Center),
            text("Name:").size(fs_xs).color(muted_col),
            text_input("e.g. VPN Status, Audio Bars, Updates", &self.draft_name)
                .id(CUSTOM_EDITOR_NAME_ID)
                .on_input(CustomEditorMessage::NameChanged)
                .on_submit(CustomEditorMessage::SaveItem)
                .padding(8.0 * theme.scale)
                .size(fs_sm),
            text("Bar Command (stdout lines for Stream; stdout/JSON for Poll):")
                .size(fs_xs)
                .color(muted_col),
            text_input("e.g. echo \"VPN On\"  or  streaming script", &self.draft_exec)
                .on_input(CustomEditorMessage::ExecChanged)
                .on_submit(CustomEditorMessage::SaveItem)
                .font(iced::Font::MONOSPACE)
                .padding(8.0 * theme.scale)
                .size(fs_sm),
            row![
                text("Poll (ms):").size(fs_xs).color(muted_col),
                text_input("2000", &self.draft_poll_ms)
                    .on_input(CustomEditorMessage::PollMsChanged)
                    .padding(6.0 * theme.scale)
                    .size(fs_xs)
                    .width(Length::Fixed(90.0 * theme.scale)),
                text("Fixed Width (px):").size(fs_xs).color(muted_col),
                text_input("auto", &self.draft_fixed_width)
                    .on_input(CustomEditorMessage::FixedWidthChanged)
                    .padding(6.0 * theme.scale)
                    .size(fs_xs)
                    .width(Length::Fixed(80.0 * theme.scale)),
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center),
            row![
                text("Left Click Cmd:").size(fs_xs).color(muted_col).width(Length::Fixed(110.0 * theme.scale)),
                text_input("optional command (when Click: Run Cmd)", &self.draft_left_click_cmd)
                    .on_input(CustomEditorMessage::LeftClickCmdChanged)
                    .font(iced::Font::MONOSPACE)
                    .padding(6.0 * theme.scale)
                    .size(fs_xs)
                    .width(Length::Fill),
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center),
            row![
                text("Right Click Cmd:").size(fs_xs).color(muted_col).width(Length::Fixed(110.0 * theme.scale)),
                text_input("optional right-click shell command", &self.draft_right_click_cmd)
                    .on_input(CustomEditorMessage::RightClickCmdChanged)
                    .font(iced::Font::MONOSPACE)
                    .padding(6.0 * theme.scale)
                    .size(fs_xs)
                    .width(Length::Fill),
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center),
            row![
                text("Body Cmd:").size(fs_xs).color(muted_col).width(Length::Fixed(110.0 * theme.scale)),
                text_input("optional tooltip/overlay body command", &self.draft_body_cmd)
                    .on_input(CustomEditorMessage::BodyCmdChanged)
                    .font(iced::Font::MONOSPACE)
                    .padding(6.0 * theme.scale)
                    .size(fs_xs)
                    .width(Length::Fill),
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center),
        ]
        .spacing(8.0 * theme.scale);

        if self.draft_open_mode == CustomOpenMode::Overlay {
            form_col = form_col
                .push(
                    row![
                        text("Input Prompt:").size(fs_xs).color(muted_col).width(Length::Fixed(110.0 * theme.scale)),
                        text_input("optional search/input placeholder", &self.draft_input_prompt)
                            .on_input(CustomEditorMessage::InputPromptChanged)
                            .padding(6.0 * theme.scale)
                            .size(fs_xs)
                            .width(Length::Fill),
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center),
                )
                .push(
                    row![
                        text("Input Cmd:").size(fs_xs).color(muted_col).width(Length::Fixed(110.0 * theme.scale)),
                        text_input("optional cmd using $1 / $MBS_INPUT (blank = filter list)", &self.draft_input_cmd)
                            .on_input(CustomEditorMessage::InputCmdChanged)
                            .font(iced::Font::MONOSPACE)
                            .padding(6.0 * theme.scale)
                            .size(fs_xs)
                            .width(Length::Fill),
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center),
                )
                .push(
                    row![
                        text("List Cmd:").size(fs_xs).color(muted_col).width(Length::Fixed(110.0 * theme.scale)),
                        text_input("optional cmd outputting one row per line", &self.draft_list_cmd)
                            .on_input(CustomEditorMessage::ListCmdChanged)
                            .font(iced::Font::MONOSPACE)
                            .padding(6.0 * theme.scale)
                            .size(fs_xs)
                            .width(Length::Fill),
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center),
                )
                .push(
                    row![
                        text("On Select Cmd:").size(fs_xs).color(muted_col).width(Length::Fixed(110.0 * theme.scale)),
                        text_input("cmd run with selected line as $1 / $MBS_INPUT", &self.draft_list_action_cmd)
                            .on_input(CustomEditorMessage::ListActionCmdChanged)
                            .font(iced::Font::MONOSPACE)
                            .padding(6.0 * theme.scale)
                            .size(fs_xs)
                            .width(Length::Fill),
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(Alignment::Center),
                );
        }

        form_col = form_col.push(
            row![
                text(format!("BUTTONS ({})", self.draft_buttons.len()))
                    .size(fs_xs)
                    .bold()
                    .color(suc_col),
                iced::widget::space::horizontal(),
                chip_btn("+ Add Button", CustomEditorMessage::AddButton, suc_col),
            ]
            .align_y(Alignment::Center),
        );

        for (i, db) in self.draft_buttons.iter().enumerate() {
            form_col = form_col.push(
                container(
                    column![
                        row![
                            text_input("Button label (e.g. Toggle or On|Off)", &db.label)
                                .on_input(move |s| CustomEditorMessage::ButtonLabelChanged(i, s))
                                .padding(6.0 * theme.scale)
                                .size(fs_xs)
                                .width(Length::Fill),
                            button(text("✕").size(fs_xs).bold().color(danger_col))
                                .on_press(CustomEditorMessage::RemoveButton(i))
                                .padding([4.0 * theme.scale, 8.0 * theme.scale])
                                .style(flat_btn),
                        ]
                        .spacing(8.0 * theme.scale),
                        text_input("Cmd / If OK", &db.command)
                            .on_input(move |s| CustomEditorMessage::ButtonCmdChanged(i, s))
                            .font(iced::Font::MONOSPACE)
                            .padding(6.0 * theme.scale)
                            .size(fs_xs),
                        text_input("Else / If Fail (optional)", &db.else_command)
                            .on_input(move |s| CustomEditorMessage::ButtonElseChanged(i, s))
                            .font(iced::Font::MONOSPACE)
                            .padding(6.0 * theme.scale)
                            .size(fs_xs),
                    ]
                    .spacing(6.0 * theme.scale),
                )
                .padding(8.0 * theme.scale)
                .width(Length::Fill)
                .style(bordered_box(bg_col, border_col, 1.0, 6.0)),
            );
        }

        if let Some(ref res) = self.test_result {
            let sev_col = match res.severity {
                ReadoutSeverity::Danger => danger_col,
                ReadoutSeverity::Warning => warn_col,
                ReadoutSeverity::Success => suc_col,
                ReadoutSeverity::Normal => text_col,
            };
            form_col = form_col.push(
                text(format!("Preview: {:?}", res.bar_text))
                    .size(fs_xs)
                    .font(iced::Font::MONOSPACE)
                    .color(sev_col),
            );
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

        form_col = form_col.push(
            row![
                button(text("▶ Test").size(fs_sm).bold().color(text_col))
                    .on_press(CustomEditorMessage::TestCurrent)
                    .padding([6.0 * theme.scale, 12.0 * theme.scale])
                    .style(solid_btn(bg_col, border_col, 1.0, 4.0)),
                iced::widget::space::horizontal(),
                button(text(save_label).size(fs_sm).bold().color(bg_col))
                    .on_press(CustomEditorMessage::SaveItem)
                    .padding([6.0 * theme.scale, 16.0 * theme.scale])
                    .style(solid_btn(suc_col, suc_col, 1.0, 4.0)),
            ]
            .align_y(Alignment::Center),
        );

        let right_pane = container(scrollable(form_col).height(Length::Fill).width(Length::Fill))
            .padding(16.0 * theme.scale)
            .width(Length::FillPortion(6))
            .height(Length::Fill)
            .style(bordered_box(surf_col, border_col, 1.5, 6.0));

        let body_row = container(
            row![left_pane, right_pane]
                .spacing(16.0 * theme.scale)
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
            text("Use Fixed Width for streaming modules  •  Bind overlays with --toggle custom:<slug>")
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

        angled_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            bg_col,
            border_col,
            theme.border_width,
            column![header_row, body_row, footer_row]
                .spacing(12.0 * theme.scale)
                .padding(Padding {
                    top: 20.0,
                    right: 0.0,
                    bottom: 20.0,
                    left: 0.0,
                }),
        )
    }
}
