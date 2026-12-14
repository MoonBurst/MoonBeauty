use super::*;
pub(super) use crate::overlays::tooltip_common::header_row;
use crate::overlays::tooltip_common::BubbleStyle;

/// A dropdown's own control in that header: add, edit or create. Every one of
/// them is the same accent box, so they look like one set of controls.
#[allow(clippy::too_many_arguments)]
pub(super) fn header_action<'a>(
    label: &str,
    msg: Message,
    t: &ShellTheme,
    alpha: f32,
    bubble: BubbleStyle,
    width: f32,
    height: f32,
    fs: u16,
) -> Element<'a, Message> {
    let a = crate::libraries::style::fade(alpha);
    shaped_button(
        label.to_string(),
        msg,
        bubble,
        a(t.surface_alt),
        a(t.success),
        a(t.success),
        width,
        height,
        fs,
    )
}

/// The row geometry an action button is laid out in.
pub(super) struct ActionRow {
    pub row_h: f32,
    pub fs: u16,
    pub bubble: BubbleStyle,
}

/// An action button sized to its label: height from the row, width from the
/// glyph count plus the shape's own side room. Shared by the unified and
/// custom tooltips' action rows.
pub(super) fn action_button<'a>(
    label: &str,
    msg: Message,
    t: &ShellTheme,
    alpha: f32,
    row: &ActionRow,
) -> Element<'a, Message> {
    let a = crate::libraries::style::fade(alpha);
    let btn_h = (row.row_h - 2.0).max(18.0);
    let side = row.bubble.pad(btn_h);
    let btn_w = ((label.chars().count() as f32) * (row.fs as f32 * 0.58) + side * 2.0 + 16.0)
        .clamp(48.0, 190.0);
    shaped_button(
        label.to_string(),
        msg,
        row.bubble,
        a(t.background),
        a(t.text),
        a(t.text),
        btn_w,
        btn_h,
        row.fs.saturating_sub(3),
    )
}
