use iced::widget::{button, column, container, text, Row, Stack};
use iced::{Alignment, Element, Length};

use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::flat_btn;
use crate::libraries::style::shape_box::{ShapeBox, ShapeType};
use crate::libraries::style::TextExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Sleep,
    Logout,
    Reboot,
    Shutdown,
}

/// Tile order, and the order the arrow keys walk.
const ACTIONS: [PowerAction; 5] = [
    PowerAction::Lock,
    PowerAction::Sleep,
    PowerAction::Logout,
    PowerAction::Reboot,
    PowerAction::Shutdown,
];

const TILE_HEIGHT: f32 = 320.0;

#[derive(Debug, Clone)]
pub enum PowerMessage {
    Select(PowerAction),
    Confirm(PowerAction),
    MovePrev,
    MoveNext,
    Activate,
    Dismiss,
}

pub struct PowerOverlay {
    pub confirming: Option<PowerAction>,
    /// Highlighted tile; moved with the arrow keys.
    pub selected: usize,
}

impl Default for PowerOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl PowerOverlay {
    pub fn new() -> Self {
        Self {
            confirming: None,
            selected: 0,
        }
    }

    fn index_of(action: PowerAction) -> usize {
        ACTIONS.iter().position(|a| *a == action).unwrap_or(0)
    }

    /// Lock and Sleep act immediately; the rest arm a confirmation first.
    fn activate(&mut self, action: PowerAction) -> Option<PowerAction> {
        self.selected = Self::index_of(action);
        match action {
            PowerAction::Lock | PowerAction::Sleep => Some(action),
            PowerAction::Logout | PowerAction::Reboot | PowerAction::Shutdown => {
                if self.confirming == Some(action) {
                    self.confirming = None;
                    Some(action)
                } else {
                    self.confirming = Some(action);
                    None
                }
            }
        }
    }

    pub fn update(&mut self, message: PowerMessage) -> Option<PowerAction> {
        match message {
            PowerMessage::Select(action) => self.activate(action),
            PowerMessage::Confirm(action) => {
                self.confirming = None;
                self.selected = Self::index_of(action);
                Some(action)
            }
            PowerMessage::MovePrev => {
                self.selected = (self.selected + ACTIONS.len() - 1) % ACTIONS.len();
                None
            }
            PowerMessage::MoveNext => {
                self.selected = (self.selected + 1) % ACTIONS.len();
                None
            }
            PowerMessage::Activate => {
                let action = ACTIONS[self.selected.min(ACTIONS.len() - 1)];
                self.activate(action)
            }
            PowerMessage::Dismiss => {
                self.confirming = None;
                None
            }
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, PowerMessage> {
        let (win_w, win_h) = settings.get_window_size("power", 680, 520);
        let actions = [
            (
                PowerAction::Lock,
                "🔒",
                "Lock Session",
                "Lock display with PAM authentication",
            ),
            (
                PowerAction::Sleep,
                "🌙",
                "Sleep",
                "Suspend system into standby",
            ),
            (
                PowerAction::Logout,
                "🚪",
                "Log Out",
                "Exit current desktop compositor",
            ),
            (
                PowerAction::Reboot,
                "🔄",
                "Reboot",
                "Restart the computer and OS",
            ),
            (
                PowerAction::Shutdown,
                "⏻",
                "Power Off",
                "Safely shut down power",
            ),
        ];

        let mut tiles = Row::new()
            .spacing(16.0 * theme.scale)
            .width(Length::Fill)
            .height(Length::Fixed(TILE_HEIGHT));

        for (idx, (action, icon, title, desc)) in actions.iter().enumerate() {
            let is_selected = idx == self.selected;
            let is_confirming = self.confirming == Some(*action);
            let display_title = if is_confirming {
                format!("⚠️ Confirm {}?", title)
            } else {
                (*title).to_string()
            };

            let title_col = if is_confirming {
                theme.danger
            } else if is_selected {
                theme.text_strong
            } else {
                theme.text
            };
            let border = if is_confirming {
                theme.danger
            } else if is_selected {
                theme.text
            } else {
                theme.border
            };
            let bg = if is_selected || is_confirming {
                theme.surface_alt
            } else {
                theme.background
            };

            let tile_bg = ShapeBox::new()
                .shape(ShapeType::Rounded(12))
                .background(bg)
                .border(border, theme.border_width)
                .size(Length::Fill, Length::Fill);

            let tile_content = container(
                column![
                    text(*icon).size(34.0 * theme.scale),
                    text(display_title)
                        .size((theme.font_size_overlay) as f32)
                        .bold()
                        .color(title_col)
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                    text(*desc)
                        .size((theme.font_size_normal - 3) as f32)
                        .color(theme.muted)
                        .align_x(Alignment::Center)
                        .width(Length::Fill)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                ]
                .spacing(10.0 * theme.scale)
                .align_x(Alignment::Center)
                .width(Length::Fill),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(18.0 * theme.scale);

            let tile = button(
                container(Stack::new().push(tile_bg.view()).push(tile_content))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .on_press(PowerMessage::Select(*action))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(flat_btn);

            tiles = tiles.push(tile);
        }

        let footer = container(
            text("← → select  •  Enter to execute  •  ESC to dismiss")
                .size(11.0 * theme.scale)
                .color(theme.muted),
        )
        .width(Length::Fill)
        .center_x(Length::Fill);

        let card_bg = ShapeBox::new()
            .shape(ShapeType::Rounded(12))
            .background(theme.background)
            .border(theme.border, theme.border_width);

        let card_content = container(
            column![
                text("⚡ POWER & SESSION")
                    .size((theme.font_size_overlay) as f32)
                    .color(theme.text),
                container(tiles)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_y(Length::Fill),
                footer,
            ]
            .spacing(20.0 * theme.scale)
            .padding(28.0 * theme.scale)
            .width(Length::Fill)
            .height(Length::Fill),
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
