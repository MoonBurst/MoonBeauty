use iced::widget::{button, column, container, row, text, Stack};
use iced::{Alignment, Element, Length};

use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::shape_box::{ShapeBox, ShapeType};
use crate::libraries::style::TextExt;
use crate::libraries::style::flat_btn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Sleep,
    Logout,
    Reboot,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum PowerMessage {
    Select(PowerAction),
    Confirm(PowerAction),
    Dismiss,
}

pub struct PowerOverlay {
    pub confirming: Option<PowerAction>,
}

impl Default for PowerOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl PowerOverlay {
    pub fn new() -> Self {
        Self { confirming: None }
    }

    pub fn update(&mut self, message: PowerMessage) -> Option<PowerAction> {
        match message {
            PowerMessage::Select(act) => match act {
                PowerAction::Lock | PowerAction::Sleep => Some(act),
                PowerAction::Logout | PowerAction::Reboot | PowerAction::Shutdown => {
                    if self.confirming == Some(act) {
                        self.confirming = None;
                        Some(act)
                    } else {
                        self.confirming = Some(act);
                        None
                    }
                }
            },
            PowerMessage::Confirm(act) => {
                self.confirming = None;
                Some(act)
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

        let mut list_col = column![].spacing(10);
        for (action, icon, title, desc) in actions {
            let is_confirming = self.confirming == Some(action);
            let display_title = if is_confirming {
                format!("⚠️ Confirm {}?", title)
            } else {
                title.to_string()
            };

            let title_col = if is_confirming {
                theme.danger
            } else {
                theme.text
            };

            let row_item = button(
                row![
                    text(icon).size(26),
                    column![
                        text(display_title)
                            .size((theme.font_size_overlay) as f32)
                            .bold()
                            .color(title_col),
                        text(desc)
                            .size((theme.font_size_normal - 3) as f32)
                            .color(theme.muted),
                    ]
                    .spacing(2),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            )
            .on_press(PowerMessage::Select(action))
            .padding(14)
            .width(Length::Fill)
            .style(flat_btn);

            list_col = list_col.push(row_item);
        }

        let card_bg = ShapeBox::new()
            .shape(ShapeType::Rounded(12))
            .background(theme.background)
            .border(theme.border, theme.border_width);

        let card_content = container(
            column![
                text("⚡ POWER & SESSION")
                    .size((theme.font_size_overlay) as f32)
                    .color(theme.text),
                list_col,
                text("Press action to execute  •  ESC to dismiss")
                    .size(11)
                    .color(theme.muted)
                    .align_x(Alignment::Center),
            ]
            .spacing(14)
            .padding(24),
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
