use iced::widget::{row, text};
use iced::{Alignment, Element, Length};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tokio::process::Command;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::inset_x;
use crate::libraries::style::TextExt;
use crate::overlays::list_shell::{ListFrame, RowItem, SearchBar};

pub const DICT_SEARCH_ID: &str = "dict_search";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeaningEntry {
    pub part_of_speech: String,
    pub definition: String,
}

#[derive(Debug, Clone)]
pub enum DictMessage {
    InputChanged(String),
    SearchWord,
    DefinitionsLoaded(String, Vec<MeaningEntry>),
    CopyDefinition(String),
    Dismiss,
    Refocus,
}

pub struct DictionaryOverlay {
    pub word_query: String,
    pub active_definitions: Vec<MeaningEntry>,
    pub cache: HashMap<String, Vec<MeaningEntry>>,
}

#[derive(Deserialize)]
struct ApiResponse {
    meanings: Option<Vec<ApiMeaning>>,
}

#[derive(Deserialize)]
struct ApiMeaning {
    #[serde(rename = "partOfSpeech")]
    part_of_speech: Option<String>,
    definitions: Option<Vec<ApiDef>>,
}

#[derive(Deserialize)]
struct ApiDef {
    definition: Option<String>,
}

impl Default for DictionaryOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl DictionaryOverlay {
    pub fn new() -> Self {
        Self {
            word_query: String::new(),
            active_definitions: Vec::new(),
            cache: Self::load_cache(),
        }
    }

    pub fn empty() -> Self {
        Self {
            word_query: String::new(),
            active_definitions: Vec::new(),
            cache: HashMap::new(),
        }
    }

    fn cache_path() -> PathBuf {
        // Keep dictionary cache out of world-readable /tmp, namespaced under
        // `moonbeauty/` like every other cache file.
        crate::libraries::process::cache_dir()
            .join("moonbeauty")
            .join("dict_cache.json")
    }

    pub fn load_cache() -> HashMap<String, Vec<MeaningEntry>> {
        crate::libraries::process::migrate_cache_file(
            &crate::libraries::process::cache_dir().join("moonbeauty_dict_cache.json"),
            &Self::cache_path(),
        );
        // 8 MB cap.
        crate::libraries::process::read_json_capped::<HashMap<String, Vec<MeaningEntry>>>(
            &Self::cache_path(),
            8 * 1024 * 1024,
        )
        .unwrap_or_default()
    }

    fn save_cache(&self) {
        let path = Self::cache_path();
        if let Ok(data) = serde_json::to_string(&self.cache) {
            let _ = crate::libraries::process::atomic_write_private(&path, data.as_bytes());
        }
    }

    pub fn update(&mut self, message: DictMessage) {
        match message {
            DictMessage::InputChanged(w) => {
                self.word_query = w;
            }
            DictMessage::DefinitionsLoaded(word, defs) => {
                self.active_definitions = defs.clone();
                self.cache.insert(word.to_lowercase(), defs);
                self.save_cache();
            }
            _ => {}
        }
    }

    pub async fn lookup_word(word: &str) -> Vec<MeaningEntry> {
        let clean = word.trim().to_lowercase();
        if clean.is_empty() {
            return Vec::new();
        }

        let url = format!("https://api.dictionaryapi.dev/api/v2/entries/en/{}", clean);
        let Ok(out) = Command::new("curl")
            .args(["-s", "--max-time", "5", &url])
            .output()
            .await
        else {
            return Vec::new();
        };

        let mut results = Vec::new();
        if let Ok(api_list) = serde_json::from_slice::<Vec<ApiResponse>>(&out.stdout) {
            for entry in api_list {
                if let Some(meanings) = entry.meanings {
                    for m in meanings {
                        let pos = m.part_of_speech.unwrap_or_else(|| "word".into());
                        if let Some(defs) = m.definitions {
                            for d in defs {
                                if let Some(def_text) = d.definition {
                                    results.push(MeaningEntry {
                                        part_of_speech: pos.clone(),
                                        definition: def_text,
                                    });
                                    if results.len() >= 12 {
                                        return results;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        results
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, DictMessage> {
        let frame = ListFrame::new(settings, theme, "dictionary", 820, 600);

        let rows = self
            .active_definitions
            .iter()
            .map(|item| RowItem {
                content: row![
                    text(format!("[{}]", item.part_of_speech))
                        .size(12.0 * theme.scale)
                        .color(theme.warning)
                        .bold(),
                    text(&item.definition)
                        .size(theme.font_size_normal as f32)
                        .color(theme.text)
                        .width(Length::Fill),
                ]
                .spacing(10.0 * theme.scale)
                .align_y(Alignment::Center)
                .padding(inset_x(20.0))
                .into(),
                on_press: DictMessage::CopyDefinition(item.definition.clone()),
                height: 60.0 * theme.scale,
            })
            .collect();

        frame.view(
            theme,
            SearchBar {
                id: DICT_SEARCH_ID,
                placeholder: "Type a word and press Enter...",
                value: &self.word_query,
                on_submit: DictMessage::SearchWord,
            },
            DictMessage::InputChanged,
            rows,
            "Enter to search  •  Click definition to copy  •  ESC dismiss",
        )
    }
}
