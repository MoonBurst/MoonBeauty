use iced::widget::{column, container, row, text};
use iced::{Alignment, Color, Element, Length, Task};

use crate::bar::weather::client::{WeatherAlert, WeatherData};
use crate::bar::weather::WeatherBackend;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::inset_y;
use crate::libraries::style::TextExt;

use crate::overlays::tooltip_common::InBarTooltipConfig;
pub use crate::overlays::tooltip_common::SlantedRowSpec;
use crate::overlays::tooltip_engine::TooltipShell;

const AUTO_MS: u128 = 20_000;

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Loaded(Option<WeatherData>),
    Dismiss,
    /// A press on a bar module under this dropdown's surface.
    CapsulePress(String),
}

pub struct App {
    pub shell: TooltipShell,
    weather: Option<WeatherData>,
    fetched: bool,
}

impl App {
    pub fn new_in_bar(cfg: &InBarTooltipConfig) -> (Self, Task<Message>) {
        let app = Self {
            shell: TooltipShell::from_config(cfg, 0, 0),
            weather: None,
            fetched: false,
        };
        let task = Task::perform(
            async { WeatherBackend::fetch().await.ok() },
            Message::Loaded,
        );
        (
            app,
            Task::batch(vec![task, TooltipShell::sleep_tick(8, Message::Tick)]),
        )
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Tick => {
                if let Some(next_ms) = self.shell.step_tick(AUTO_MS, true, None) {
                    return TooltipShell::sleep_tick(next_ms, Message::Tick);
                }
            }
            Message::Loaded(w) => {
                self.weather = w;
                self.fetched = true;
            }
            Message::Dismiss => {
                // `dismiss` starts the close; a press while it is closing picks
                // the dropdown back up from the frame on screen.
                if !self.shell.dismiss() && !self.shell.reopen() {
                    return Task::none();
                }
                return TooltipShell::sleep_tick(8, Message::Tick);
            }
            // The bar shell decides what a press under the dropdown opens.
            Message::CapsulePress(_) => {}
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let anim = self.shell.anim();
        let content = self.build_content(&self.shell.theme, &self.shell.settings, anim.opacity);
        // The dropdown surface also covers the bar row, so presses there go to
        // the module under the pointer: its own capsule closes it, another
        // module's takes over.
        self.shell.render_frame(
            &anim,
            content,
            Some(Box::new(|capsule: Option<&str>| match capsule {
                Some(id) => Message::CapsulePress(id.to_string()),
                None => Message::Dismiss,
            })),
        )
    }

    fn build_content<'a>(
        &'a self,
        t: &ShellTheme,
        settings: &ShellSettings,
        alpha: f32,
    ) -> Element<'a, Message> {
        let a = move |c: Color| Color {
            a: c.a * alpha,
            ..c
        };
        let text_col = a(t.text);
        let danger = a(t.danger);
        let warning = a(t.warning);

        let fs = settings.bar.tooltip_font_size;
        let spec = self.shell.row_spec(16.0);
        let vpad = 14.0;
        let gap = 8.0;

        let mut y = vpad;
        let mut col = column![].spacing(gap).width(Length::Fill);

        // Header
        let header_h = fs as f32 + 16.0;
        let title = match &self.weather.as_ref().map(|w| &w.alert) {
            Some(WeatherAlert::Danger(_)) => "DANGER",
            Some(WeatherAlert::Upcoming(_)) => "WARNING",
            _ => "LOCAL WEATHER",
        };
        let header_el = row![
            text(title).size((fs.max(12)) as f32).bold().color(
                if let Some(WeatherAlert::Danger(_)) = self.weather.as_ref().map(|w| &w.alert) {
                    danger
                } else {
                    text_col
                }
            ),
            iced::widget::space::horizontal(),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into();
        col = spec.push(col, &mut y, header_el, header_h, gap);

        if let Some(wx) = &self.weather {
            let cell_h = fs as f32 + 12.0;
            let mut list_col = column![].spacing(2).width(Length::Fill);

            for (i, line) in wx.tooltip_lines.iter().take(12).enumerate() {
                let color = if line.contains("Danger") || line.contains("Storm") {
                    danger
                } else if line.contains("Alert") || line.contains("Rain") || line.contains("Snow") {
                    warning
                } else {
                    text_col
                };

                let mut txt = text(line)
                    .size((fs) as f32)
                    .font(iced::Font::MONOSPACE)
                    .color(color)
                    .wrapping(iced::widget::text::Wrapping::None);
                if i == 0 {
                    txt = txt.bold();
                }
                let row_el = row![txt]
                    .align_y(Alignment::Center)
                    .width(Length::Fill)
                    .into();
                list_col = spec.push(list_col, &mut y, row_el, cell_h, 2.0);
            }

            col = col.push(list_col);
        } else if self.fetched {
            col = spec.push(col, &mut y, text("Weather unavailable").into(), 40.0, 0.0);
        }

        container(col)
            .padding(inset_y(vpad))
            .width(Length::Fixed(self.shell.surface_w))
            .height(Length::Fixed(self.shell.h as f32))
            .clip(true)
            .into()
    }
}
