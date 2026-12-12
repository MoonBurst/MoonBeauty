use super::*;
use moonbeauty::overlays::launcher::LauncherMessage;

impl MoonBeautyApp {
    pub(crate) fn handle_launcher(&mut self, msg: LauncherMessage) -> Command<Message> {
        match msg {
            LauncherMessage::EnterPressed => {
                if self.launcher.search_query.trim().to_lowercase() == "music" {
                    if self.launcher.music_focus_idx == 0 {
                        return self.handle_launcher(LauncherMessage::MusicPlaySelected);
                    } else {
                        return self.handle_launcher(LauncherMessage::MusicTriggerAction);
                    }
                } else if let Some(selected) = self
                    .launcher
                    .filtered_apps
                    .get(self.launcher.selected_index)
                {
                    return self
                        .handle_launcher(LauncherMessage::ExecuteApp(selected.exec.clone()));
                }
                Command::none()
            }
            LauncherMessage::Dismiss => self.close_or_exit(),
            LauncherMessage::ExecuteApp(cmd) => {
                // Math result — copy to clipboard and close
                if let Some(result) = cmd.strip_prefix("math:") {
                    let result = result.to_string();
                    crate::dbg_log!("[launcher] math result -> wl-copy: {}", result);
                    let _ = std::process::Command::new("notify-send")
                        .args(["-a", "Launcher", "Copied", &result])
                        .spawn();
                    return self.run_and_close_or_exit(async move {
                        let _ = tokio::process::Command::new("wl-copy")
                            .arg(&result)
                            .status()
                            .await;
                    });
                }

                if let Some(definition) = cmd.strip_prefix("dict:") {
                    // Ignore sentinel entries (pending/hint)
                    if definition == "__pending__" || definition == "__hint__" {
                        return Command::none();
                    }
                    let def = definition.to_string();
                    crate::dbg_log!(
                        "[launcher] dict copy: {}...",
                        def.chars().take(40).collect::<String>()
                    );
                    let _ = std::process::Command::new("notify-send")
                        .args(["-a", "Dictionary", "Copied", &def])
                        .spawn();
                    return self.run_and_close_or_exit(async move {
                        let _ = tokio::process::Command::new("wl-copy")
                            .arg(&def)
                            .status()
                            .await;
                    });
                }

                if let Some(key) = cmd.strip_prefix("pass:") {
                    crate::dbg_log!("[launcher] pass copy: {}", key);
                    // Detached: `pass -c` may block on GPG pinentry, so we
                    // spawn it as its own process and exit immediately.
                    // The `sh -c '... "$1"' -- <key>` pattern prevents shell
                    // injection when the key has special chars.
                    let _ = std::process::Command::new("sh")
                        .arg("-c")
                        .arg(
                            r#"pass -c "$1" 2>&1 && notify-send -a 'Password Store' 'Copied' "$1""#,
                        )
                        .arg("--")
                        .arg(key)
                        .spawn();
                    return self.close_or_exit();
                }

                // Web entries from the launcher: either a typed URL or a
                // prepared search URL, both opened with the default browser.
                if let Some(url) = cmd
                    .strip_prefix("url:")
                    .or_else(|| cmd.strip_prefix("search:"))
                {
                    let url = url.to_string();
                    return self.run_and_close_or_exit(async move {
                        AppLauncher::open_url(&url).await;
                    });
                }

                if let Some(target_str) = cmd.strip_prefix("internal:") {
                    if let Some(target) = OverlayTarget::from_str(target_str) {
                        if self.is_standalone {
                            self.spawn_standalone(target);
                            std::process::exit(0);
                        } else {
                            return self.open_in_process_overlay(target);
                        }
                    }
                }
                self.run_and_close_or_exit(async move {
                    AppLauncher::launch(&cmd).await;
                })
            }
            LauncherMessage::SelectNext
            | LauncherMessage::SelectPrev
            | LauncherMessage::SelectDown
            | LauncherMessage::SelectUp => {
                let cmd = self.launcher.update(msg);

                // If we are in music mode, the launcher update already returns a scroll task for "music_scroll"
                if self.launcher.search_query.trim().to_lowercase() == "music" {
                    return cmd.map(Message::Launcher);
                }

                let idx = self.launcher.selected_index;
                let math_count = self
                    .launcher
                    .filtered_apps
                    .iter()
                    .filter(|a| a.exec.starts_with("math:"))
                    .count();

                let y = if idx < math_count {
                    let row = idx / 3;
                    (row as f32) * (76.0 + 6.0)
                } else {
                    let math_rows = math_count.div_ceil(3);
                    let math_height = if math_rows > 0 {
                        (math_rows as f32) * 76.0 + ((math_rows - 1) as f32) * 6.0 + 10.0
                    } else {
                        0.0
                    };

                    let app_idx = idx - math_count;
                    let icon_size = self.settings.bar.launcher_icon_size as f32;
                    let row_h = icon_size * 1.4 + 20.0;
                    math_height + (app_idx as f32) * (row_h + 12.0)
                };

                let scroll_y = (y - 150.0).max(0.0);

                crate::dbg_log!("[launcher-handler] scroll_to y={}", scroll_y);

                let scroll_cmd = iced::widget::operation::scroll_to(
                    iced::widget::Id::new("launcher_scroll"),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: 0.0,
                        y: scroll_y,
                    },
                );

                Command::batch([cmd.map(Message::Launcher), scroll_cmd])
            }
            _ => self.launcher.update(msg).map(Message::Launcher),
        }
    }
}
