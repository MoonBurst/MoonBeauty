use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Padding};
use tokio::process::Command;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{hex_insets, themed_hex_card};
use crate::libraries::style::{flat_btn, inset_top_bottom, inset_x, opt_box};

#[derive(Debug, Clone)]
pub struct UnicodeEntry {
    pub symbol: &'static str,
    pub name: &'static str,
}

pub const UNICODE_INPUT_ID: &str = "unicode_search";

#[derive(Debug, Clone)]
pub enum UnicodeMessage {
    SearchChanged(String),
    CopySymbol(&'static str),
    SelectNext,
    SelectPrev,
    SelectNextRow,
    SelectPrevRow,
    CopySelected,
    Refocus,
    Dismiss,
}

pub struct UnicodeOverlay {
    pub search_query: String,
    pub catalog: Vec<UnicodeEntry>,
    pub selected_idx: Option<usize>,
}

impl Default for UnicodeOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl UnicodeOverlay {
    pub fn new() -> Self {
        Self {
            search_query: String::new(),
            catalog: Self::build_catalog(),
            selected_idx: None,
        }
    }

    fn build_catalog() -> Vec<UnicodeEntry> {
        vec![
            UnicodeEntry {
                symbol: "✓",
                name: "check mark tick yes pass ok",
            },
            UnicodeEntry {
                symbol: "✔",
                name: "heavy check mark tick verified",
            },
            UnicodeEntry {
                symbol: "✕",
                name: "multiplication x cross cancel close delete",
            },
            UnicodeEntry {
                symbol: "✖",
                name: "heavy multiplication x cross",
            },
            UnicodeEntry {
                symbol: "⚠",
                name: "warning caution alert danger notice",
            },
            UnicodeEntry {
                symbol: "⚡",
                name: "lightning bolt power electric energy fast",
            },
            UnicodeEntry {
                symbol: "🔒",
                name: "lock secure private encrypted",
            },
            UnicodeEntry {
                symbol: "🔓",
                name: "unlock open insecure public",
            },
            UnicodeEntry {
                symbol: "🔑",
                name: "key password secret credential auth",
            },
            UnicodeEntry {
                symbol: "★",
                name: "black star favorite bookmark rating",
            },
            UnicodeEntry {
                symbol: "☆",
                name: "white star favorite outline rating",
            },
            UnicodeEntry {
                symbol: "✦",
                name: "four pointed black star sparkle shine",
            },
            UnicodeEntry {
                symbol: "✧",
                name: "four pointed white star sparkle outline",
            },
            UnicodeEntry {
                symbol: "♥",
                name: "heart love favorite like red",
            },
            UnicodeEntry {
                symbol: "→",
                name: "right arrow forward next pointer",
            },
            UnicodeEntry {
                symbol: "←",
                name: "left arrow back previous return",
            },
            UnicodeEntry {
                symbol: "↑",
                name: "up arrow top ascend increase",
            },
            UnicodeEntry {
                symbol: "↓",
                name: "down arrow bottom descend decrease",
            },
            UnicodeEntry {
                symbol: "↺",
                name: "counterclockwise arrow reload refresh reset",
            },
            UnicodeEntry {
                symbol: "↻",
                name: "clockwise arrow reload repeat restart",
            },
            UnicodeEntry {
                symbol: "▶",
                name: "play forward media start resume",
            },
            UnicodeEntry {
                symbol: "⏸",
                name: "pause media hold suspend",
            },
            UnicodeEntry {
                symbol: "⏹",
                name: "stop media finish terminate",
            },
            UnicodeEntry {
                symbol: "⏮",
                name: "previous track media skip rewind",
            },
            UnicodeEntry {
                symbol: "⏭",
                name: "next track media skip forward",
            },
            UnicodeEntry {
                symbol: "∞",
                name: "infinity infinite endless loop unlimited",
            },
            UnicodeEntry {
                symbol: "≈",
                name: "approximately equal almost similar math",
            },
            UnicodeEntry {
                symbol: "≠",
                name: "not equal inequality math",
            },
            UnicodeEntry {
                symbol: "≤",
                name: "less than or equal math comparison",
            },
            UnicodeEntry {
                symbol: "≥",
                name: "greater than or equal math comparison",
            },
            UnicodeEntry {
                symbol: "±",
                name: "plus minus sign tolerance math",
            },
            UnicodeEntry {
                symbol: "∑",
                name: "summation sigma sum math series",
            },
            UnicodeEntry {
                symbol: "√",
                name: "square root radical math",
            },
            UnicodeEntry {
                symbol: "π",
                name: "pi greek math circle 3.14159",
            },
            UnicodeEntry {
                symbol: "⬡",
                name: "hexagon geometric polygon shape",
            },
            UnicodeEntry {
                symbol: "▢",
                name: "white square rounded rectangle shape",
            },
            UnicodeEntry {
                symbol: "■",
                name: "black square block solid shape",
            },
            UnicodeEntry {
                symbol: "$",
                name: "dollar sign currency usd money",
            },
            UnicodeEntry {
                symbol: "€",
                name: "euro sign currency eur money",
            },
            UnicodeEntry {
                symbol: "£",
                name: "pound sign currency gbp money",
            },
            UnicodeEntry {
                symbol: "¥",
                name: "yen yuan sign currency jpy cny money",
            },
            UnicodeEntry {
                symbol: "₿",
                name: "bitcoin crypto currency btc money",
            },
        ]
    }

    /// First word of a glyph name, shortened to what a cell can show.
    fn fit_label(name: &str, max_chars: usize) -> String {
        let word = name.split_whitespace().next().unwrap_or("");
        if word.chars().count() <= max_chars {
            return word.to_string();
        }
        let keep = max_chars.saturating_sub(1);
        format!("{}…", word.chars().take(keep).collect::<String>())
    }

    fn filtered(&self) -> Vec<&UnicodeEntry> {
        let q = self.search_query.trim().to_lowercase();
        self.catalog
            .iter()
            .filter(|e| q.is_empty() || e.symbol == q || e.name.contains(&q))
            .collect()
    }

    pub fn selected_symbol(&self) -> Option<&'static str> {
        let idx = self.selected_idx?;
        self.filtered().get(idx).map(|e| e.symbol)
    }

    pub fn update(&mut self, message: UnicodeMessage) {
        match message {
            UnicodeMessage::SearchChanged(q) => {
                self.search_query = q;
                self.selected_idx = None;
            }
            UnicodeMessage::SelectNext => {
                if !self.search_query.is_empty() {
                    return;
                }
                let n = self.filtered().len();
                if n == 0 {
                    return;
                }
                let cur = self.selected_idx.unwrap_or(usize::MAX);
                self.selected_idx = Some(if cur == usize::MAX { 0 } else { (cur + 1) % n });
            }
            UnicodeMessage::SelectPrev => {
                if !self.search_query.is_empty() {
                    return;
                }
                let n = self.filtered().len();
                if n == 0 {
                    return;
                }
                let cur = self.selected_idx.unwrap_or(usize::MAX);
                self.selected_idx = Some(if cur == usize::MAX {
                    n.saturating_sub(1)
                } else {
                    (cur + n - 1) % n
                });
            }
            UnicodeMessage::SelectNextRow => {
                let n = self.filtered().len();
                if n == 0 {
                    return;
                }
                self.selected_idx = Some(match self.selected_idx {
                    None => 0,
                    Some(cur) => (cur + 5).min(n - 1),
                });
            }
            UnicodeMessage::SelectPrevRow => {
                let n = self.filtered().len();
                if n == 0 {
                    return;
                }
                self.selected_idx = Some(match self.selected_idx {
                    None => n.saturating_sub(1),
                    Some(cur) => cur.saturating_sub(5),
                });
            }
            UnicodeMessage::CopySelected => {}
            UnicodeMessage::Refocus => {}
            UnicodeMessage::Dismiss => {}
            UnicodeMessage::CopySymbol(_) => {}
        }
    }

    pub async fn copy(symbol: &str) {
        let _ = Command::new("wl-copy").arg(symbol).status().await;
        let _ = Command::new("notify-send")
            .args(["-a", "Unicode", "Glyph Copied", symbol])
            .spawn();
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, UnicodeMessage> {
        let (win_w, win_h) = settings.get_window_size("unicode", 780, 620);

        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 20.0_f32;
        let pad_bottom = 20.0_f32;
        let (header_inset, body_inset, footer_inset) = hex_insets(cut_f, angle_deg, win_w, win_h);

        let input = text_input("Search unicode glyphs and symbols...", &self.search_query)
            .id(UNICODE_INPUT_ID)
            .on_input(UnicodeMessage::SearchChanged)
            .padding(Padding {
                top: 18.0,
                bottom: 18.0,
                left: 20.0,
                right: 20.0,
            })
            .size(theme.font_size_overlay as f32);

        let filtered = self.filtered();
        let item_gap = 8.0;
        let per_row = 5;
        let grid_usable = win_w - body_inset * 2.0;
        let item_w = (grid_usable - (per_row as f32 - 1.0) * item_gap) / per_row as f32;
        let sym_size = (theme.font_size_overlay as f32) * 1.25;
        let label_size = (theme.font_size_overlay as f32) * 0.6;
        let pad_x = 6.0 * theme.scale;
        let pad_y = 8.0 * theme.scale;
        // The cell must hold both text lines plus padding. A fixed 66px box
        // with a 1.6x glyph and a label under it meant the content spilled out
        // of the border, so the height is derived from the type instead.
        let item_h = sym_size * 1.2 + label_size * 1.2 + 2.0 * theme.scale + pad_y * 2.0;
        // Names like "multiplication" are wider than a cell; keep the first
        // word but cut it to what the cell can actually show.
        let max_label_chars =
            (((item_w - pad_x * 2.0) / (label_size * 0.55)).floor() as usize).max(3);

        let mut grid_col = column![].spacing(item_gap);

        for (row_idx, chunk) in filtered.chunks(per_row).enumerate() {
            let mut grid_row = row![].spacing(item_gap).align_y(Alignment::Center);
            for (col_idx, entry) in chunk.iter().enumerate() {
                let global_idx = row_idx * per_row + col_idx;
                let is_sel = self.selected_idx == Some(global_idx);
                let sym = entry.symbol;

                let bg = if is_sel {
                    Some(theme.surface_alt)
                } else {
                    None
                };
                let border_col = if is_sel { theme.text } else { theme.border };
                let border_w = if is_sel {
                    theme.control_border_width
                } else {
                    0.0
                };

                let item_content = column![
                    text(entry.symbol)
                        .size(sym_size)
                        .color(theme.text)
                        .align_x(Alignment::Center)
                        .wrapping(iced::widget::text::Wrapping::None),
                    text(Self::fit_label(entry.name, max_label_chars))
                        .size(label_size)
                        .color(theme.text)
                        .align_x(Alignment::Center)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .align_x(Alignment::Center)
                .spacing(2.0 * theme.scale);

                let item_btn = button(
                    container(item_content)
                        .padding([pad_y, pad_x])
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .clip(true)
                        .style(opt_box(bg, border_col, border_w, 4.0)),
                )
                .on_press(UnicodeMessage::CopySymbol(sym))
                .padding(0.0 * theme.scale)
                .width(Length::Fixed(item_w))
                .height(Length::Fixed(item_h))
                .style(flat_btn);

                grid_row = grid_row.push(item_btn);
            }
            // Pad incomplete last row so items don't stretch
            for _ in chunk.len()..per_row {
                grid_row = grid_row.push(
                    container(text(""))
                        .width(Length::Fixed(item_w))
                        .height(Length::Fixed(item_h)),
                );
            }
            grid_col = grid_col.push(grid_row);
        }

        let header_row = container(
            text("🔣 UNICODE SEARCH")
                .size(theme.font_size_overlay as f32)
                .color(theme.text),
        )
        .width(Length::Fill)
        .padding(inset_x(header_inset));

        let input_row = container(input)
            .width(Length::Fill)
            .padding(inset_x(body_inset));

        let list_container = container(
            scrollable(grid_col)
                .id(iced::widget::Id::new("unicode_grid"))
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(inset_x(body_inset));

        let footer_row = container(
            text("Click glyph to copy  •  ↑/↓/←/→ navigate  •  Enter copy  •  ESC dismiss")
                .size((theme.font_size_overlay as f32) * 0.85)
                .color(theme.muted)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(inset_x(footer_inset));

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![header_row, input_row, list_container, footer_row]
                .spacing(14.0 * theme.scale)
                .padding(inset_top_bottom(pad_top, pad_bottom)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{UnicodeMessage, UnicodeOverlay};

    #[test]
    fn long_glyph_names_are_cut_to_the_cell() {
        assert_eq!(UnicodeOverlay::fit_label("check mark tick", 12), "check");
        assert_eq!(UnicodeOverlay::fit_label("multiplication x", 8), "multipl…");
        assert_eq!(UnicodeOverlay::fit_label("", 8), "");
    }

    #[test]
    fn row_navigation_starts_at_zero_and_works_during_search() {
        let mut ov = UnicodeOverlay::new();
        assert_eq!(ov.selected_symbol(), None);

        ov.update(UnicodeMessage::SelectNextRow);
        assert_eq!(ov.selected_idx, Some(0));
        assert!(ov.selected_symbol().is_some());

        ov.update(UnicodeMessage::SearchChanged("arrow".into()));
        assert_eq!(ov.selected_idx, None);

        ov.update(UnicodeMessage::SelectNextRow);
        assert_eq!(ov.selected_idx, Some(0));
        let sym = ov.selected_symbol().unwrap();
        assert!(["→", "←", "↑", "↓", "↺", "↻"].contains(&sym));
    }
}
