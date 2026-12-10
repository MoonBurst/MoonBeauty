use iced::widget::{row, text};
use iced::{Alignment, Element};
use std::path::PathBuf;
use walkdir::WalkDir;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::inset_x;
use crate::overlays::list_shell::{ListFrame, RowItem, SearchBar};

pub const PASS_SEARCH_ID: &str = "pass_search";

#[derive(Debug, Clone)]
pub enum PassMessage {
    SearchChanged(String),
    CopyKey(String),
    Dismiss,
    Refocus,
}

pub struct PassOverlay {
    pub search_query: String,
    pub all_keys: Vec<String>,
    pub filtered_keys: Vec<String>,
}

impl Default for PassOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl PassOverlay {
    /// Cheap constructor — no filesystem walk. Used when the pass
    /// overlay is not the target (spawning for another overlay).
    pub fn empty() -> Self {
        Self {
            search_query: String::new(),
            filtered_keys: Vec::new(),
            all_keys: Vec::new(),
        }
    }

    pub fn new() -> Self {
        let all_keys = Self::scan_passwords();
        Self {
            search_query: String::new(),
            filtered_keys: all_keys.clone(),
            all_keys,
        }
    }

    pub fn scan_passwords() -> Vec<String> {
        let store_dir = std::env::var("PASSWORD_STORE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("/tmp"))
                    .join(".password-store")
            });

        let mut keys = Vec::new();
        if !store_dir.exists() {
            return keys;
        }

        for entry in WalkDir::new(&store_dir).into_iter().flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("gpg") {
                if let Ok(rel) = path.strip_prefix(&store_dir) {
                    let mut s = rel.to_string_lossy().to_string();
                    if s.ends_with(".gpg") {
                        s.truncate(s.len() - 4);
                        if !s.starts_with(".git") {
                            keys.push(s);
                        }
                    }
                }
            }
        }

        keys.sort();
        keys
    }

    pub fn update(&mut self, message: PassMessage) {
        if let PassMessage::SearchChanged(q) = message {
            self.search_query = q.clone();
            let lower = q.trim().to_lowercase();
            if lower.is_empty() {
                self.filtered_keys = self.all_keys.clone();
            } else {
                self.filtered_keys = self
                    .all_keys
                    .iter()
                    .filter(|k| k.to_lowercase().contains(&lower))
                    .cloned()
                    .collect();
            }
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, PassMessage> {
        let frame = ListFrame::new(settings, theme, "pass", 820, 600);

        let rows = self
            .filtered_keys
            .iter()
            .take(50)
            .map(|key| RowItem {
                content: row![
                    text(">").size(16.0 * theme.scale).color(theme.success),
                    text(key)
                        .size(theme.font_size_overlay as f32)
                        .color(theme.text),
                ]
                .spacing(12.0 * theme.scale)
                .align_y(Alignment::Center)
                .padding(inset_x(24.0))
                .into(),
                on_press: PassMessage::CopyKey(key.clone()),
                height: 48.0 * theme.scale,
            })
            .collect();

        frame.view(
            theme,
            SearchBar {
                id: PASS_SEARCH_ID,
                placeholder: "Search password store...",
                value: &self.search_query,
                on_submit: if let Some(first) = self.filtered_keys.first() {
                    PassMessage::CopyKey(first.clone())
                } else {
                    PassMessage::Dismiss
                },
            },
            PassMessage::SearchChanged,
            rows,
            "Enter to copy  •  ESC to dismiss",
        )
    }
}
