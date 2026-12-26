//! Notification toast deck and history drawer rendering.

use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{
    layout, mouse, renderer as renderer_core, Clipboard, Layout, Renderer as _, Shell,
};
use iced::widget::{button, column, container, row, scrollable, text, MouseArea, Stack};
use iced::{Alignment, Element, Event, Length, Padding, Point, Rectangle, Size};

use super::ui::{NotifMessage, NotificationOverlay, NotificationToast, TOAST_SLOT_SHIFT_MS};
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::{hex_to_color, ShellTheme};
use crate::libraries::style::shape_box::{
    hex_card_insets, inset_row, themed_hex_card, ShapeBox, ShapeType, SlantSide,
};
use crate::libraries::style::TextExt;
use crate::libraries::style::{
    box_cut, flat_btn, hex_button, hover_btn_text, inset_top_bottom, inset_x, overlay_scroll_style,
};

// ── History row geometry (single source of truth) ─────────────────
// Used by both render_history() and scroll_offset_for_selected() so
// scroll always lands on the correct row regardless of text length.
// Icon size is dynamic — passed in from settings.bar.launcher_icon_size
// so the history icons match the launcher.
pub(super) const HISTORY_ROW_PAD_X: f32 = 20.0;
pub(super) const HISTORY_ROW_PAD_Y: f32 = 12.0;
pub(super) const HISTORY_ROW_GAP: f32 = 10.0;
pub(super) const HISTORY_ROW_MIN_H: f32 = 72.0;

/// Hexagon wrap size around an icon (1.40× the icon size).
pub fn history_icon_hex_size(icon_size: f32) -> f32 {
    icon_size * 1.40
}

/// Corner cut for the history icon hexagon. This keeps the frame's original
/// outline; the avatar image is masked to this same shape.
fn history_icon_hex_cut(icon_size: f32) -> u16 {
    let hex_size = history_icon_hex_size(icon_size);
    let min_cut = ((hex_size - icon_size) as u16).saturating_add(1);
    ((hex_size * 0.25) as u16).max(min_cut).max(8)
}

/// Compute the (shape, outer box size) for the toast icon wrapper.
/// `notif_shape` is the same field used for the notification card, so
/// the icon visually follows the card it lives in. `icon_size` is the
/// user-configured inner icon size (settings.notifications.notif_icon_size).
///
/// These sizes and cuts are the frame's original outline. The avatar image
/// is masked to this shape and fills it, so the outline itself is unchanged.
///
/// Compare a shape name without allocating a lowercase copy.
fn is_shape(shape: &str, name: &str) -> bool {
    shape.eq_ignore_ascii_case(name)
}

pub fn notif_icon_box_shape(notif_shape: &str, icon_size: f32) -> (ShapeType, f32) {
    let s = icon_size.clamp(16.0, 128.0);
    if is_shape(notif_shape, "hex") || is_shape(notif_shape, "hexagon") {
        let hex_size = s * 1.28;
        let min_cut = ((hex_size - s) as u16).saturating_add(1);
        let cut = ((hex_size * 0.25) as u16).max(min_cut).max(6);
        (ShapeType::Hexagon { cut }, hex_size)
    } else if is_shape(notif_shape, "slant") {
        (
            ShapeType::Slant {
                left: SlantSide::Right,
                right: SlantSide::Right,
            },
            s + 12.0,
        )
    } else if is_shape(notif_shape, "flat") {
        (ShapeType::Flat, s + 4.0)
    } else {
        let radius = ((s * 0.15) as u16).max(4);
        (ShapeType::Rounded(radius), s + 8.0)
    }
}

/// Clamp an icon size so its frame box fits in `available` pixels.
/// A toast with custom action buttons has a shorter body, so its icon
/// must stay inside that smaller height.
pub fn fit_notif_icon_size(notif_shape: &str, icon_size: f32, available: f32) -> f32 {
    let s = icon_size.clamp(16.0, 128.0);
    let max_size = if is_shape(notif_shape, "hex") || is_shape(notif_shape, "hexagon") {
        available / 1.28
    } else if is_shape(notif_shape, "slant") {
        available - 12.0
    } else if is_shape(notif_shape, "flat") {
        available - 4.0
    } else {
        available - 8.0
    };
    s.min(max_size).clamp(16.0, 128.0)
}

pub fn history_row_height(
    toast: &NotificationToast,
    row_w: f32,
    fs: f32,
    fs_sm: f32,
    icon_size: f32,
) -> f32 {
    let icon_hex_size = history_icon_hex_size(icon_size);
    let text_area_w = (row_w - icon_hex_size - 16.0 - HISTORY_ROW_PAD_X * 2.0).max(100.0);
    let char_w = (fs_sm * 0.55).max(6.0);
    let chars_per_line = (text_area_w / char_w).max(20.0) as usize;
    let body_len = toast.body.chars().count();
    let body_lines = body_len.div_ceil(chars_per_line).max(1);
    let header_h = fs * 1.2;
    let line_h = fs_sm * 1.2;
    let text_h =
        HISTORY_ROW_PAD_Y + header_h + 4.0 + (body_lines as f32) * line_h + HISTORY_ROW_PAD_Y;
    // Row must fit the icon hexagon + padding so it does not overflow.
    let icon_h = icon_hex_size + HISTORY_ROW_PAD_Y * 2.0;
    text_h.max(HISTORY_ROW_MIN_H).max(icon_h)
}

/// Absolutely positioned toast cards.
///
/// Cards render in slice order, so the last card is on top. Input goes to
/// the last card first and stops when it is captured, which matches what the
/// user sees: the front card takes the click, not a card behind it.
struct ToastDeck<'a> {
    cards: Vec<Element<'a, NotifMessage>>,
    offsets: Vec<Point>,
    /// False for cards that are already exiting: they still draw, but must
    /// not catch clicks meant for the cards below them.
    interactive: Vec<bool>,
}

impl Widget<NotifMessage, iced::Theme, iced::Renderer> for ToastDeck<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn children(&self) -> Vec<Tree> {
        self.cards.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.cards);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let child_limits = layout::Limits::new(Size::ZERO, size);
        let nodes = self
            .cards
            .iter_mut()
            .zip(&mut tree.children)
            .zip(&self.offsets)
            .map(|((card, state), offset)| {
                card.as_widget_mut()
                    .layout(state, renderer, &child_limits)
                    .move_to(*offset)
            })
            .collect();
        layout::Node::with_children(size, nodes)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, NotifMessage>,
        viewport: &Rectangle,
    ) {
        for (i, ((card, state), child_layout)) in self
            .cards
            .iter_mut()
            .zip(tree.children.iter_mut())
            .zip(layout.children())
            .enumerate()
            .rev()
        {
            if !self.interactive[i] {
                continue;
            }
            card.as_widget_mut().update(
                state,
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
            if shell.is_event_captured() {
                return;
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer_core::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(clipped) = layout.bounds().intersection(viewport) {
            for ((card, state), child_layout) in
                self.cards.iter().zip(&tree.children).zip(layout.children())
            {
                renderer.with_layer(clipped, |renderer| {
                    card.as_widget().draw(
                        state,
                        renderer,
                        theme,
                        style,
                        child_layout,
                        cursor,
                        &clipped,
                    );
                });
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        for (i, ((card, state), child_layout)) in self
            .cards
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .enumerate()
            .rev()
        {
            if !self.interactive[i] {
                continue;
            }
            let interaction =
                card.as_widget()
                    .mouse_interaction(state, child_layout, cursor, viewport, renderer);
            if interaction != mouse::Interaction::None {
                return interaction;
            }
        }
        mouse::Interaction::None
    }
}

impl<'a> From<ToastDeck<'a>> for Element<'a, NotifMessage> {
    fn from(deck: ToastDeck<'a>) -> Self {
        Element::new(deck)
    }
}

// Toast content padding, shared by the layout and the icon-fit height.
const TOAST_PAD_Y: f32 = 14.0;
const TOAST_PAD_X: f32 = 14.0;
const TOAST_ACTION_BODY_TOP: f32 = 10.0;
const TOAST_ACTION_BODY_BOTTOM: f32 = 4.0;
const ACTION_ROW_BOTTOM_PAD: f32 = 10.0;
const ACTION_BUTTON_PAD_Y: f32 = 3.0;
const ACTION_BUTTON_BORDER: f32 = 1.0;
const ACTION_TEXT_LINE_HEIGHT: f32 = 1.2;

pub fn render_toasts<'a>(
    ov: &'a NotificationOverlay,
    theme: &'a ShellTheme,
    settings: &'a ShellSettings,
) -> Element<'a, NotifMessage> {
    let card_w = settings.notifications.notif_card_width as f32;
    let card_h = settings.notifications.notif_card_height as f32;

    let shape_name = &settings.notifications.notif_shape;
    let shape = if is_shape(shape_name, "hex") || is_shape(shape_name, "hexagon") {
        ShapeType::Hexagon { cut: 14 }
    } else if is_shape(shape_name, "slant") {
        ShapeType::Slant {
            left: SlantSide::Right,
            right: SlantSide::Right,
        }
    } else if is_shape(shape_name, "flat") {
        ShapeType::Flat
    } else {
        ShapeType::Rounded(10)
    };

    let from_right = settings.notifications.notif_corner.contains("right");

    let mut cards = Vec::with_capacity(ov.active_toasts.len());
    let mut offsets = Vec::with_capacity(ov.active_toasts.len());
    let mut interactive = Vec::with_capacity(ov.active_toasts.len());

    let strip_w = card_w + 2.0 * settings.notifications.notif_margin_x as f32 + 100.0;
    let strip_margin = settings.notifications.notif_margin_x as f32;
    let act_fs = (settings.notifications.notif_body_size.saturating_sub(4)).clamp(10, 14) as f32;

    // Iterate in reverse: newest pushed first (bottom z-order, tucked
    // behind/above), oldest pushed last (top z-order, front card in view).
    // As the oldest toast expires or is dismissed, newer toasts drop down
    // into the front slot.
    for (i, toast) in ov.active_toasts.iter().enumerate().rev() {
        let id = toast.id;
        let border_c = hex_to_color(&toast.border_color);

        let elapsed_ms = toast.created_at.elapsed().as_millis() as f32;
        let slide_ms: f32 = if settings.notifications.notif_slide_in_ms == 0 {
            250.0
        } else {
            settings.notifications.notif_slide_in_ms.max(50) as f32
        };
        let pause_ms = settings.notifications.notif_drop_pause_ms as f32;
        let drop_ms = 250.0_f32;
        let drop_dist = settings.notifications.notif_drop_distance_px as f32;
        let exit_ms = 300.0_f32;

        // Phase 1: Slide in horizontally from offscreen
        let slide_progress = (elapsed_ms / slide_ms).clamp(0.0, 1.0);
        let slide_ease = 1.0 - (1.0 - slide_progress).powi(3);

        // Phase 3: Slide away horizontally to the right on expiration / dismissal
        let exit_progress = toast
            .exit_started_at
            .map(|s| (s.elapsed().as_millis() as f32 / exit_ms).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let exit_ease = exit_progress * exit_progress * exit_progress;

        // Compute resting and offscreen coordinates without compressing the card width
        let (resting_x, offscreen_x) = if from_right {
            (strip_w - card_w - strip_margin, strip_w)
        } else {
            (strip_margin, -card_w)
        };

        // Interpolate position: offscreen -> resting -> offscreen (on exit)
        let enter_x = offscreen_x + (resting_x - offscreen_x) * slide_ease;
        let x_pos = enter_x + (offscreen_x - resting_x) * exit_ease;

        // Phase 2: Vertical drop down (starts after horizontal entry + pause)
        let drop_start = slide_ms + pause_ms;
        let drop_progress = ((elapsed_ms - drop_start) / drop_ms).clamp(0.0, 1.0);
        let drop_ease = 1.0 - (1.0 - drop_progress).powi(3);
        let drop_extra = (1.0 - drop_ease) * (-drop_dist);

        let peek = (settings.notifications.notif_stack_overlap as f32)
            .abs()
            .max(4.0);

        // Slide from the slot this card was showing when the stack last
        // reflowed to its new slot. Interpolating real positions keeps the
        // deck steady when several cards leave or a newer card is dismissed.
        let new_slot = i as f32;
        let from_slot = toast.slot_shift_from.unwrap_or(new_slot);
        let shift_progress = toast
            .slot_shift_start
            .map(|s| (s.elapsed().as_millis() as f32 / TOAST_SLOT_SHIFT_MS).min(1.0))
            .unwrap_or(1.0);
        let shift_ease = 1.0 - (1.0 - shift_progress).powi(3);
        let shown_slot = new_slot + (from_slot - new_slot) * (1.0 - shift_ease);
        let fixed_base = drop_dist + 4.0 * peek;
        let slot_y = fixed_base - shown_slot * peek;
        let y_pos = (slot_y + drop_extra).max(0.0);

        let card_bg = ShapeBox::new()
            .shape(shape)
            .background(theme.background)
            .border(border_c, theme.border_width)
            .size(Length::Fixed(card_w), Length::Fixed(card_h));

        let toast_text_color = hex_to_color(&toast.text_color);
        let custom_actions: Vec<(&str, &str)> = toast
            .actions
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|pair| pair[0] != "default" && !pair[1].is_empty())
            .map(|pair| (pair[0].as_str(), pair[1].as_str()))
            .collect();
        let has_custom_actions = !custom_actions.is_empty();
        // Keep the icon frame inside the toast body, including the shorter
        // body that shares the card with custom action buttons.
        let icon_chrome_h = if has_custom_actions {
            TOAST_ACTION_BODY_TOP
                + TOAST_ACTION_BODY_BOTTOM
                + ACTION_ROW_BOTTOM_PAD
                + act_fs * ACTION_TEXT_LINE_HEIGHT
                + ACTION_BUTTON_PAD_Y * 2.0
                + ACTION_BUTTON_BORDER * 2.0
        } else {
            TOAST_PAD_Y * 2.0
        };
        let icon_size = fit_notif_icon_size(
            shape_name,
            settings.notifications.notif_icon_size as f32,
            card_h - icon_chrome_h,
        );
        let (box_shape, box_size) = notif_icon_box_shape(shape_name, icon_size);
        let avatar: Element<'_, NotifMessage> = if let Some(ref path) = toast.avatar_path {
            let slant_width = icon_size * 0.15;
            if let Some(icon_element) =
                masked_avatar(path, box_shape, box_size, slant_width, theme.border_width)
            {
                // The avatar fills the frame and is cut to the same shape as
                // the outline; the border is drawn on top of its edge.
                Stack::new()
                    .push(icon_frame_box(
                        box_shape,
                        box_size,
                        slant_width,
                        theme.background,
                        iced::Color::TRANSPARENT,
                        0.0,
                    ))
                    .push(icon_element)
                    .push(icon_frame_box(
                        box_shape,
                        box_size,
                        slant_width,
                        iced::Color::TRANSPARENT,
                        border_c,
                        theme.border_width,
                    ))
                    .into()
            } else {
                // Undecodable images keep the contained fit.
                let icon_element: Element<'_, NotifMessage> =
                    crate::libraries::ui::path_icon(path, icon_size, iced::ContentFit::Contain);
                Stack::new()
                    .push(icon_frame_box(
                        box_shape,
                        box_size,
                        slant_width,
                        theme.background,
                        border_c,
                        theme.border_width,
                    ))
                    .push(
                        container(icon_element)
                            .width(Length::Fixed(box_size))
                            .height(Length::Fixed(box_size))
                            .center_x(Length::Fill)
                            .center_y(Length::Fill)
                            .clip(true),
                    )
                    .into()
            }
        } else {
            container(text("")).width(Length::Fixed(0.0)).into()
        };
        // Full-body activate area. Padding lives inside the MouseArea
        // (via the container), and both container and inner row are Fill height.
        let toast_body = MouseArea::new(
            container(
                row![avatar, {
                    let summary_row = if toast.app_name.is_empty() {
                        column![text(&toast.summary)
                            .size((settings.notifications.notif_summary_size) as f32)
                            .bold()
                            .color(toast_text_color)
                            .width(Length::Fill)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)]
                    } else {
                        column![
                            text(&toast.summary)
                                .size((settings.notifications.notif_summary_size) as f32)
                                .bold()
                                .color(toast_text_color)
                                .width(Length::Fill)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                            text(format!("via {}", toast.app_name))
                                .size(
                                    (settings.notifications.notif_summary_size.saturating_sub(2))
                                        as f32
                                )
                                .color(theme.focus)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        ]
                    };
                    let text_col = column![
                        summary_row.width(Length::Fill),
                        text(&toast.body)
                            .size((settings.notifications.notif_body_size) as f32)
                            .color(toast_text_color)
                            .width(Length::Fill)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                    ];
                    text_col.width(Length::Fill).spacing(2)
                },]
                .spacing(12)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .padding(if has_custom_actions {
                Padding {
                    top: TOAST_ACTION_BODY_TOP,
                    right: TOAST_PAD_X,
                    bottom: TOAST_ACTION_BODY_BOTTOM,
                    left: TOAST_PAD_X,
                }
            } else {
                Padding {
                    top: TOAST_PAD_Y,
                    right: TOAST_PAD_X,
                    bottom: TOAST_PAD_Y,
                    left: TOAST_PAD_X,
                }
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .on_press(NotifMessage::ActivateToast(id));

        let left_col: Element<'_, NotifMessage> = if has_custom_actions {
            let mut actions_row = row![].spacing(6).align_y(Alignment::Center);
            for (action_key, action_label) in custom_actions.into_iter().take(4) {
                let key_owned = action_key.to_string();
                let label_owned = action_label.to_string();
                let bg_col = theme.surface_alt;
                let border_col = border_c;
                let fg_col = toast_text_color;
                let act_btn = button(
                    text(label_owned)
                        .size(act_fs)
                        .bold()
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .on_press(NotifMessage::InvokeToastAction(id, key_owned))
                .padding([ACTION_BUTTON_PAD_Y, 10.0])
                .style(hover_btn_text(
                    Some(bg_col),
                    Some(border_col),
                    border_col,
                    ACTION_BUTTON_BORDER,
                    4.0,
                    fg_col,
                    iced::Color::BLACK,
                ));
                actions_row = actions_row.push(act_btn);
            }
            column![
                toast_body,
                container(actions_row).padding(Padding {
                    top: 0.0,
                    right: TOAST_PAD_X,
                    bottom: ACTION_ROW_BOTTOM_PAD,
                    left: TOAST_PAD_X,
                }),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            toast_body.into()
        };

        // Full-height close column. `button` lays its content out at the top
        // of the padding box, so the glyph is centred by hand — otherwise the
        // ✕ floats in the card's top corner like a stray mark.
        let close_btn = button(
            container(text("✕").size(12).color(theme.muted))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(iced::alignment::Vertical::Center),
        )
        .on_press(NotifMessage::DismissToast(id))
        .padding(0)
        .width(Length::Fixed(48.0))
        .height(Length::Fill)
        .style(flat_btn);

        let content = row![left_col, close_btn]
            .spacing(0)
            .width(Length::Fill)
            .height(Length::Fill);

        let toast_card = container(Stack::new().push(card_bg.view()).push(content))
            .width(Length::Fixed(card_w))
            .height(Length::Fixed(card_h));

        // Whole pixels keep the border on the pixel grid, which stops the
        // faint ghost lines that partial repaints left where the card used
        // to be. The deck places the card without changing its layout limits,
        // so it keeps its full size while sliding past the strip edge.
        let (x, y) = (x_pos.round(), y_pos.round());
        cards.push(toast_card.into());
        offsets.push(Point::new(x, y));
        interactive.push(toast.exit_started_at.is_none());
    }
    let deck = ToastDeck {
        cards,
        offsets,
        interactive,
    };

    // Clip container to ensure the card cleanly enters and exits across the strip boundary
    let clipped_strip = container(deck)
        .width(Length::Fixed(strip_w))
        .height(Length::Fill)
        .clip(true);

    container(clipped_strip)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(if from_right {
            iced::alignment::Horizontal::Right
        } else {
            iced::alignment::Horizontal::Left
        })
        .into()
}

pub fn render_history<'a>(
    ov: &'a NotificationOverlay,
    theme: &'a ShellTheme,
    settings: &ShellSettings,
) -> Element<'a, NotifMessage> {
    let (win_w, win_h) = settings.get_window_size("history", 960, 720);

    let (cut_f, angle_deg, header_inset, body_inset, footer_inset) =
        hex_card_insets(theme, win_w, win_h);

    let fs = theme.font_size_overlay as f32;
    let fs_sm = fs * 0.85;
    let gap = 10.0;
    let row_w = win_w - body_inset * 2.0;

    let mut list_col = column![].spacing(gap);

    if ov.history.is_empty() {
        list_col = list_col.push(
            container(
                text("No notifications in history.")
                    .size(fs)
                    .color(theme.muted),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        );
    } else {
        // Render in reverse so newest is at the bottom.
        // Compute approximate row height from body text so ShapeBox
        // and content are both fixed at the same size (Fill+Shrink
        // collapses to 0 in iced 0.14).
        for toast in ov.history.iter().rev() {
            let id = toast.id;
            let log_now = ov.should_log_icon(id);
            let is_sel = ov.selected_history_id == Some(id);

            // Icon size matches the launcher slider setting. The hexagon
            // keeps its original outline (1.40× box and its corner cut); the
            // avatar fills it and is cut to the same shape.
            let icon_size = settings.bar.launcher_icon_size as f32;
            let icon_hex_size = history_icon_hex_size(icon_size);
            let icon_hex_cut: u16 = history_icon_hex_cut(icon_size);
            let icon_shape = ShapeType::Hexagon { cut: icon_hex_cut };

            // The bell stands in wherever there is no icon to draw.
            let bell = || -> Element<'a, NotifMessage> {
                container(text("🔔").size(icon_size * 0.7))
                    .width(Length::Fixed(icon_size))
                    .height(Length::Fixed(icon_size))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .into()
            };

            let existing_path = toast
                .avatar_path
                .as_deref()
                .filter(|path| std::path::Path::new(path).exists());
            if let Some(path) = existing_path {
                crate::dbg_log!("[notif-render] id={} icon=OK {}", id, path);
            } else if log_now {
                match toast.avatar_path.as_deref() {
                    Some(path) => {
                        crate::dbg_log!("[notif-render] id={} icon=MISSING {}", id, path)
                    }
                    None => crate::dbg_log!("[notif-render] id={} icon=NONE", id),
                }
            }

            let icon_hex_bg = ShapeBox::new()
                .shape(icon_shape)
                .background(theme.background)
                .size(Length::Fixed(icon_hex_size), Length::Fixed(icon_hex_size));

            let icon_hex_outline = ShapeBox::new()
                .shape(icon_shape)
                .background(iced::Color::TRANSPARENT)
                .border(hex_to_color(&toast.border_color), theme.border_width)
                .size(Length::Fixed(icon_hex_size), Length::Fixed(icon_hex_size));

            // Use the masked avatar when it decodes; only build the old
            // contained icon widget for the fallback cases.
            let icon_content: Element<'a, NotifMessage> = if let Some(masked) = existing_path
                .and_then(|path| {
                    masked_avatar(path, icon_shape, icon_hex_size, 0.0, theme.border_width)
                }) {
                masked
            } else {
                let inner_icon: Element<'a, NotifMessage> = if let Some(path) = existing_path {
                    crate::libraries::ui::path_icon(path, icon_size, iced::ContentFit::Contain)
                } else {
                    bell()
                };
                let icon_clipped = container(inner_icon)
                    .width(Length::Fixed(icon_size))
                    .height(Length::Fixed(icon_size))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .clip(true);
                container(icon_clipped)
                    .width(Length::Fixed(icon_hex_size))
                    .height(Length::Fixed(icon_hex_size))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .into()
            };

            let icon_elem: Element<'a, NotifMessage> = Stack::new()
                .push(icon_hex_bg.view())
                .push(icon_content)
                .push(icon_hex_outline.view())
                .into();

            // Delegate to shared helper — must match scroll_offset_for_selected.
            let row_h = history_row_height(toast, row_w, fs, fs_sm, icon_size);

            let border_col = if is_sel { theme.success } else { theme.border };
            let border_w = if is_sel {
                theme.control_border_width * 2.0
            } else {
                theme.control_border_width
            };

            let row_bg = ShapeBox::new()
                .shape(ShapeType::Hexagon { cut: box_cut(theme.scale) })
                .background(if is_sel {
                    theme.surface_alt
                } else {
                    theme.background
                })
                .border(border_col, border_w)
                .size(Length::Fixed(row_w), Length::Fixed(row_h));

            let text_col = column![
                row![
                    text(toast.summary.as_str())
                        .size(fs)
                        .bold()
                        .color(theme.text),
                    iced::widget::space::horizontal(),
                    text(format!("{} • {}", toast.app_name, toast.timestamp))
                        .size(fs_sm)
                        .color(theme.muted),
                ]
                .align_y(iced::alignment::Vertical::Center),
                text(toast.body.as_str())
                    .size(fs_sm)
                    .color(theme.text)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            ]
            .spacing(4)
            .width(Length::Fill);

            let inner_row = row![icon_elem, container(text_col).width(Length::Fill),]
                .spacing(16)
                .align_y(iced::alignment::Vertical::Top);

            let row_content = container(inner_row)
                .width(Length::Fixed(row_w))
                .height(Length::Fixed(row_h))
                .padding(iced::Padding {
                    top: 12.0,
                    right: 20.0,
                    bottom: 12.0,
                    left: 20.0,
                })
                .align_y(iced::alignment::Vertical::Top);

            let stack = Stack::new().push(row_bg.view()).push(row_content);

            let btn = button(stack)
                .on_press(NotifMessage::HistorySelect(toast.id))
                .padding(0)
                .width(Length::Fixed(row_w))
                .height(Length::Fixed(row_h))
                .style(flat_btn);

            list_col = list_col.push(btn);
        }
    }

    let pos_label = if let Some(id) = ov.selected_history_id {
        if let Some(i) = ov.history.iter().position(|t| t.id == id) {
            // Render order is reversed: position in list (1-indexed, top-down)
            // = history.len() - i
            format!("{} / {}", ov.history.len() - i, ov.history.len())
        } else {
            format!("{} items", ov.history.len())
        }
    } else if !ov.history.is_empty() {
        format!("{} items", ov.history.len())
    } else {
        String::new()
    };

    let header_row = inset_row(
        row![
            text("📜 NOTIFICATION HISTORY")
                .size(fs)
                .bold()
                .color(theme.text),
            iced::widget::space::horizontal(),
            text(pos_label).size(fs_sm).bold().color(theme.muted),
            hex_button(
                text("Clear All").size(fs_sm).bold().color(theme.danger),
                Some(NotifMessage::ClearHistory),
                theme.background,
                theme.danger,
                1.0,
                box_cut(theme.scale),
                Padding::from([6.0, 12.0]),
                Length::Shrink,
            ),
        ]
        .align_y(iced::alignment::Vertical::Center),
        header_inset,
    );

    let list_container = container(
        scrollable(list_col)
            .id(iced::widget::Id::new("history_list"))
            .style(overlay_scroll_style(theme))
            // The drawer opens on the newest entry, at the bottom.
            .anchor_bottom()
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(inset_x(body_inset));

    let footer_row = inset_row(
        text("↑/↓ Navigate  •  Enter to jump  •  Delete to remove  •  ESC to dismiss")
            .size(fs_sm)
            .color(theme.muted)
            .align_x(Alignment::Center),
        footer_inset,
    );

    themed_hex_card(
        win_w,
        win_h,
        cut_f,
        angle_deg,
        theme,
        column![header_row, list_container, footer_row]
            .spacing(14)
            .padding(inset_top_bottom(20.0, 20.0)),
    )
}

// ── Avatar masking ────────────────────────────────────────────────

/// One icon frame box with optional background and border.
fn icon_frame_box<'a>(
    shape: ShapeType,
    box_size: f32,
    slant_width: f32,
    background: iced::Color,
    border: iced::Color,
    border_width: f32,
) -> Element<'a, NotifMessage> {
    let mut b = ShapeBox::new()
        .shape(shape)
        .background(background)
        .border(border, border_width)
        .size(Length::Fixed(box_size), Length::Fixed(box_size));
    if matches!(shape, ShapeType::Slant { .. }) {
        b = b.slant_width(slant_width);
    }
    b.view()
}

/// Whether a point lies inside the outline path that `ShapeBox` strokes in a
/// `w`×`h` box. The mask ends at the border's centre line, so the stroke
/// covers the image edge and no image pixels show outside the outline.
fn point_in_shape(
    shape: &ShapeType,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    slant_width: f32,
    border_width: f32,
) -> bool {
    let half = border_width.max(0.0) / 2.0;
    if x < half || y < half || x > w - half || y > h - half {
        return false;
    }
    match *shape {
        ShapeType::Flat => true,
        ShapeType::Rounded(radius) => {
            let r = (radius as f32).min(w / 2.0).min(h / 2.0);
            if r <= 0.0 {
                return true;
            }
            let min_x = half + r;
            let max_x = w - half - r;
            let min_y = half + r;
            let max_y = h - half - r;
            let cx = if min_x <= max_x {
                x.clamp(min_x, max_x)
            } else {
                w / 2.0
            };
            let cy = if min_y <= max_y {
                y.clamp(min_y, max_y)
            } else {
                h / 2.0
            };
            let dx = x - cx;
            let dy = y - cy;
            dx * dx + dy * dy <= r * r
        }
        ShapeType::Hexagon { cut } => {
            let c = (cut as f32).min(w * 0.35).min(h * 0.45);
            let k = c + 2.0 * half;
            x + y >= k && (w - x) + y >= k && x + (h - y) >= k && (w - x) + (h - y) >= k
        }
        ShapeType::AngledHexagon { cut, angle_deg } => {
            let g = crate::libraries::style::AngledHexGeometry::new(w, h, cut, angle_deg);
            if g.dx <= 0.0 || g.dy <= 0.0 {
                return true;
            }
            let k = 1.0 + half * (1.0 / g.dx + 1.0 / g.dy);
            (x / g.dx) + (y / g.dy) >= k
                && ((w - x) / g.dx) + (y / g.dy) >= k
                && (x / g.dx) + ((h - y) / g.dy) >= k
                && ((w - x) / g.dx) + ((h - y) / g.dy) >= k
        }
        ShapeType::Slant { left, right } => {
            let span = (h - border_width).max(1.0);
            let run = crate::libraries::style::SlantAngle::new(slant_width.max(0.0) / span)
                .run((h - border_width).max(0.0));
            let run_for = |side: SlantSide| match side {
                SlantSide::Left => run,
                SlantSide::Right => -run,
            };
            let c = crate::libraries::style::slant_corners(
                w,
                half,
                h - half,
                run_for(left),
                run_for(right),
                half,
            );
            let verts = [
                (c.top_left.x, c.top_left.y),
                (c.top_right.x, c.top_right.y),
                (c.bottom_right.x, c.bottom_right.y),
                (c.bottom_left.x, c.bottom_left.y),
            ];
            let mut sign = 0.0_f32;
            for i in 0..verts.len() {
                let (x1, y1) = verts[i];
                let (x2, y2) = verts[(i + 1) % verts.len()];
                let cross = (x2 - x1) * (y - y1) - (y2 - y1) * (x - x1);
                if cross.abs() < 1e-6 {
                    continue;
                }
                if sign == 0.0 {
                    sign = cross.signum();
                } else if cross.signum() != sign {
                    return false;
                }
            }
            true
        }
    }
}

type IconMaskCache =
    std::sync::Mutex<std::collections::HashMap<String, iced::widget::image::Handle>>;

fn icon_mask_cache() -> &'static IconMaskCache {
    static CACHE: std::sync::OnceLock<IconMaskCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Nanosecond modification time and size of a file. A changed stamp gives
/// the avatar mask a new cache key, so an edited image redraws without a
/// service restart.
fn avatar_file_stamp(path: &str) -> (u128, u64) {
    match std::fs::metadata(path) {
        Ok(m) => {
            let modified = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            (modified, m.len())
        }
        Err(_) => (0, 0),
    }
}

type AvatarStampCache =
    std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, (u128, u64))>>;

fn avatar_stamp_cache() -> &'static AvatarStampCache {
    static CACHE: std::sync::OnceLock<AvatarStampCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

const AVATAR_STAMP_TTL: std::time::Duration = std::time::Duration::from_secs(1);

/// Check the file stamp at most once per second so animated toasts do not
/// call `stat` on every redraw.
fn avatar_file_stamp_cached(path: &str) -> (u128, u64) {
    let now = std::time::Instant::now();
    if let Ok(cache) = avatar_stamp_cache().lock() {
        if let Some((checked_at, stamp)) = cache.get(path) {
            if now.duration_since(*checked_at) < AVATAR_STAMP_TTL {
                return *stamp;
            }
        }
    }
    let stamp = avatar_file_stamp(path);
    if let Ok(mut cache) = avatar_stamp_cache().lock() {
        if cache.len() >= 128 {
            cache.clear();
        }
        cache.insert(path.to_string(), (now, stamp));
    }
    stamp
}

fn avatar_mask_key(
    path: &str,
    stamp: (u128, u64),
    shape: ShapeType,
    box_size: f32,
    slant_width: f32,
    border_width: f32,
) -> String {
    let (modified, len) = stamp;
    format!(
        "{}|{}|{}|{:?}|{:.2}|{:.2}|{:.2}",
        path, modified, len, shape, box_size, slant_width, border_width
    )
}

/// Render an SVG to a `pixels`×`pixels` RGBA pixmap that fills the square,
/// center-cropping any non-square canvas. The output has premultiplied alpha,
/// as produced by resvg.
fn render_svg_square(bytes: &[u8], pixels: u32) -> Option<Vec<u8>> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let (src_w, src_h) = (size.width(), size.height());
    if !(src_w > 0.0 && src_h > 0.0) {
        return None;
    }
    let target = pixels as f32;
    let scale = (target / src_w).max(target / src_h);
    let tx = (target - src_w * scale) / 2.0;
    let ty = (target - src_h * scale) / 2.0;
    let transform = resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pixels, pixels)?;
    let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        resvg::render(&tree, transform, &mut pixmap.as_mut());
    }));
    if rendered.is_err() {
        return None;
    }
    Some(pixmap.take())
}

/// Decode an image file (raster or SVG) to a square RGBA buffer, center
/// cropping any non-square image.
fn decode_avatar_square(path: &str, pixels: u32) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    if path.to_ascii_lowercase().ends_with(".svg") {
        return render_svg_square(&bytes, pixels);
    }
    let decoded = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (src_w, src_h) = decoded.dimensions();
    let side = src_w.min(src_h);
    if side == 0 {
        return None;
    }
    let x0 = (src_w - side) / 2;
    let y0 = (src_h - side) / 2;
    let square = image::imageops::crop_imm(&decoded, x0, y0, side, side).to_image();
    let resized = image::imageops::resize(
        &square,
        pixels,
        pixels,
        image::imageops::FilterType::Triangle,
    );
    Some(resized.into_raw())
}

/// Clear the alpha of every pixel outside the icon outline.
fn mask_rgba_to_shape(
    rgba: &mut [u8],
    pixels: u32,
    shape: ShapeType,
    box_size: f32,
    slant_width: f32,
    border_width: f32,
) {
    for y in 0..pixels {
        let ly = (y as f32 + 0.5) / pixels as f32 * box_size;
        for x in 0..pixels {
            let lx = (x as f32 + 0.5) / pixels as f32 * box_size;
            if !point_in_shape(
                &shape,
                lx,
                ly,
                box_size,
                box_size,
                slant_width,
                border_width,
            ) {
                let alpha_index = ((y * pixels + x) * 4 + 3) as usize;
                if let Some(alpha) = rgba.get_mut(alpha_index) {
                    *alpha = 0;
                }
            }
        }
    }
}

/// Decode an avatar, center-crop it to a square, scale it to the frame and
/// clear every pixel outside `shape`. Results are cached because toasts
/// redraw on each animation frame; the cache key includes the file's change
/// time and size so an edited avatar refreshes. SVG files are rasterized
/// first and masked the same way as raster images.
fn masked_avatar<'a>(
    path: &str,
    shape: ShapeType,
    box_size: f32,
    slant_width: f32,
    border_width: f32,
) -> Option<Element<'a, NotifMessage>> {
    let stamp = avatar_file_stamp_cached(path);
    let key = avatar_mask_key(path, stamp, shape, box_size, slant_width, border_width);
    if let Some(handle) = icon_mask_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(&key).cloned())
    {
        return Some(avatar_image(handle, box_size));
    }

    // Supersample the mask so the cut edges stay smooth at display size.
    let pixels = (box_size.max(1.0) * 3.0).round().clamp(8.0, 1024.0) as u32;
    let mut rgba = decode_avatar_square(path, pixels)?;
    mask_rgba_to_shape(
        &mut rgba,
        pixels,
        shape,
        box_size,
        slant_width,
        border_width,
    );
    let handle = iced::widget::image::Handle::from_rgba(pixels, pixels, rgba);
    if let Ok(mut cache) = icon_mask_cache().lock() {
        if cache.len() >= 128 {
            cache.clear();
        }
        cache.insert(key, handle.clone());
    }
    Some(avatar_image(handle, box_size))
}

fn avatar_image<'a>(
    handle: iced::widget::image::Handle,
    box_size: f32,
) -> Element<'a, NotifMessage> {
    iced::widget::image(handle)
        .width(Length::Fixed(box_size))
        .height(Length::Fixed(box_size))
        .content_fit(iced::ContentFit::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_frames_keep_their_original_outline() {
        let (shape, size) = notif_icon_box_shape("hex", 80.0);
        assert!((size - 102.4).abs() < 0.01);
        assert_eq!(shape, ShapeType::Hexagon { cut: 25 });
        assert_eq!(history_icon_hex_size(100.0), 140.0);
        assert_eq!(history_icon_hex_cut(100.0), 41);

        // The other shapes keep their original boxes too.
        let (_, slant) = notif_icon_box_shape("slant", 80.0);
        assert_eq!(slant, 92.0);
        let (_, flat) = notif_icon_box_shape("flat", 80.0);
        assert_eq!(flat, 84.0);
        let (rounded, rounded_size) = notif_icon_box_shape("rounded", 80.0);
        assert_eq!(rounded, ShapeType::Rounded(12));
        assert_eq!(rounded_size, 88.0);
    }

    #[test]
    fn avatar_mask_matches_the_outline_shape() {
        let bw = 2.0;
        let (shape, box_size) = notif_icon_box_shape("hex", 80.0);
        assert!(point_in_shape(
            &shape,
            box_size / 2.0,
            box_size / 2.0,
            box_size,
            box_size,
            0.0,
            bw
        ));
        // The corners are cut away at the border line, not outside it.
        assert!(!point_in_shape(
            &shape, 1.0, 1.0, box_size, box_size, 0.0, bw
        ));
        if let ShapeType::Hexagon { cut } = shape {
            let c = cut as f32 + bw;
            assert!(!point_in_shape(
                &shape,
                c * 0.49,
                c * 0.49,
                box_size,
                box_size,
                0.0,
                bw
            ));
            assert!(point_in_shape(
                &shape,
                c * 0.6,
                c * 0.6,
                box_size,
                box_size,
                0.0,
                bw
            ));
            // Nothing outside the stroke remains visible.
            assert!(!point_in_shape(
                &shape, 0.5, 20.0, box_size, box_size, 0.0, bw
            ));
        } else {
            panic!("hex shape expected");
        }

        let rounded = ShapeType::Rounded(12);
        assert!(point_in_shape(&rounded, 56.0, 56.0, 112.0, 112.0, 0.0, bw));
        assert!(!point_in_shape(&rounded, 1.0, 1.0, 112.0, 112.0, 0.0, bw));

        let slant = ShapeType::Slant {
            left: SlantSide::Right,
            right: SlantSide::Right,
        };
        assert!(point_in_shape(&slant, 56.0, 56.0, 104.0, 104.0, 12.0, bw));
        assert!(!point_in_shape(&slant, 2.0, 2.0, 104.0, 104.0, 12.0, bw));
    }

    #[test]
    fn icon_fit_keeps_every_shape_inside_the_body() {
        assert_eq!(fit_notif_icon_size("hex", 80.0, 122.0), 80.0);
        assert!(fit_notif_icon_size("hex", 96.0, 122.0) < 96.0);
        let with_actions = fit_notif_icon_size("hex", 96.0, 106.0);
        assert!((80.0..96.0).contains(&with_actions));
        for name in ["hex", "slant", "flat", "rounded"] {
            let fitted = fit_notif_icon_size(name, 128.0, 90.0);
            let (_, box_size) = notif_icon_box_shape(name, fitted);
            assert!(box_size <= 90.01, "{name} box {box_size}");
        }
    }

    #[test]
    fn avatar_mask_matches_the_outline_for_every_icon_shape() {
        let bw = 6.0;
        let pixels = 72u32;
        for name in ["hex", "slant", "flat", "rounded"] {
            let (shape, box_size) = notif_icon_box_shape(name, 80.0);
            let slant_width = 80.0 * 0.15;
            let mut rgba = vec![255u8; (pixels * pixels * 4) as usize];
            mask_rgba_to_shape(&mut rgba, pixels, shape, box_size, slant_width, bw);
            let alpha = |lx: f32, ly: f32| -> u8 {
                let x = ((lx / box_size) * pixels as f32).floor() as u32;
                let y = ((ly / box_size) * pixels as f32).floor() as u32;
                let index = ((y.min(pixels - 1) * pixels + x.min(pixels - 1)) * 4 + 3) as usize;
                rgba[index]
            };
            assert_eq!(alpha(box_size / 2.0, box_size / 2.0), 255, "{name} center");
            assert_eq!(alpha(bw * 0.25, box_size / 2.0), 0, "{name} outer edge");
            let corner_inside = alpha(bw / 2.0 + 1.5, bw / 2.0 + 1.5) > 0;
            match name {
                "flat" => assert!(corner_inside, "flat corner"),
                "hex" | "rounded" => assert!(!corner_inside, "{name} corner cut"),
                _ => {}
            }
            if name == "slant" {
                let half = bw / 2.0;
                let c = crate::libraries::style::slant_corners(
                    box_size,
                    half,
                    box_size - half,
                    -slant_width,
                    -slant_width,
                    half,
                );
                let mx = (c.top_left.x + c.bottom_left.x) / 2.0;
                let my = (c.top_left.y + c.bottom_left.y) / 2.0;
                let (dx, dy) = (
                    c.bottom_left.x - c.top_left.x,
                    c.bottom_left.y - c.top_left.y,
                );
                let len = (dx * dx + dy * dy).sqrt();
                let (nx, ny) = (-dy / len, dx / len);
                assert_eq!(alpha(mx + nx * 2.0, my + ny * 2.0), 0, "slant outside");
                assert_eq!(alpha(mx - nx * 2.0, my - ny * 2.0), 255, "slant inside");
            }
        }
    }

    #[test]
    fn svg_avatar_is_rasterized_and_masked() {
        let dir = std::env::temp_dir();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let file = dir.join(format!(
            "moonbeauty_icon_test_{}_{}.svg",
            std::process::id(),
            stamp
        ));
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#ff0000"/></svg>"##;
        std::fs::write(&file, svg).unwrap();
        let path = file.to_string_lossy().into_owned();
        let pixels = 32;
        let rgba = decode_avatar_square(&path, pixels).expect("SVG decodes");
        assert_eq!(rgba.len(), (pixels * pixels * 4) as usize);
        let center = ((pixels / 2 * pixels + pixels / 2) * 4) as usize;
        assert!(rgba[center + 3] > 0, "SVG center must be opaque");
        assert!(rgba[center] > 0, "SVG center must keep its red");
        let (shape, box_size) = notif_icon_box_shape("hex", 80.0);
        assert!(masked_avatar(&path, shape, box_size, 12.0, 6.0).is_some());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn avatar_cache_key_changes_when_the_file_changes() {
        let dir = std::env::temp_dir();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let file = dir.join(format!(
            "moonbeauty_icon_cache_test_{}_{}",
            std::process::id(),
            stamp
        ));
        std::fs::write(&file, b"one").unwrap();
        let path = file.to_string_lossy().into_owned();
        let (shape, box_size) = notif_icon_box_shape("hex", 80.0);
        let first = avatar_mask_key(&path, avatar_file_stamp(&path), shape, box_size, 12.0, 6.0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&file, b"two-two").unwrap();
        let second = avatar_mask_key(&path, avatar_file_stamp(&path), shape, box_size, 12.0, 6.0);
        assert_ne!(first, second);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn avatar_mask_matches_the_history_hexagon_outline() {
        let shape = ShapeType::Hexagon {
            cut: history_icon_hex_cut(100.0),
        };
        let size = history_icon_hex_size(100.0);
        let bw = 2.0;
        assert!(point_in_shape(
            &shape,
            size / 2.0,
            size / 2.0,
            size,
            size,
            0.0,
            bw
        ));
        assert!(!point_in_shape(&shape, 1.0, 1.0, size, size, 0.0, bw));
    }
}
