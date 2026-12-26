use iced::widget::{button, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length};

use crate::libraries::config::settings::{CustomModuleDef, ShellSettings};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    hex_insets, inset_row, themed_hex_card, ShapeBox, ShapeType,
};
use crate::libraries::style::{
    box_cut, close_button, flat_btn, hex_box, hex_button, inset_x, inset_y, overlay_input_padding,
    overlay_input_style, overlay_scroll_style, shell_font, TextExt,
};

pub const CUSTOM_OVERLAY_INPUT_ID: &str = "custom_overlay_input";

#[derive(Debug, Clone)]
pub enum CustomOverlayMessage {
    Loaded {
        body: String,
        items: Vec<String>,
        err: Option<String>,
    },
    Refresh,
    InputChanged(String),
    InputSubmit,
    InputDone(Result<String, String>),
    SelectListItem(usize),
    SelectNext,
    SelectPrev,
    ActivateSelected,
    ListActionDone(Result<String, String>),
    PressButton(usize),
    ButtonDone(Option<String>),
    OpenEditor,
    Refocus,
    Dismiss,
}

pub struct CustomModuleOverlay {
    pub module_id: String,
    pub def: Option<CustomModuleDef>,
    pub body_text: String,
    pub list_items: Vec<String>,
    pub selected_idx: Option<usize>,
    pub input_text: String,
    pub active_btn: Option<usize>,
    pub is_loading: bool,
    pub status: Option<String>,
    pub error: Option<String>,
}

impl Default for CustomModuleOverlay {
    fn default() -> Self {
        Self::empty()
    }
}

impl CustomModuleOverlay {
    pub fn empty() -> Self {
        Self {
            module_id: String::new(),
            def: None,
            body_text: String::new(),
            list_items: Vec::new(),
            selected_idx: None,
            input_text: String::new(),
            active_btn: None,
            is_loading: false,
            status: None,
            error: None,
        }
    }

    pub fn new(module_id: &str, settings: &ShellSettings) -> Self {
        let def = settings.custom_module(module_id).cloned();
        let has_content = def.as_ref().is_some_and(|d| {
            d.body_cmd.as_deref().is_some_and(|s| !s.trim().is_empty())
                || d.list_cmd.as_deref().is_some_and(|s| !s.trim().is_empty())
                || !d.exec.trim().is_empty()
        });
        Self {
            module_id: module_id.to_string(),
            def,
            body_text: String::new(),
            list_items: Vec::new(),
            selected_idx: None,
            input_text: String::new(),
            active_btn: None,
            is_loading: has_content,
            status: None,
            error: None,
        }
    }

    fn has_cmd(&self, field: impl Fn(&CustomModuleDef) -> Option<&str>) -> bool {
        self.def
            .as_ref()
            .and_then(field)
            .is_some_and(|s| !s.trim().is_empty())
    }

    pub fn has_input(&self) -> bool {
        self.has_cmd(|d| d.input_prompt.as_deref())
    }

    pub fn has_input_cmd(&self) -> bool {
        self.has_cmd(|d| d.input_cmd.as_deref())
    }

    pub fn has_list(&self) -> bool {
        self.has_cmd(|d| d.list_cmd.as_deref())
    }

    /// Move the list selection forward or backward through the visible rows.
    fn step_selection(&mut self, forward: bool) {
        let vis: Vec<usize> = self.filtered_items().into_iter().map(|(i, _)| i).collect();
        let cur = self
            .selected_idx
            .and_then(|s| vis.iter().position(|&i| i == s));
        if let Some(p) = crate::libraries::util::step_wrap(cur, vis.len(), forward) {
            self.selected_idx = Some(vis[p]);
        }
    }

    pub fn filtered_items(&self) -> Vec<(usize, &String)> {
        let q = if self.has_input() && !self.has_input_cmd() {
            self.input_text.trim()
        } else {
            ""
        };
        self.list_items
            .iter()
            .enumerate()
            .filter(|(_, s)| crate::libraries::util::contains_ignore_case(s, q))
            .collect()
    }

    pub fn update(&mut self, message: CustomOverlayMessage) {
        match message {
            CustomOverlayMessage::Loaded { body, items, err } => {
                self.is_loading = false;
                self.body_text = body;
                self.list_items = items;
                self.selected_idx = if self.list_items.is_empty() {
                    None
                } else {
                    Some(0)
                };
                self.error = err;
            }
            CustomOverlayMessage::Refresh => {
                self.is_loading = true;
                self.error = None;
            }
            CustomOverlayMessage::InputChanged(s) => {
                self.input_text = s;
                if !self.has_input_cmd() && self.has_list() {
                    let vis = self.filtered_items();
                    self.selected_idx = vis.first().map(|(i, _)| *i);
                }
            }
            CustomOverlayMessage::InputDone(res) => match res {
                Ok(out) => {
                    self.error = None;
                    if !out.is_empty() {
                        self.body_text = out;
                    }
                    self.status = Some("Command finished".into());
                }
                Err(e) => self.error = Some(e),
            },
            CustomOverlayMessage::SelectNext => self.step_selection(true),
            CustomOverlayMessage::SelectPrev => self.step_selection(false),
            CustomOverlayMessage::SelectListItem(idx) => {
                self.selected_idx = Some(idx);
            }
            CustomOverlayMessage::ListActionDone(res) => match res {
                Ok(out) => {
                    self.error = None;
                    if !out.is_empty() {
                        self.body_text = out;
                    }
                }
                Err(e) => self.error = Some(e),
            },
            CustomOverlayMessage::ButtonDone(err) => {
                self.active_btn = None;
                self.error = err;
            }
            CustomOverlayMessage::InputSubmit
            | CustomOverlayMessage::ActivateSelected
            | CustomOverlayMessage::PressButton(_)
            | CustomOverlayMessage::OpenEditor
            | CustomOverlayMessage::Refocus
            | CustomOverlayMessage::Dismiss => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, CustomOverlayMessage> {
        let (win_w, win_h) = settings.get_window_size(&self.module_id, 780, 580);
        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let (header_inset, body_inset, footer_inset) = hex_insets(cut_f, angle_deg, win_w, win_h);

        let fs = theme.font_size_overlay as f32;
        let fs_sm = (fs * 0.85).max(11.0);
        let bg_col = theme.background;
        let surf_col = theme.surface_alt;
        let border_col = theme.border;
        let text_col = theme.text;
        let muted_col = theme.muted;
        let suc_col = theme.success;
        let danger_col = theme.danger;
        let focus_col = theme.focus;
        let cut = box_cut(theme.scale);

        let title = self
            .def
            .as_ref()
            .map(|d| d.name.to_uppercase())
            .unwrap_or_else(|| "CUSTOM MODULE".to_string());

        let header_row = inset_row(
            row![
                text(title).size(fs * 1.1).bold().color(text_col),
                iced::widget::space::horizontal(),
                hex_button(
                    text("⚙ Edit").size(fs_sm).bold().color(text_col),
                    Some(CustomOverlayMessage::OpenEditor),
                    surf_col,
                    border_col,
                    1.0,
                    cut,
                    iced::Padding::from([4.0 * theme.scale, 10.0 * theme.scale]),
                    Length::Shrink,
                ),
                hex_button(
                    text("↻").size(fs).bold().color(suc_col),
                    Some(CustomOverlayMessage::Refresh),
                    surf_col,
                    suc_col,
                    1.0,
                    cut,
                    iced::Padding::from([4.0 * theme.scale, 10.0 * theme.scale]),
                    Length::Shrink,
                ),
                close_button(
                    CustomOverlayMessage::Dismiss,
                    fs,
                    [4.0 * theme.scale, 10.0 * theme.scale],
                    danger_col,
                ),
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center),
            header_inset,
        );

        let mut body_col = column![]
            .spacing(12.0 * theme.scale)
            .width(Length::Fill)
            .height(Length::Fill);

        if let Some(ref def) = self.def {
            if let Some(prompt) = def.input_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
                let on_sub = if self.has_input_cmd() {
                    CustomOverlayMessage::InputSubmit
                } else {
                    CustomOverlayMessage::ActivateSelected
                };
                body_col = body_col.push(
                    text_input(prompt, &self.input_text)
                        .id(CUSTOM_OVERLAY_INPUT_ID)
                        .font(shell_font(iced::font::Weight::Normal))
                        .on_input(CustomOverlayMessage::InputChanged)
                        .on_submit(on_sub)
                        .padding(overlay_input_padding(theme))
                        .size(fs)
                        .style(overlay_input_style(theme)),
                );
            }

            if self.is_loading {
                body_col = body_col.push(text("Loading...").size(fs_sm).color(muted_col));
            } else {
                let filtered = self.filtered_items();
                if self.has_list() {
                    let mut list_col = column![].spacing(6.0 * theme.scale).width(Length::Fill);
                    if filtered.is_empty() {
                        list_col =
                            list_col.push(text("(no matching items)").size(fs_sm).color(muted_col));
                    } else {
                        for (idx, line) in filtered.into_iter().take(200) {
                            let is_sel = self.selected_idx == Some(idx);
                            let r_bg = if is_sel { surf_col } else { bg_col };
                            let r_bc = if is_sel { focus_col } else { border_col };
                            let r_bw = if is_sel { 2.0 } else { 1.0 };
                            let row_text = container(
                                text(line)
                                    .size(fs_sm)
                                    .font(iced::Font::MONOSPACE)
                                    .color(text_col),
                            )
                            .padding([8.0 * theme.scale, 12.0 * theme.scale])
                            .width(Length::Fill);
                            let row_shape = ShapeBox::new()
                                .shape(ShapeType::Hexagon { cut })
                                .background(r_bg)
                                .border(r_bc, r_bw)
                                .size(Length::Fill, Length::Fill);
                            list_col = list_col.push(
                                button(
                                    Stack::new()
                                        .push(row_text)
                                        .push_under(row_shape.view()),
                                )
                                .on_press(CustomOverlayMessage::SelectListItem(idx))
                                .padding(0.0)
                                .width(Length::Fill)
                                .style(flat_btn),
                            );
                        }
                    }
                    body_col = body_col.push(
                        scrollable(list_col)
                            .id(iced::widget::Id::new("custom_overlay_list"))
                            .style(overlay_scroll_style(theme))
                            .height(Length::Fill)
                            .width(Length::Fill),
                    );
                }

                if !self.body_text.trim().is_empty() {
                    let out_box = hex_box(
                        scrollable(
                            text(&self.body_text)
                                .size(fs_sm)
                                .font(iced::Font::MONOSPACE)
                                .color(text_col)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        )
                        .style(overlay_scroll_style(theme))
                        .height(if self.has_list() {
                            Length::Fixed(160.0 * theme.scale)
                        } else {
                            Length::Fill
                        })
                        .width(Length::Fill),
                        surf_col,
                        border_col,
                        1.0,
                        cut,
                        iced::Padding::from([
                            12.0 * theme.scale,
                            12.0 * theme.scale,
                        ]),
                        Length::Fill,
                        if self.has_list() {
                            Length::Fixed(184.0 * theme.scale)
                        } else {
                            Length::Fill
                        },
                    );
                    body_col = body_col.push(out_box);
                }
            }

            if !def.buttons.is_empty() {
                let mut btns_row = row![].spacing(8.0 * theme.scale).align_y(Alignment::Center);
                for (i, b) in def.buttons.iter().enumerate() {
                    let lbl = if self.active_btn == Some(i) {
                        "Working...".to_string()
                    } else {
                        b.label
                            .split('|')
                            .next()
                            .unwrap_or(&b.label)
                            .trim()
                            .to_string()
                    };
                    btns_row = btns_row.push(hex_button(
                        text(lbl).size(fs_sm).bold().color(text_col),
                        Some(CustomOverlayMessage::PressButton(i)),
                        surf_col,
                        text_col,
                        1.0,
                        cut,
                        iced::Padding::from([6.0 * theme.scale, 14.0 * theme.scale]),
                        Length::Shrink,
                    ));
                }
                body_col = body_col.push(btns_row.wrap());
            }
        } else {
            body_col = body_col.push(
                text(format!("Custom module {:?} not found.", self.module_id))
                    .size(fs)
                    .color(danger_col),
            );
        }

        if let Some(ref err) = self.error {
            body_col = body_col.push(text(format!("⚠ {}", err)).size(fs_sm).color(danger_col));
        } else if let Some(ref st) = self.status {
            body_col = body_col.push(text(st).size(fs_sm).color(suc_col));
        }

        let body_container = container(body_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(inset_x(body_inset));

        let footer_row = inset_row(
            text("ESC to dismiss")
                .size(fs_sm * 0.85)
                .color(muted_col)
                .align_x(Alignment::Center),
            footer_inset,
        );

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![header_row, body_container, footer_row]
                .spacing(12.0 * theme.scale)
                .padding(inset_y(20.0)),
        )
    }
}
