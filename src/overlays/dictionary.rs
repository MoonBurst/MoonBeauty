use iced::widget::{row, text};
use iced::{Alignment, Element, Length};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::inset_x;
use crate::libraries::style::TextExt;
use crate::overlays::list_shell::{ListFrame, RowItem, SearchBar};

pub const DICT_SEARCH_ID: &str = "dict_search";

/// Most words kept in the on-disk definition cache.
const MAX_CACHED_WORDS: usize = 256;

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
            cache: Self::load_cache(),
            ..Self::empty()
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
        crate::libraries::process::cache_path("dict_cache.json")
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

    /// Keep at most [`MAX_CACHED_WORDS`] definitions on disk. The cache is a
    /// plain map with no age order, so a full cache starts over when a new
    /// word arrives. A lookup is one network call, so refilling is cheap.
    fn cache_definition(&mut self, word: String, defs: Vec<MeaningEntry>) {
        if !self.cache.contains_key(&word) && self.cache.len() >= MAX_CACHED_WORDS {
            self.cache.clear();
        }
        self.cache.insert(word, defs);
    }

    fn save_cache(&self) {
        crate::libraries::process::write_json_private(&Self::cache_path(), &self.cache);
    }

    pub fn update(&mut self, message: DictMessage) {
        match message {
            DictMessage::InputChanged(w) => {
                self.word_query = w;
            }
            DictMessage::DefinitionsLoaded(word, defs) => {
                self.active_definitions = defs.clone();
                self.cache_definition(word.to_lowercase(), defs);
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
        let Ok((_, out)) = crate::libraries::util::curl_get(&url, 5, None).await else {
            return Vec::new();
        };

        let mut results = Vec::new();
        if let Ok(api_list) = serde_json::from_slice::<Vec<ApiResponse>>(&out) {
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

#[cfg(test)]
mod tests {
    use super::{DictionaryOverlay, MeaningEntry, MAX_CACHED_WORDS};

    #[test]
    fn cache_stays_under_the_entry_cap() {
        let mut overlay = DictionaryOverlay::empty();
        for i in 0..(MAX_CACHED_WORDS + 20) {
            overlay.cache_definition(
                format!("word{i}"),
                vec![MeaningEntry {
                    part_of_speech: "noun".into(),
                    definition: "test".into(),
                }],
            );
        }
        assert!(overlay.cache.len() <= MAX_CACHED_WORDS);
        assert!(overlay
            .cache
            .contains_key(&format!("word{}", MAX_CACHED_WORDS + 19)));
        assert!(!overlay.cache.contains_key("word0"));
    }

    #[test]
    fn updating_a_known_word_does_not_evict_another() {
        let mut overlay = DictionaryOverlay::empty();
        for i in 0..MAX_CACHED_WORDS {
            overlay.cache_definition(format!("word{i}"), Vec::new());
        }
        overlay.cache_definition("word0".into(), Vec::new());
        assert_eq!(overlay.cache.len(), MAX_CACHED_WORDS);
        assert!(overlay.cache.contains_key("word0"));
    }
}
