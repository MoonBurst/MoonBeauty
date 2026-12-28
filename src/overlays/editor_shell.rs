//! Shared chrome for the module editors. Both `custom_editor` and
//! `unified_editor` render the same shape: a draft list on the left, a form on
//! the right, inside the angled hex card with a header and footer row.

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding};

use crate::libraries::config::settings::{
    CustomModuleDef, ReadoutSeverity, ShellSettings, UnifiedButton, UnifiedItem,
};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    box_cut, hex_box, hex_button, hex_insets, inset_row, themed_hex_card,
};
use crate::libraries::style::{
    close_button, flat_btn, inset_top_bottom, inset_x, overlay_input_style, overlay_scroll_style,
    shell_font, TextExt,
};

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

/// Anything an editor keeps in an ordered, named list.
pub trait Named {
    fn name(&self) -> &str;
}

impl Named for CustomModuleDef {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Named for UnifiedItem {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Save the draft into `items`: replace the item being edited, or add the
/// draft at the end and select it. Returns `(replaced, name)` so the caller
/// can word its own status line.
pub fn store_item<T: Named>(
    items: &mut Vec<T>,
    editing: &mut Option<usize>,
    item: T,
) -> (bool, String) {
    let name = item.name().to_string();
    match editing.filter(|&i| i < items.len()) {
        Some(idx) => {
            items[idx] = item;
            (true, name)
        }
        None => {
            items.push(item);
            *editing = Some(items.len() - 1);
            (false, name)
        }
    }
}

/// Remove item `idx`. Returns the removed item and whether the draft must be
/// cleared, so the caller can drop its other references first.
pub fn remove_item<T>(
    items: &mut Vec<T>,
    editing: &mut Option<usize>,
    idx: usize,
) -> Option<(T, bool)> {
    if idx >= items.len() {
        return None;
    }
    let removed = items.remove(idx);
    // Fix the selection: clearing the draft, or shifting the index down.
    let clear = match *editing {
        Some(cur) if cur == idx => {
            *editing = None;
            true
        }
        Some(cur) if cur > idx => {
            *editing = Some(cur - 1);
            false
        }
        _ => false,
    };
    Some((removed, clear))
}

/// Title and wrapping toggle chips for the top of an editor form.
pub fn form_header<'a, M: Clone + 'a + 'static>(
    title: impl Into<String>,
    chips: Vec<Element<'a, M>>,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    let mut chip_row = row![].spacing(6.0 * scale).align_y(Alignment::Center);
    for chip in chips {
        chip_row = chip_row.push(chip);
    }
    column![
        text(title.into()).size(l.fs_sm).bold().color(l.success),
        chip_row.width(Length::Fill).wrap(),
    ]
    .spacing(6.0 * scale)
    .width(Length::Fill)
    .into()
}

/// One change to a draft button list.
pub enum ButtonEdit {
    Add,
    Remove(usize),
    Label(usize, String),
    Command(usize, String),
    Else(usize, String),
}

/// Apply one button edit. Indexes past the end are ignored.
pub fn edit_buttons(buttons: &mut Vec<DraftButton>, edit: ButtonEdit) {
    match edit {
        ButtonEdit::Add => buttons.push(DraftButton::default()),
        ButtonEdit::Remove(i) => {
            if i < buttons.len() {
                buttons.remove(i);
            }
        }
        ButtonEdit::Label(i, s) => set_button(buttons, i, |b| b.label = s),
        ButtonEdit::Command(i, s) => set_button(buttons, i, |b| b.command = s),
        ButtonEdit::Else(i, s) => set_button(buttons, i, |b| b.else_command = s),
    }
}

fn set_button(buttons: &mut [DraftButton], i: usize, change: impl FnOnce(&mut DraftButton)) {
    if let Some(b) = buttons.get_mut(i) {
        change(b);
    }
}

/// Draft state shared by the module editors: the editable button list and the
/// selected item index.
pub trait EditorDraft {
    fn draft_buttons_mut(&mut self) -> &mut Vec<DraftButton>;
    fn editing_idx_mut(&mut self) -> &mut Option<usize>;

    /// Apply one button edit to the draft.
    fn edit_button(&mut self, edit: ButtonEdit) {
        edit_buttons(self.draft_buttons_mut(), edit);
        self.on_button_edit();
    }

    /// Hook called after `edit_button`. Does nothing by default.
    fn on_button_edit(&mut self) {}

    /// Move a list item and save the settings only when the order changed.
    fn move_selection<T>(
        &mut self,
        settings: &mut ShellSettings,
        select: fn(&mut ShellSettings) -> &mut Vec<T>,
        idx: usize,
        up: bool,
    ) {
        if move_item(select(settings), self.editing_idx_mut(), idx, up) {
            let _ = settings.save();
        }
    }
}

/// Colour for a readout severity pill.
pub fn severity_color(severity: ReadoutSeverity, l: &EditorLayout<'_>) -> Color {
    match severity {
        ReadoutSeverity::Danger => l.danger,
        ReadoutSeverity::Warning => l.warning,
        ReadoutSeverity::Success => l.success,
        ReadoutSeverity::Normal => l.text,
    }
}

/// Wording for the two command rows of a button card.
pub struct ButtonHints<'a> {
    pub ok_label: &'a str,
    pub ok_hint: &'a str,
    pub fail_label: &'a str,
    pub fail_hint: &'a str,
}

/// One editable button: label and remove control, then the two command rows.
#[allow(clippy::too_many_arguments)]
pub fn button_card<'a, M: Clone + 'a + 'static>(
    db: &'a DraftButton,
    on_label: impl Fn(String) -> M + 'a,
    on_ok: impl Fn(String) -> M + 'a,
    on_fail: impl Fn(String) -> M + 'a,
    on_remove: M,
    hints: ButtonHints<'a>,
    save_on_enter: Option<M>,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    let mut label_input = text_input("Button label (e.g. Toggle or On|Off)", &db.label)
        .font(shell_font(iced::font::Weight::Normal))
        .on_input(on_label)
        .padding(6.0 * scale)
        .size(l.fs_xs)
        .width(Length::Fill)
        .style(overlay_input_style(l.theme));
    if let Some(msg) = save_on_enter.clone() {
        label_input = label_input.on_submit(msg);
    }
    hex_box(
        column![
            row![
                label_input,
                close_button(on_remove, l.fs_xs, [4.0 * scale, 8.0 * scale], l.danger),
            ]
            .spacing(8.0 * scale)
            .align_y(Alignment::Center),
            monospace_row(
                hints.ok_label,
                hints.ok_hint,
                &db.command,
                on_ok,
                save_on_enter.clone(),
                84.0,
                l,
            ),
            monospace_row(
                hints.fail_label,
                hints.fail_hint,
                &db.else_command,
                on_fail,
                save_on_enter,
                84.0,
                l,
            ),
        ]
        .spacing(6.0 * scale),
        l.bg,
        l.border,
        1.0,
        box_cut(scale),
        Padding::from([10.0 * scale, 10.0 * scale]),
        Length::Fill,
        Length::Shrink,
    )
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
pub fn header<'a, M: Clone + 'a + 'static>(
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
            close_button(dismiss_msg, l.fs, [4.0 * scale, 10.0 * scale], l.danger,),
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

/// Embedded scrollbar for an editor pane: it reserves its own strip to the
/// right of the content, so it clears the rows and the pane edge alike.
fn editor_scrollbar(scale: f32, gap: f32) -> iced::widget::scrollable::Direction {
    iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::new()
            .width(10.0)
            .scroller_width(10.0)
            .spacing(gap * scale),
    )
}

/// Left pane: heading, scrollable draft rows with up/down/delete controls.
pub fn draft_list<'a, M: Clone + 'a + 'static>(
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
            let row_btn = crate::hex_btn! {
                row![r.info, button(text("▲").size(l.fs_xs).color(l.text)).on_press(r.up).padding([2.0 * scale, 6.0 * scale]).style(flat_btn), button(text("▼").size(l.fs_xs).color(l.text)).on_press(r.down).padding([2.0 * scale, 6.0 * scale]).style(flat_btn), close_button(r.delete, l.fs_sm, [2.0 * scale, 6.0 * scale], l.danger,),].spacing(4.0 * scale).align_y(Alignment::Center).width(Length::Fill),
                Some(r.select), item_bg, item_bc, item_bw, box_cut(scale), Padding::from([8.0 * scale, 12.0 * scale]),
                Length::Fill,
            };
            list_col = list_col.push(row_btn);
        }
    }

    container(
        column![
            text(heading.into()).size(l.fs_sm).bold().color(l.success),
            scrollable(list_col)
                .direction(editor_scrollbar(scale, 16.0))
                .style(overlay_scroll_style(l.theme))
                .height(Length::Fill)
                .width(Length::Fill),
        ]
        .spacing(8.0 * scale),
    )
    .padding(Padding {
        top: 0.0,
        right: 12.0 * scale,
        bottom: 0.0,
        left: 0.0,
    })
    .width(Length::FillPortion(4))
    .height(Length::Fill)
    .into()
}

/// Small pill button on an explicit background used for the editors' toggles.
/// Its padding grows with the type size so the chamfered corners never cut the
/// label when the overlay font is larger than the default.
pub fn chip_on<'a, M: Clone + 'a + 'static>(
    label: impl Into<String>,
    msg: M,
    color: Color,
    border: Color,
    background: Color,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let pad_y = (4.0 * l.scale).max(l.fs_xs * 0.25);
    let pad_x = (10.0 * l.scale).max(l.fs_xs * 0.6);
    crate::hex_btn! {
        text(label.into()).size(l.fs_xs).bold().color(color).wrapping(iced::widget::text::Wrapping::None),
        Some(msg), background, border, 1.0, box_cut(l.scale), Padding::from([pad_y, pad_x]), Length::Shrink,
    }
}

/// Small pill button used for the editors' toggles and "+ Add" actions.
pub fn chip<'a, M: Clone + 'a + 'static>(
    label: impl Into<String>,
    msg: M,
    color: Color,
    border: Color,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    chip_on(label, msg, color, border, l.bg, l)
}

/// A section title with a count and a "+ Add" chip on the right.
pub fn add_section<'a, M: Clone + 'a + 'static>(
    title: impl Into<String>,
    add_label: &'a str,
    add_msg: M,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    row![
        text(title.into()).size(l.fs_xs).bold().color(l.success),
        iced::widget::space::horizontal(),
        chip(add_label, add_msg, l.success, l.success, l),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// Borderless label + input pair, with an optional fixed label width.
pub fn field_row<'a, M: 'a>(
    label: &'a str,
    input: Element<'a, M>,
    label_width: f32,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    // Keep the label on one line when the overlay font is larger than the
    // default, while preserving the aligned column at the default size.
    let needed = label.chars().count() as f32 * l.fs_xs * 0.65 + 4.0;
    let label_w = (label_width * l.scale).max(needed);
    row![
        text(label)
            .size(l.fs_xs)
            .color(l.muted)
            .wrapping(iced::widget::text::Wrapping::None)
            .width(Length::Fixed(label_w)),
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
        .width(Length::Fill)
        .style(overlay_input_style(l.theme));
    if let Some(msg) = on_submit {
        input = input.on_submit(msg);
    }
    field_row(label, input.into(), label_width, l)
}

/// Scrolling, bordered right-hand form pane.
pub fn form_pane<'a, M: 'a + 'static>(
    form: impl Into<Element<'a, M>>,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    hex_box(
        scrollable(form)
            .direction(editor_scrollbar(scale, 24.0))
            .style(overlay_scroll_style(l.theme))
            .height(Length::Fill)
            .width(Length::Fill),
        l.surf,
        l.border,
        1.5,
        box_cut(scale),
        Padding {
            top: 16.0 * scale,
            right: 40.0 * scale,
            bottom: 16.0 * scale,
            left: 16.0 * scale,
        },
        Length::FillPortion(6),
        Length::Fill,
    )
}

/// Error line, else status line.
pub fn status<'a, M: 'a>(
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
pub fn action_row<'a, M: Clone + 'a + 'static>(
    test_label: &'a str,
    test_msg: M,
    extras: Vec<Element<'a, M>>,
    save_label: &'a str,
    save_msg: M,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let scale = l.scale;
    let mut btn_row = row![
        crate::hex_btn! {
            text(test_label).size(l.fs_sm).bold().color(l.text).wrapping(iced::widget::text::Wrapping::None),
            Some(test_msg), l.bg, l.border, 1.0, box_cut(scale), Padding::from([6.0 * scale, 12.0 * scale]),
            Length::Shrink,
        },
        iced::widget::space::horizontal(),
    ]
    .spacing(8.0 * scale)
    .align_y(Alignment::Center);

    for extra in extras {
        btn_row = btn_row.push(extra);
    }

    btn_row
        .push(crate::hex_btn! {
            text(save_label).size(l.fs_sm).bold().color(l.bg).wrapping(iced::widget::text::Wrapping::None),
            Some(save_msg), l.success, l.success, 1.0, box_cut(scale), Padding::from([6.0 * scale, 16.0 * scale]),
            Length::Shrink,
        })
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

    let footer_row = inset_row(
        text(footer_text)
            .size(l.fs_xs)
            .color(l.muted)
            .align_x(Alignment::Center),
        l.footer_inset,
    );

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

/// Push the standard Test/Save action row and wrap the form and item list in
/// the editor card.
#[allow(clippy::too_many_arguments)]
pub fn finish_card<'a, M: Clone + 'a + 'static>(
    header: Element<'a, M>,
    left: Element<'a, M>,
    mut form_col: iced::widget::Column<'a, M>,
    test_label: &'a str,
    test_msg: M,
    extras: Vec<Element<'a, M>>,
    save_msg: M,
    footer_text: &'a str,
    editing: bool,
    l: &EditorLayout<'a>,
) -> Element<'a, M> {
    let save_label = if editing { "✓ Save" } else { "+ Add" };
    form_col = form_col.push(action_row(
        test_label, test_msg, extras, save_label, save_msg, l,
    ));
    card(header, left, form_pane(form_col, l), footer_text, l)
}
