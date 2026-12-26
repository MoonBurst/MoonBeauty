use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Element, Task};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings};
use zeroize::Zeroize;

use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::shape_box::{hex_insets, inset_row, themed_hex_card};
use crate::libraries::style::{
    box_cut, hex_button, inset_top_bottom, overlay_input_padding, overlay_input_style, shell_font,
    TextExt,
};

pub const ASKPASS_INPUT_ID: &str = "mbs_askpass_input";

#[derive(Debug, Clone)]
pub enum Message {
    InputChanged(String),
    Submit,
    Cancel,
    Refocus,
}

crate::no_layershell_action!(Message);

struct AskpassApp {
    prompt: String,
    password: String,
    out_path: Option<std::path::PathBuf>,
    theme: ShellTheme,
}

impl AskpassApp {
    fn new_app(
        prompt: String,
        out_path: Option<std::path::PathBuf>,
        theme: ShellTheme,
    ) -> (Self, Task<Message>) {
        let app = Self {
            prompt,
            password: String::new(),
            out_path,
            theme,
        };
        let focus = Task::batch([
            iced::widget::operation::focus(ASKPASS_INPUT_ID),
            Task::perform(
                async { tokio::time::sleep(std::time::Duration::from_millis(80)).await },
                |_| Message::Refocus,
            ),
        ]);
        (app, focus)
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::InputChanged(s) => {
                self.password = s;
                Task::none()
            }
            Message::Refocus => iced::widget::operation::focus(ASKPASS_INPUT_ID),
            Message::Submit => {
                let payload = format!("{}\n", self.password);
                if let Some(ref out_path) = self.out_path {
                    if let Err(e) =
                        crate::libraries::process::private_write_file(out_path, payload.as_bytes())
                    {
                        eprintln!("[askpass] write failed: {e}");
                        self.password.zeroize();
                        std::process::exit(1);
                    }
                } else {
                    print!("{payload}");
                }
                self.password.zeroize();
                std::process::exit(0);
            }
            Message::Cancel => {
                self.password.zeroize();
                std::process::exit(1);
            }
        }
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        crate::escape_subscription!(Message::Cancel)
    }

    fn view(&self) -> Element<'_, Message> {
        let win_w = 520.0_f32;
        let win_h = 230.0_f32;
        let theme = &self.theme;
        let cut_f = theme.overlay_cut.min(24.0);
        let angle_deg = theme.overlay_angle;
        let (header_inset, body_inset, footer_inset) = hex_insets(cut_f, angle_deg, win_w, win_h);

        let fs = theme.font_size_overlay.max(14) as f32;
        let fs_sm = (fs * 0.85).max(11.0);
        let bg_col = theme.background;
        let surf_col = theme.surface_alt;
        let text_col = theme.text;
        let muted_col = theme.muted;
        let suc_col = theme.success;
        let danger_col = theme.danger;

        let header = inset_row(
            row![
                text("🔒 SUDO AUTHENTICATION")
                    .size(fs)
                    .bold()
                    .color(text_col),
                iced::widget::space::horizontal(),
            ]
            .align_y(Alignment::Center),
            header_inset,
        );

        let prompt_txt = text(&self.prompt)
            .size(fs_sm)
            .color(muted_col)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph);

        let input = text_input("Password...", &self.password)
            .id(ASKPASS_INPUT_ID)
            .font(shell_font(iced::font::Weight::Normal))
            .secure(true)
            .on_input(Message::InputChanged)
            .on_submit(Message::Submit)
            .padding(overlay_input_padding(theme))
            .size(fs)
            .style(overlay_input_style(theme));

        let cut = box_cut(theme.scale);
        let cancel_btn = hex_button(
            text("Cancel").size(fs_sm).bold().color(danger_col),
            Some(Message::Cancel),
            surf_col,
            danger_col,
            1.0,
            cut,
            iced::Padding::from([6.0 * theme.scale, 14.0 * theme.scale]),
            iced::Length::Shrink,
        );

        let ok_btn = hex_button(
            text("Authenticate").size(fs_sm).bold().color(bg_col),
            Some(Message::Submit),
            suc_col,
            suc_col,
            1.0,
            cut,
            iced::Padding::from([6.0 * theme.scale, 16.0 * theme.scale]),
            iced::Length::Shrink,
        );

        let body = inset_row(
            column![
                prompt_txt,
                input,
                row![iced::widget::space::horizontal(), cancel_btn, ok_btn,]
                    .spacing(10.0 * theme.scale)
                    .align_y(Alignment::Center),
            ]
            .spacing(12.0 * theme.scale),
            body_inset,
        );

        let footer = inset_row(
            text("Enter to submit  •  ESC to cancel")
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
            column![header, body, footer]
                .spacing(12.0 * theme.scale)
                .padding(inset_top_bottom(18.0, 16.0)),
        )
    }
}

pub fn run_cli(args: &[String]) {
    let (out_path, prompt_parts): (Option<std::path::PathBuf>, Vec<String>) =
        if let Some(idx) = args.iter().position(|a| a == "--askpass-out") {
            let p = args.get(idx + 1).cloned().unwrap_or_default();
            let pb = std::path::PathBuf::from(&p);
            if p.is_empty() || !crate::libraries::process::path_is_under_mbs_tmp(&pb) {
                eprintln!("[askpass] rejecting unsafe output path: {:?}", p);
                std::process::exit(2);
            }
            (Some(pb), args.iter().skip(idx + 2).cloned().collect())
        } else if let Some(idx) = args.iter().position(|a| a == "--askpass") {
            (None, args.iter().skip(idx + 1).cloned().collect())
        } else {
            return;
        };

    let joined = prompt_parts.join(" ").trim().to_string();
    let prompt = if joined.is_empty() {
        "Password required for sudo command:".to_string()
    } else {
        joined
    };

    let s = ShellSettings::load();
    let theme = ShellTheme::from_settings(&s);
    let layer = LayerShellSettings {
        size: Some((520, 230)),
        exclusive_zone: -1,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Overlay,
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        events_transparent: false,
        start_mode: iced_layershell::settings::StartMode::Active,
        ..Default::default()
    };

    let res = iced_layershell::application(
        move || AskpassApp::new_app(prompt.clone(), out_path.clone(), theme.clone()),
        || "mbs-askpass".to_string(),
        AskpassApp::update,
        AskpassApp::view,
    )
    .subscription(AskpassApp::subscription)
    .style(crate::libraries::style::clear_window)
    .settings(Settings {
        layer_settings: layer,
        ..Default::default()
    })
    .run();

    std::process::exit(if res.is_ok() { 0 } else { 1 });
}
