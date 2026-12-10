//! Shared chrome for the module editors. Both `custom_editor` and
//! `unified_editor` render the same shape: a draft list on the left, a form on
//! the right, inside the angled hex card with a header and footer row.

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length};

use crate::libraries::config::settings::{ShellSettings, UnifiedButton};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{hex_insets, themed_hex_card};
use crate::libraries::style::{TextExt, bordered_box, flat_btn, inset_top_bottom, inset_x, solid_btn};

/// Button draft shared by both editors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftButton {
    pub label: String,
    pub command: String,
    pub else_command: String,
}

impl DraftButton {
    pub fn new(
        label: impl Into<String>,
        command: impl Into<String>,
        else_command: Option<String>,
    ) -> Self {
        Self {
            label: label.into(),
            command: command.into(),
            else_command: else_command.unwrap_or_default(),
        }
    }
}

/// Turns draft buttons into settings buttons, reporting the first validation
/// error with the call site's own placeholder hints.
pub fn draft_buttons_to_unified(
    drafts: &[DraftButton],
    ok_hint: &str,
    fail_hint: &str,
) -> Result<Vec<UnifiedButton>, String> {
    drafts
        .iter()
        .enumerate()
        .map(|(i, db)| {
            UnifiedButton::from_draft(
                i,
                &db.label,
                &db.command,
                &db.else_command,
                ok_hint,
                fail_hint,
            )
        })
        .collect()
}

/// Moves the item at `idx` up or down and keeps the selection on it.
/// Returns whether the list actually changed (so callers only save then).
pub fn move_item<T>(items: &mut [T], editing: &mut Option<usize>, idx: usize, up: bool) -> bool {
    let other = if up {
        match idx.checked_sub(1) {
            Some(prev) => prev,
            None => return false,
        }
    } else {
        idx + 1
    };
    if other >= items.len() {
        return false;
    }
    items.swap(idx, other);
    if *editing == Some(idx) {
        *editing = Some(other);
    } else if *editing == Some(other) {
        *editing = Some(idx);
    }
    true
}

/// Fixes the selection after removing `idx`. Returns true when the removed
/// item was the one being edited, so the caller can clear the draft.
pub fn after_remove(editing: &mut Option<usize>, idx: usize) -> bool {
    match *editing {
        Some(cur) if cur == idx => {
            *editing = None;
            true
        }
        Some(cur) if cur > idx => {
            *editing = Some(cur - 1);
            false
        }
        _ => false,
    }
}

/// Window geometry, insets, font sizes and palette for one editor frame.
pub struct EditorLayout<'a> {
    pub theme: &'a ShellTheme,
    pub win_w: f32,
    pub win_h: f32,
    pub cut: f32,
    pub angle: f32,
    pub header_inset: f32,
    pub body_inset: f32,
    pub footer_inset: f32,
    pub scale: f32,
    pub fs: f32,
    pub fs_sm: f32,
    pub fs_xs: f32,
    pub bg: Color,
    pub surf: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub success: Color,
    pub danger: Color,
    pub warning: Color,
    pub focus: Color,
}

impl<'a> EditorLayout<'a> {
    pub fn new(
        settings: &ShellSettings,
        theme: &'a ShellTheme,
        id: &str,
        default_w: u32,
        default_h: u32,
    ) -> Self {
        let (win_w, win_h) = settings.get_window_size(id, default_w, default_h);
        let (cut, angle) = (theme.overlay_cut, theme.overlay_angle);
        let (header_inset, body_inset, footer_inset) = hex_insets(cut, angle, win_w, win_h);
        let fs = theme.font_size_overlay as f32;
        Self {
            theme,
            win_w,
            win_h,
            cut,
            angle,
            header_inset,
            body_inset,
            footer_inset,
            scale: theme.scale,
            fs,
            fs_sm: (fs * 0.82).max(11.0),
            fs_xs: (fs * 0.72).max(10.0),
            bg: theme.background,
            surf: theme.surface_alt,
            border: theme.border,
            text: theme.text,
            muted: theme.muted,
            success: theme.success,
            danger: theme.danger,
            warning: theme.warning,
            focus: theme.focus,
        }
    }
}

/// Title, "+ New Module" and close buttons on the angled top edge.
pub fn header<'a, M: Clone + 'a>(
    title: impl Into<String>,
    new_msg: M,
    dismiss_msg: M,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    container(
        row![
            text(title.into()).size(l.fs * 1.1).bold().color(l.text),
            iced::widget::space::horizontal(),
            chip("+ New Module", new_msg, l.success, l.success, l),
            button(text("✕").size(l.fs).bold().color(l.danger))
                .on_press(dismiss_msg)
                .padding([4.0 * scale, 10.0 * scale])
                .style(flat_btn),
        ]
        .spacing(8.0 * scale)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(inset_x(l.header_inset))
    .into()
}

/// One selectable row in the left-hand draft list.
pub struct DraftRow<'a, M> {
    pub info: Element<'a, M>,
    pub selected: bool,
    pub select: M,
    pub up: M,
    pub down: M,
    pub delete: M,
}

/// Left pane: heading, scrollable draft rows with up/down/delete controls.
pub fn draft_list<'a, M: Clone + 'a>(
    heading: impl Into<String>,
    empty_text: &'a str,
    rows: Vec<DraftRow<'a, M>>,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    let mut list_col = column![].spacing(8.0 * scale).width(Length::Fill);
    if rows.is_empty() {
        list_col = list_col.push(
            container(
                text(empty_text)
                    .size(l.fs_sm)
                    .color(l.muted)
                    .align_x(Alignment::Center),
            )
            .padding(20.0 * scale)
            .width(Length::Fill)
            .center_x(Length::Fill),
        );
    } else {
        for r in rows {
            let (item_bg, item_bc, item_bw) = if r.selected {
                (l.surf, l.focus, 2.0)
            } else {
                (l.bg, l.border, 1.0)
            };
            let row_btn = button(
                row![
                    r.info,
                    button(text("▲").size(l.fs_xs).color(l.text))
                        .on_press(r.up)
                        .padding([2.0 * scale, 6.0 * scale])
                        .style(flat_btn),
                    button(text("▼").size(l.fs_xs).color(l.text))
                        .on_press(r.down)
                        .padding([2.0 * scale, 6.0 * scale])
                        .style(flat_btn),
                    button(text("✕").size(l.fs_sm).bold().color(l.danger))
                        .on_press(r.delete)
                        .padding([2.0 * scale, 6.0 * scale])
                        .style(flat_btn),
                ]
                .spacing(4.0 * scale)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .on_press(r.select)
            .padding([8.0 * scale, 12.0 * scale])
            .width(Length::Fill)
            .style(solid_btn(item_bg, item_bc, item_bw, 6.0));
            list_col = list_col.push(row_btn);
        }
    }

    container(
        column![
            text(heading.into()).size(l.fs_sm).bold().color(l.success),
            scrollable(list_col).height(Length::Fill).width(Length::Fill),
        ]
        .spacing(8.0 * scale),
    )
    .width(Length::FillPortion(4))
    .height(Length::Fill)
    .into()
}

/// Small pill button used for the editors' toggles and "+ Add" actions.
pub fn chip<'a, M: Clone + 'a>(
    label: impl Into<String>,
    msg: M,
    color: Color,
    border: Color,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    button(text(label.into()).size(l.fs_xs).bold().color(color))
        .on_press(msg)
        .padding([4.0 * l.scale, 10.0 * l.scale])
        .style(solid_btn(l.bg, border, 1.0, 4.0))
        .into()
}

/// Borderless label + input pair, with an optional fixed label width.
pub fn field_row<'a, M: Clone + 'a>(
    label: &'a str,
    input: Element<'a, M>,
    label_width: f32,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    row![
        text(label)
            .size(l.fs_xs)
            .color(l.muted)
            .width(Length::Fixed(label_width * l.scale)),
        input,
    ]
    .spacing(8.0 * l.scale)
    .align_y(Alignment::Center)
    .into()
}

/// Monospace command input row, optionally saving on Enter.
pub fn monospace_row<'a, M: Clone + 'a>(
    label: &'a str,
    placeholder: &'a str,
    value: &'a str,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: Option<M>,
    label_width: f32,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let mut input = text_input(placeholder, value)
        .on_input(on_input)
        .font(iced::Font::MONOSPACE)
        .padding(6.0 * l.scale)
        .size(l.fs_xs)
        .width(Length::Fill);
    if let Some(msg) = on_submit {
        input = input.on_submit(msg);
    }
    field_row(label, input.into(), label_width, l)
}

/// Scrolling, bordered right-hand form pane.
pub fn form_pane<'a, M: Clone + 'a>(
    form: impl Into<Element<'a, M>>,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    container(
        scrollable(form)
            .height(Length::Fill)
            .width(Length::Fill),
    )
    .padding(16.0 * l.scale)
    .width(Length::FillPortion(6))
    .height(Length::Fill)
    .style(bordered_box(l.surf, l.border, 1.5, 6.0))
    .into()
}

/// Error line, else status line.
pub fn status<'a, M: Clone + 'a>(
    error: Option<&'a str>,
    status: Option<&'a str>,
    l: &EditorLayout<'a>,
) -> Option<Element<'a, M>> {
    if let Some(err) = error {
        Some(text(err).size(l.fs_xs).color(l.danger).into())
    } else {
        status.map(|st| text(st).size(l.fs_xs).color(l.success).into())
    }
}

/// Test button, any extra actions, then the save button.
pub fn action_row<'a, M: Clone + 'a>(
    test_label: &'a str,
    test_msg: M,
    extras: Vec<Element<'a, M>>,
    save_label: &'a str,
    save_msg: M,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    let mut btn_row = row![
        button(text(test_label).size(l.fs_sm).bold().color(l.text))
            .on_press(test_msg)
            .padding([6.0 * scale, 12.0 * scale])
            .style(solid_btn(l.bg, l.border, 1.0, 4.0)),
        iced::widget::space::horizontal(),
    ]
    .spacing(8.0 * scale)
    .align_y(Alignment::Center);

    for extra in extras {
        btn_row = btn_row.push(extra);
    }

    btn_row
        .push(
            button(text(save_label).size(l.fs_sm).bold().color(l.bg))
                .on_press(save_msg)
                .padding([6.0 * scale, 16.0 * scale])
                .style(solid_btn(l.success, l.success, 1.0, 4.0)),
        )
        .into()
}

/// Header, draft list, form pane, footer text, all inside the angled hex card.
pub fn card<'a, M: Clone + 'a + 'static>(
    header: Element<'a, M>,
    left: Element<'a, M>,
    right: Element<'a, M>,
    footer_text: &'a str,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    let body_row = container(
        row![left, right]
            .spacing(16.0 * scale)
            .height(Length::Fill)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(inset_x(l.body_inset));

    let footer_row = container(
        text(footer_text)
            .size(l.fs_xs)
            .color(l.muted)
            .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(inset_x(l.footer_inset));

    themed_hex_card(
        l.win_w,
        l.win_h,
        l.cut,
        l.angle,
        l.theme,
        column![header, body_row, footer_row]
            .spacing(12.0 * scale)
            .padding(inset_top_bottom(20.0, 20.0)),
    )
}
