use iced::widget::{column, container, row, text, text_input};
use iced::{Alignment, Element, Length};

use crate::libraries::backend::custom::CustomModuleStatus;
use crate::libraries::config::settings::{
    parse_test_cycle, CustomExecMode, CustomModuleDef, CustomOpenMode, CustomTestItem,
    ShellSettings,
};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::{overlay_input_style, shell_font, TextExt};
use crate::overlays::editor_shell::{self, ButtonEdit, DraftButton, EditorDraft};
use crate::overlays::file_browser::{self, FileBrowser, FileBrowserKind};

pub const CUSTOM_EDITOR_NAME_ID: &str = "custom_editor_name";

/// Append one picked image to the pipe-separated test cycle.
fn append_test_cycle_image(cycle: &mut String, path: &std::path::Path) {
    let entry = format!("image:{}", path.to_string_lossy());
    let current = cycle.trim();
    if current.is_empty() {
        *cycle = entry;
    } else if current.ends_with('|') {
        *cycle = format!("{} {}", current, entry);
    } else {
        *cycle = format!("{} | {}", current, entry);
    }
}

#[derive(Debug, Clone)]
pub enum CustomEditorMessage {
    SelectItem(usize),
    NewItem,
    NameChanged(String),
    ExecChanged(String),
    ToggleExecMode,
    PollMsChanged(String),
    TestCycleChanged(String),
    TestCycleBrowse,
    TestCycleBrowseNavigate(std::path::PathBuf),
    TestCycleBrowseQuery(String),
    TestCycleBrowseCancel,
    TestCycleImagePicked(std::path::PathBuf),
    ToggleJsonOutput,
    ToggleSpanRows,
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
    pub draft_span_rows: bool,
    pub draft_fixed_width: String,
    pub draft_test_cycle: String,
    pub browser: FileBrowser,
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

    fn on_button_edit(&mut self) {
        self.error = None;
        self.test_result = None;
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
            draft_span_rows: false,
            draft_fixed_width: String::new(),
            draft_test_cycle: String::new(),
            browser: FileBrowser::default(),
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
        self.draft_span_rows = item.span_rows;
        self.draft_fixed_width = item
            .fixed_width_px
            .map(|w| w.to_string())
            .unwrap_or_default();
        self.draft_test_cycle = item.test_cycle.clone();
        self.browser.close();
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
            test_cycle: self.draft_test_cycle.trim().to_string(),
            span_rows: self.draft_span_rows,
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
                self.test_result = None;
            }
            CustomEditorMessage::ToggleExecMode => {
                self.draft_exec_mode = match self.draft_exec_mode {
                    CustomExecMode::Poll => CustomExecMode::Stream,
                    CustomExecMode::Stream => CustomExecMode::Poll,
                };
                self.test_result = None;
            }
            CustomEditorMessage::PollMsChanged(s) => {
                self.draft_poll_ms = s;
                self.error = None;
            }
            CustomEditorMessage::TestCycleChanged(s) => {
                self.draft_test_cycle = s;
                self.error = None;
            }
            CustomEditorMessage::TestCycleBrowse => {
                let start = parse_test_cycle(&self.draft_test_cycle)
                    .into_iter()
                    .rev()
                    .find_map(|item| match item {
                        CustomTestItem::Image(raw) => file_browser::start_dir_for_path(&raw),
                        CustomTestItem::Text(_) => None,
                    })
                    .or_else(|| dirs::picture_dir().filter(|p| p.is_dir()))
                    .or_else(dirs::home_dir)
                    .unwrap_or_else(|| std::path::PathBuf::from("/"));
                self.browser.open(FileBrowserKind::CustomImage, start);
            }
            CustomEditorMessage::TestCycleBrowseNavigate(dir) => {
                self.browser.navigate(FileBrowserKind::CustomImage, dir);
            }
            CustomEditorMessage::TestCycleBrowseQuery(query) => {
                self.browser.set_query(FileBrowserKind::CustomImage, query);
            }
            CustomEditorMessage::TestCycleBrowseCancel => self.browser.close(),
            CustomEditorMessage::TestCycleImagePicked(path) => {
                self.browser.close();
                append_test_cycle_image(&mut self.draft_test_cycle, &path);
                self.error = None;
            }
            CustomEditorMessage::ToggleJsonOutput => {
                self.draft_json_output = !self.draft_json_output;
                self.test_result = None;
            }
            CustomEditorMessage::ToggleSpanRows => {
                self.draft_span_rows = !self.draft_span_rows;
            }
            CustomEditorMessage::FixedWidthChanged(s) => {
                self.draft_fixed_width = s;
                self.error = None;
            }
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
                    settings.remove_custom_module_references(&removed.id);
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

        if self.browser.is_open() {
            if let Some(browser_el) = file_browser::view(
                &self.browser,
                FileBrowserKind::CustomImage,
                "🖼 PICK TEST CYCLE IMAGE",
                "Click to Add Image",
                theme,
                settings.overlay.overlay_cut,
                Msg::TestCycleBrowseNavigate,
                Msg::TestCycleImagePicked,
                Msg::TestCycleBrowseQuery,
                Msg::TestCycleBrowseCancel,
                None,
            ) {
                let pane = container(browser_el)
                    .width(Length::FillPortion(6))
                    .height(Length::Fill)
                    .clip(true);
                return editor_shell::card(
                    header,
                    left,
                    pane.into(),
                    "Search below the current folder  •  Click a file to add it to Test Cycle",
                    &l,
                );
            }
        }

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
        let rows_lbl = if self.draft_span_rows {
            "Rows: Both"
        } else {
            "Rows: One"
        };

        let chip = |label, msg, col| editor_shell::chip(label, msg, col, col, &l);
        let mut form_col = column![
            editor_shell::form_header(
                if self.editing_idx.is_some() {
                    "EDIT MODULE"
                } else {
                    "NEW MODULE"
                },
                vec![
                    chip(exec_mode_lbl, Msg::ToggleExecMode, l.text),
                    chip(json_lbl, Msg::ToggleJsonOutput, l.text),
                    chip(rows_lbl, Msg::ToggleSpanRows, l.text),
                    chip(open_mode_lbl, Msg::CycleOpenMode, l.success),
                ],
                &l,
            ),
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
                text("Poll (ms):")
                    .size(l.fs_xs)
                    .color(l.muted)
                    .wrapping(iced::widget::text::Wrapping::None),
                text_input("2000", &self.draft_poll_ms)
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(Msg::PollMsChanged)
                    .padding(6.0 * scale)
                    .size(l.fs_xs)
                    .width(Length::Fixed((90.0 * scale).max(l.fs_xs * 4.5)))
                    .style(overlay_input_style(l.theme)),
                text("Fixed Width (px):")
                    .size(l.fs_xs)
                    .color(l.muted)
                    .wrapping(iced::widget::text::Wrapping::None),
                text_input("auto", &self.draft_fixed_width)
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(Msg::FixedWidthChanged)
                    .padding(6.0 * scale)
                    .size(l.fs_xs)
                    .width(Length::Fixed((80.0 * scale).max(l.fs_xs * 4.0)))
                    .style(overlay_input_style(l.theme)),
            ]
            .spacing(8.0 * scale)
            .align_y(Alignment::Center),
        ]
        .spacing(8.0 * scale);

        form_col = form_col
            .push(editor_shell::field_row(
                "Test Cycle:",
                row![
                    text_input("text or image — use Pick Image", &self.draft_test_cycle)
                        .font(iced::Font::MONOSPACE)
                        .on_input(Msg::TestCycleChanged)
                        .padding(6.0 * l.scale)
                        .size(l.fs_xs)
                        .width(Length::Fill)
                        .style(overlay_input_style(l.theme)),
                    editor_shell::chip(
                        "🖼 Pick Image",
                        Msg::TestCycleBrowse,
                        l.success,
                        l.success,
                        &l,
                    ),
                ]
                .spacing(6.0 * l.scale)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .into(),
                110.0,
                &l,
            ))
            .push(
                text("Loops in the bar, one item per Poll (ms). Use Pick Image to search for files, or type text with | between items. Empty = off.")
                    .size(l.fs_xs)
                    .color(l.muted),
            )
            .push(
                text("Rows: Both makes the module use both bar rows on the left or right side.")
                    .size(l.fs_xs)
                    .color(l.muted),
            )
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

#[cfg(test)]
mod tests {
    use super::{append_test_cycle_image, CustomEditorMessage, CustomEditorOverlay};
    use crate::libraries::config::settings::ShellSettings;

    #[test]
    fn picked_image_appends_to_test_cycle() {
        let path = std::path::PathBuf::from("/tmp/flame.gif");
        let mut cycle = String::new();
        append_test_cycle_image(&mut cycle, &path);
        assert_eq!(cycle, "image:/tmp/flame.gif");

        cycle = "Hello".into();
        append_test_cycle_image(&mut cycle, &path);
        assert_eq!(cycle, "Hello | image:/tmp/flame.gif");

        cycle = "Hello | ".into();
        append_test_cycle_image(&mut cycle, &path);
        assert_eq!(cycle, "Hello | image:/tmp/flame.gif");
    }

    #[test]
    fn image_pick_closes_browser_and_keeps_draft_until_save() {
        let mut ov = CustomEditorOverlay::empty();
        let mut settings = ShellSettings::default();
        let path = std::path::PathBuf::from("/tmp/flame.gif");
        ov.draft_name = "Flame".into();
        ov.update(
            CustomEditorMessage::TestCycleImagePicked(path),
            &mut settings,
        );
        assert_eq!(ov.draft_test_cycle, "image:/tmp/flame.gif");
        assert!(!ov.browser.is_open());
        assert!(settings.modules.custom_modules.is_empty());
    }
}
