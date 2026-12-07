use iced::widget::{button, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length, Padding};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tokio::process::Command;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{angled_hex_card, AngledHexGeometry, ShapeBox, ShapeType, SlantSide};
use crate::libraries::style::TextExt;
use crate::libraries::style::{flat_btn, framed_input};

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
        // Keep dictionary cache out of world-readable /tmp.
        dirs::cache_dir()
            .expect(
                "XDG_CACHE_HOME or HOME must be set; refusing to persist dictionary cache to /tmp",
            )
            .join("moonbeauty_dict_cache.json")
    }

    pub fn load_cache() -> HashMap<String, Vec<MeaningEntry>> {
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
        let (win_w, win_h) = settings.get_window_size("dictionary", 820, 600);

        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 18.0_f32;
        let pad_bottom = 16.0_f32;
        let (search_inward, list_top_inset, list_bottom_inset, list_side_inset) =
            AngledHexGeometry::new(win_w, win_h, cut_f, angle_deg).search_list_insets();

        let input = text_input("Type a word and press Enter...", &self.word_query)
            .id(DICT_SEARCH_ID)
            .on_input(DictMessage::InputChanged)
            .on_submit(DictMessage::SearchWord)
            .padding(Padding {
                top: 12.0,
                right: 24.0,
                bottom: 12.0,
                left: 24.0,
            })
            .size((theme.font_size_overlay) as f32)
            .width(Length::Fill)
            .style(framed_input(theme.surface_alt, theme.border, theme.focus, theme.control_border_width, theme.control_border_width, 8.0, theme.muted, theme.text, theme.focus));

        let input_row = container(input).width(Length::Fill).padding(Padding {
            top: 0.0,
            right: search_inward,
            bottom: 0.0,
            left: search_inward,
        });

        // Slanted definition rows
        let mut list_col = column![].spacing(6.0 * theme.scale).width(Length::Fill);
        for item in &self.active_definitions {
            let def_clone = item.definition.clone();

            let item_bg = ShapeBox::new()
                .shape(ShapeType::Slant {
                    left: SlantSide::Left,
                    right: SlantSide::Left,
                })
                .background(theme.background)
                .border(theme.border, theme.control_border_width)
                .slant_width(8.0)
                .size(Length::Fill, Length::Fixed(60.0 * theme.scale));

            let item_content = container(
                row![
                    text(format!("[{}]", item.part_of_speech))
                        .size(12.0 * theme.scale)
                        .color(theme.warning)
                        .bold(),
                    text(&item.definition)
                        .size((theme.font_size_normal) as f32)
                        .color(theme.text)
                        .width(Length::Fill),
                ]
                .spacing(10.0 * theme.scale)
                .align_y(Alignment::Center)
                .padding(Padding {
                    top: 0.0,
                    right: 20.0,
                    bottom: 0.0,
                    left: 20.0,
                }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center);

            let item_btn = button(Stack::new().push(item_bg.view()).push(item_content))
                .on_press(DictMessage::CopyDefinition(def_clone))
                .padding(0.0 * theme.scale)
                .width(Length::Fill)
                .height(Length::Fixed(60.0 * theme.scale))
                .style(flat_btn);

            list_col = list_col.push(item_btn);
        }

        let list_container = container(
            scrollable(list_col)
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: list_top_inset,
            right: list_side_inset,
            bottom: list_bottom_inset,
            left: list_side_inset,
        });

        let footer = container(
            text("Enter to search  •  Click definition to copy  •  ESC dismiss")
                .size(11.0 * theme.scale)
                .color(theme.muted)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill);

        angled_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme.background,
            theme.border,
            theme.border_width,
            column![input_row, list_container, footer]
                .spacing(12.0 * theme.scale)
                .padding(Padding {
                    top: pad_top,
                    right: 0.0,
                    bottom: pad_bottom,
                    left: 0.0,
                })
                .width(Length::Fill)
                .height(Length::Fill),
        )
    }
}
