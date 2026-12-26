use crate::bar::tray::watcher::TrayMenuItem;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::shape_box::{box_cut, ShapeBox, ShapeType};
use crate::libraries::style::{fill_box, hover_btn, overlay_scroll_style};
use iced::widget::{button, column, container, scrollable, text, Stack};
use iced::{Element, Length, Task};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings};

#[derive(Debug, Clone)]
pub enum Message {
    Dismiss,
    ClickItem(i32),
}

crate::no_layershell_action!(Message);

pub struct App {
    items: Vec<TrayMenuItem>,
    bus: String,
    menu_path: String,
    settings: ShellSettings,
    theme: ShellTheme,
}

impl App {
    fn new_app(flags: (Vec<TrayMenuItem>, String, String, ShellSettings)) -> (Self, Task<Message>) {
        let (items, bus, menu_path, settings) = flags;
        let theme = ShellTheme::from_settings(&settings);
        (
            Self {
                items,
                bus,
                menu_path,
                settings,
                theme,
            },
            Task::none(),
        )
    }

    fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Dismiss => {
                std::process::exit(0);
            }
            Message::ClickItem(id) => {
                if let Ok(rt) = tokio::runtime::Runtime::new() {
                    let _ = rt.block_on(async {
                        tokio::time::timeout(
                            std::time::Duration::from_secs(2),
                            crate::bar::tray::watcher::trigger_menu_item(
                                &self.bus,
                                &self.menu_path,
                                id,
                            ),
                        )
                        .await
                    });
                }
                std::process::exit(0);
            }
        }
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        crate::escape_subscription!(Message::Dismiss)
    }

    fn view(&self) -> Element<'_, Message> {
        let theme = &self.theme;
        let fs = self.settings.bar.tooltip_font_size;
        let surface_alt = theme.surface_alt;

        let mut col = column![].spacing(4).padding(16);

        for item in &self.items {
            if !item.visible {
                continue;
            }

            if item.label == "-" {
                let sep = container(text(""))
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .style(fill_box(surface_alt, 0.0));
                col = col.push(container(sep).padding([4, 0]));
                continue;
            }

            let fg = if item.enabled {
                theme.text
            } else {
                theme.muted
            };

            let btn = button(
                container(text(&item.label).size((fs) as f32).color(fg))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(iced::alignment::Vertical::Center)
                    .align_x(iced::alignment::Horizontal::Left)
                    .padding([0, 12]),
            )
            .on_press(Message::ClickItem(item.id))
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fixed(32.0))
            .style(hover_btn(
                None,
                Some(surface_alt),
                iced::Color::TRANSPARENT,
                0.0,
                0.0,
            ));

            col = col.push(btn);
        }

        let bg_shape = ShapeBox::new()
            .shape(ShapeType::Hexagon { cut: box_cut(theme.scale) })
            .background(theme.background)
            .border(theme.text, 1.5)
            .size(Length::Fill, Length::Fill);

        let content = Stack::new()
            .push(bg_shape.view())
            .push(
                scrollable(col)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(overlay_scroll_style(theme)),
            );
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

pub fn run(
    items: Vec<TrayMenuItem>,
    bus: String,
    menu_path: String,
    width: u32,
    height: u32,
) -> Result<(), iced_layershell::Error> {
    let s = ShellSettings::load();
    let bar_h = s.bar.bar_height as i32;
    let layer = LayerShellSettings {
        size: Some((width, height)),
        exclusive_zone: -1,
        anchor: Anchor::Top | Anchor::Right,
        layer: Layer::Overlay,
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        start_mode: std::env::var("MBS_OUTPUT")
            .ok()
            .map(iced_layershell::settings::StartMode::TargetScreen)
            .unwrap_or(iced_layershell::settings::StartMode::Active),
        margin: (bar_h + 8, 16, 0, 0),
        ..Default::default()
    };
    let _items_for_boot = items.clone();
    let _bus_for_boot = bus.clone();
    let _menu_for_boot = menu_path.clone();
    let _settings_for_boot = s.clone();
    iced_layershell::application(
        move || {
            App::new_app((
                _items_for_boot.clone(),
                _bus_for_boot.clone(),
                _menu_for_boot.clone(),
                _settings_for_boot.clone(),
            ))
        },
        || "mbs-tray-context".to_string(),
        App::update,
        App::view,
    )
    .subscription(App::subscription)
    .style(crate::libraries::style::clear_window)
    .settings(Settings {
        layer_settings: layer,
        ..Default::default()
    })
    .run()
}
