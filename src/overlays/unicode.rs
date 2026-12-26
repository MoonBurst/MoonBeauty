use iced::widget::{
    button, column, container, row, scrollable, text, text_input, tooltip, Stack,
};
use iced::{Alignment, Element, Length};

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    hex_card_insets, inset_row, themed_hex_card, ShapeBox, ShapeType,
};
use crate::libraries::style::{
    flat_btn, inset_top_bottom, inset_x, overlay_input_padding, overlay_input_style,
    overlay_scroll_style, shell_font,
};
use crate::libraries::util::truncate_tail;

#[derive(Debug, Clone)]
pub struct UnicodeEntry {
    pub symbol: &'static str,
    /// Says when the mark is used, then search words. The cell shows the start.
    pub name: &'static str,
}

pub const UNICODE_INPUT_ID: &str = "unicode_search";

/// Cells per grid row. Navigation and the view must use the same number.
pub const COLS: usize = 5;
const GRID_GAP: f32 = 8.0;

/// Glyph size is one step above the overlay type so the shapes stay readable.
fn glyph_size(theme: &ShellTheme) -> f32 {
    (theme.font_size_overlay as f32) * 1.25
}

fn label_size(theme: &ShellTheme) -> f32 {
    (theme.font_size_overlay as f32) * 0.6
}

/// A cell must hold the glyph and two label lines plus padding. A fixed pixel
/// height spilled the content out of the border, so it follows the type.
pub fn item_height(theme: &ShellTheme) -> f32 {
    let pad_y = 8.0 * theme.scale;
    glyph_size(theme) * 1.2 + label_size(theme) * 1.2 * 2.0 + 2.0 * theme.scale + pad_y * 2.0
}

pub fn row_height(theme: &ShellTheme) -> f32 {
    item_height(theme) + GRID_GAP
}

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
                name: "shows yes or done check mark tick pass ok",
            },
            UnicodeEntry {
                symbol: "✔",
                name: "shows a strong yes heavy check mark tick verified",
            },
            UnicodeEntry {
                symbol: "✕",
                name: "shows close or no multiplication x cross cancel delete",
            },
            UnicodeEntry {
                symbol: "✖",
                name: "shows a strong no heavy multiplication x cross delete",
            },
            UnicodeEntry {
                symbol: "⚠",
                name: "warns of danger warning caution alert notice",
            },
            UnicodeEntry {
                symbol: "⚡",
                name: "shows power or speed lightning bolt electric energy fast",
            },
            UnicodeEntry {
                symbol: "🔒",
                name: "shows locked data lock secure private encrypted",
            },
            UnicodeEntry {
                symbol: "🔓",
                name: "shows open data unlock insecure public",
            },
            UnicodeEntry {
                symbol: "🔑",
                name: "shows a key or login key password secret credential auth",
            },
            UnicodeEntry {
                symbol: "★",
                name: "marks a favourite black star bookmark rating",
            },
            UnicodeEntry {
                symbol: "☆",
                name: "marks a favourite outline white star rating",
            },
            UnicodeEntry {
                symbol: "✦",
                name: "marks new or sparkle four pointed black star shine",
            },
            UnicodeEntry {
                symbol: "✧",
                name: "marks an outline sparkle four pointed white star",
            },
            UnicodeEntry {
                symbol: "♥",
                name: "shows love or like heart favourite red",
            },
            UnicodeEntry {
                symbol: "→",
                name: "points to the next step right arrow forward pointer",
            },
            UnicodeEntry {
                symbol: "←",
                name: "points to the step back left arrow previous return",
            },
            UnicodeEntry {
                symbol: "↑",
                name: "points up or more up arrow top ascend increase",
            },
            UnicodeEntry {
                symbol: "↓",
                name: "points down or less down arrow bottom decrease",
            },
            UnicodeEntry {
                symbol: "↺",
                name: "reloads or undoes counterclockwise arrow refresh reset",
            },
            UnicodeEntry {
                symbol: "↻",
                name: "reloads or repeats clockwise arrow restart",
            },
            UnicodeEntry {
                symbol: "▶",
                name: "starts or plays play forward media resume",
            },
            UnicodeEntry {
                symbol: "⏸",
                name: "holds or pauses pause media suspend",
            },
            UnicodeEntry {
                symbol: "⏹",
                name: "stops or ends stop media finish terminate",
            },
            UnicodeEntry {
                symbol: "⏮",
                name: "goes to the start previous track media rewind",
            },
            UnicodeEntry {
                symbol: "⏭",
                name: "goes to the end next track media skip",
            },
            UnicodeEntry {
                symbol: "∞",
                name: "shows no limit infinity endless loop unlimited",
            },
            UnicodeEntry {
                symbol: "≈",
                name: "shows about equal approximately similar math",
            },
            UnicodeEntry {
                symbol: "≠",
                name: "shows not equal inequality math",
            },
            UnicodeEntry {
                symbol: "≤",
                name: "shows at most less than or equal math comparison",
            },
            UnicodeEntry {
                symbol: "≥",
                name: "shows at least greater than or equal math",
            },
            UnicodeEntry {
                symbol: "±",
                name: "shows give or take plus minus tolerance error math",
            },
            UnicodeEntry {
                symbol: "∑",
                name: "shows a total sum sigma summation math series",
            },
            UnicodeEntry {
                symbol: "√",
                name: "shows square root radical math",
            },
            UnicodeEntry {
                symbol: "π",
                name: "shows circle ratio 3.14 pi greek math constant",
            },
            UnicodeEntry {
                symbol: "⬡",
                name: "shows a six sided shape hexagon geometric polygon",
            },
            UnicodeEntry {
                symbol: "▢",
                name: "shows an empty box white square rounded rectangle shape",
            },
            UnicodeEntry {
                symbol: "■",
                name: "shows a filled box black square block solid shape",
            },
            UnicodeEntry {
                symbol: "$",
                name: "shows US money dollar sign currency usd",
            },
            UnicodeEntry {
                symbol: "€",
                name: "shows EU money euro sign currency eur",
            },
            UnicodeEntry {
                symbol: "£",
                name: "shows UK money pound sign currency gbp",
            },
            UnicodeEntry {
                symbol: "¥",
                name: "shows Japan money yen yuan sign currency jpy cny",
            },
            UnicodeEntry {
                symbol: "₿",
                name: "shows bitcoin money crypto currency btc",
            },
            UnicodeEntry {
                symbol: "⸮",
                name: "shows a joke or irony sarcasm mark irony percontation reversed question punctuation",
            },
            UnicodeEntry {
                symbol: "‽",
                name: "shows doubt or shock interrobang question exclaim surprise punctuation",
            },
            UnicodeEntry {
                symbol: "⸘",
                name: "shows Spanish doubt interrobang question exclaim inverted punctuation",
            },
            UnicodeEntry {
                symbol: "⁇",
                name: "shows open doubt double question mark rhetorical punctuation",
            },
            UnicodeEntry {
                symbol: "⁈",
                name: "shows doubt in a question exclaim markup punctuation",
            },
            UnicodeEntry {
                symbol: "⁉",
                name: "shows shock in a question exclaim surprise markup punctuation",
            },
            UnicodeEntry {
                symbol: "‼",
                name: "shouts a warning exclaim emphasis double alarm urgency punctuation",
            },
            UnicodeEntry {
                symbol: "※",
                name: "points to a note reference mark japanese footnote punctuation",
            },
            UnicodeEntry {
                symbol: "⁂",
                name: "divides text sections divider asterism dinkus stars ornament punctuation",
            },
            UnicodeEntry {
                symbol: "☞",
                name: "points to a note pointer manicule hand index margin punctuation",
            },
            UnicodeEntry {
                symbol: "☜",
                name: "points left to a note pointer manicule hand margin punctuation",
            },
            UnicodeEntry {
                symbol: "❧",
                name: "decorates a section end ornament fleuron hedera leaf divider punctuation",
            },
            UnicodeEntry {
                symbol: "¶",
                name: "starts a new paragraph pilcrow mark break punctuation",
            },
            UnicodeEntry {
                symbol: "§",
                name: "marks a law section sign legal paragraph punctuation",
            },
            UnicodeEntry {
                symbol: "†",
                name: "marks a second note after the star footnote dagger obelisk death punctuation",
            },
            UnicodeEntry {
                symbol: "‡",
                name: "marks a third note after the star footnote double dagger obelisk death punctuation",
            },
            UnicodeEntry {
                symbol: "•",
                name: "starts a list item bullet dot point separator punctuation",
            },
            UnicodeEntry {
                symbol: "‣",
                name: "starts a list item bullet triangle point separator punctuation",
            },
            UnicodeEntry {
                symbol: "·",
                name: "separates two words separator middle dot interpunct bullet",
            },
            UnicodeEntry {
                symbol: "…",
                name: "shows words left out ellipsis pause omission dots punctuation",
            },
            UnicodeEntry {
                symbol: "—",
                name: "adds a side remark em dash break long line pause punctuation",
            },
            UnicodeEntry {
                symbol: "–",
                name: "joins a range en dash short line compound punctuation",
            },
            UnicodeEntry {
                symbol: "«",
                name: "opens a French quote guillemet left angle quotation punctuation",
            },
            UnicodeEntry {
                symbol: "»",
                name: "closes a French quote guillemet right angle quotation punctuation",
            },
            UnicodeEntry {
                symbol: "„",
                name: "opens a German quote low german quotation punctuation",
            },
            UnicodeEntry {
                symbol: "′",
                name: "marks feet or minutes minute prime angle apostrophe punctuation",
            },
            UnicodeEntry {
                symbol: "″",
                name: "marks inches or seconds inch double prime angle punctuation",
            },
            UnicodeEntry {
                symbol: "‰",
                name: "shows per thousand per mille thousand rate ratio punctuation",
            },
            UnicodeEntry {
                symbol: "№",
                name: "shows a number numero sign abbreviation punctuation",
            },
            UnicodeEntry {
                symbol: "¡",
                name: "opens a Spanish shout exclaim inverted spanish punctuation",
            },
            UnicodeEntry {
                symbol: "¿",
                name: "opens a Spanish question inverted spanish punctuation",
            },
            UnicodeEntry {
                symbol: "؟",
                name: "ends an Arabic question arabic mark right to left punctuation",
            },
        ]
    }

    /// The start of a glyph name says when the mark is used. Two lines hold
    /// most uses, and `…` shows where the rest is cut.
    fn fit_label(name: &str, max_chars: usize) -> String {
        let words: Vec<&str> = name.split_whitespace().collect();
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut used = 0;
        while used < words.len() && lines.len() < 2 {
            let word = words[used];
            let len = word.chars().count();
            let next = if cur.is_empty() {
                len
            } else {
                cur.chars().count() + 1 + len
            };
            if next <= max_chars {
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(word);
                used += 1;
            } else if cur.is_empty() {
                // One word is wider than the cell: cut it and go on.
                lines.push(truncate_tail(word, max_chars, "…"));
                used += 1;
            } else {
                lines.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        if used < words.len() {
            if let Some(last) = lines.last_mut() {
                if last.chars().count() < max_chars {
                    last.push('…');
                } else {
                    *last = truncate_tail(last, max_chars, "…");
                }
            }
        }
        lines.join("\n")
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

    /// Move the grid selection forward or backward by one cell.
    fn step_selection(&mut self, forward: bool) {
        if !self.search_query.is_empty() {
            return;
        }
        let n = self.filtered().len();
        self.selected_idx = crate::libraries::util::step_wrap(self.selected_idx, n, forward);
    }

    pub fn update(&mut self, message: UnicodeMessage) {
        match message {
            UnicodeMessage::SearchChanged(q) => {
                self.search_query = q;
                self.selected_idx = None;
            }
            UnicodeMessage::SelectNext => self.step_selection(true),
            UnicodeMessage::SelectPrev => self.step_selection(false),
            UnicodeMessage::SelectNextRow => {
                let n = self.filtered().len();
                if n == 0 {
                    return;
                }
                self.selected_idx = Some(match self.selected_idx {
                    None => 0,
                    Some(cur) => (cur + COLS).min(n - 1),
                });
            }
            UnicodeMessage::SelectPrevRow => {
                let n = self.filtered().len();
                if n == 0 {
                    return;
                }
                self.selected_idx = Some(match self.selected_idx {
                    None => n.saturating_sub(1),
                    Some(cur) => cur.saturating_sub(COLS),
                });
            }
            // The app closes, focuses and copies before the overlay sees
            // these messages.
            UnicodeMessage::Refocus
            | UnicodeMessage::CopySelected
            | UnicodeMessage::CopySymbol(_) => {}
        }
    }

    pub async fn copy(symbol: &str) {
        crate::libraries::util::copy_with_notice(symbol, "Unicode", "Glyph Copied").await;
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, UnicodeMessage> {
        let (win_w, win_h) = settings.get_window_size("unicode", 780, 620);

        let (cut_f, angle_deg, header_inset, body_inset, footer_inset) =
            hex_card_insets(theme, win_w, win_h);

        let input = text_input("Search unicode glyphs and symbols...", &self.search_query)
            .id(UNICODE_INPUT_ID)
            .font(shell_font(iced::font::Weight::Normal))
            .on_input(UnicodeMessage::SearchChanged)
            .padding(overlay_input_padding(theme))
            .size(theme.font_size_overlay as f32)
            .style(overlay_input_style(theme));

        let filtered = self.filtered();
        let per_row = COLS;
        let grid_usable = win_w - body_inset * 2.0;
        let item_w = (grid_usable - (per_row as f32 - 1.0) * GRID_GAP) / per_row as f32;
        let sym_size = glyph_size(theme);
        let label_size = label_size(theme);
        let pad_x = 6.0 * theme.scale;
        let pad_y = 8.0 * theme.scale;
        let item_h = item_height(theme);
        // A use phrase is wider than a cell; it gets two lines, then a cut.
        let max_label_chars =
            (((item_w - pad_x * 2.0) / (label_size * 0.55)).floor() as usize).max(3);

        let mut grid_col = column![].spacing(GRID_GAP);

        for (row_idx, chunk) in filtered.chunks(per_row).enumerate() {
            let mut grid_row = row![].spacing(GRID_GAP).align_y(Alignment::Center);
            for (col_idx, entry) in chunk.iter().enumerate() {
                let global_idx = row_idx * per_row + col_idx;
                let is_sel = self.selected_idx == Some(global_idx);
                let sym = entry.symbol;

                let bg = if is_sel {
                    theme.surface_alt
                } else {
                    iced::Color::TRANSPARENT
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

                // The highlight is drawn in the same chamfered shape as the
                // other list modules, not a rounded rectangle.
                let cell_bg = ShapeBox::new()
                    .shape(ShapeType::Hexagon {
                        cut: (16.0 * theme.scale).round() as u16,
                    })
                    .background(bg)
                    .border(border_col, border_w)
                    .size(Length::Fill, Length::Fill);

                let item_btn = button(
                    Stack::new()
                        .push(
                            container(item_content)
                                .padding([pad_y, pad_x])
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .center_x(Length::Fill)
                                .center_y(Length::Fill)
                                .clip(true),
                        )
                        .push_under(cell_bg.view()),
                )
                .on_press(UnicodeMessage::CopySymbol(sym))
                .padding(0.0 * theme.scale)
                .width(Length::Fixed(item_w))
                .height(Length::Fixed(item_h))
                .style(flat_btn);

                // The cell holds two short lines, so a long use phrase is cut
                // there. The hover text carries the whole phrase and the mark's
                // other names, so the reader can tell what the glyph is for.
                let tip_content = container(text(entry.name).size(label_size).color(theme.text))
                    .padding([8.0 * theme.scale, 16.0 * theme.scale])
                    .max_width(item_w * 1.8);
                let tip_bg = ShapeBox::new()
                    .shape(ShapeType::Hexagon {
                        cut: (12.0 * theme.scale).round() as u16,
                    })
                    .background(theme.surface_alt)
                    .border(theme.border, 1.0)
                    .size(Length::Fill, Length::Fill);
                let tip = Stack::new()
                    .push(tip_content)
                    .push_under(tip_bg.view());

                let cell = tooltip(item_btn, tip, tooltip::Position::Top);

                grid_row = grid_row.push(cell);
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

        let header_row = inset_row(
            text("🔣 UNICODE SEARCH")
                .size(theme.font_size_overlay as f32)
                .color(theme.text),
            header_inset,
        );

        let input_row = container(input)
            .width(Length::Fill)
            .padding(inset_x(body_inset));

        let list_container = container(
            scrollable(grid_col)
                .id(iced::widget::Id::new("unicode_grid"))
                .style(overlay_scroll_style(theme))
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(inset_x(body_inset));

        let footer_row = inset_row(
            text("Click glyph to copy  •  ↑/↓/←/→ navigate  •  Enter copy  •  ESC dismiss")
                .size((theme.font_size_overlay as f32) * 0.85)
                .color(theme.muted)
                .align_x(Alignment::Center),
            footer_inset,
        );

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![header_row, input_row, list_container, footer_row]
                .spacing(14.0 * theme.scale)
                .padding(inset_top_bottom(20.0, 20.0)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{UnicodeMessage, UnicodeOverlay};

    fn entry(symbol: &str) -> &'static str {
        let ov = UnicodeOverlay::new();
        ov.catalog
            .iter()
            .find(|e| e.symbol == symbol)
            .map(|e| e.name)
            .unwrap_or("")
    }

    #[test]
    fn catalog_says_when_each_mark_is_used() {
        assert!(entry("†").starts_with("marks a second note"));
        assert!(entry("‡").starts_with("marks a third note"));
        assert!(entry("—").starts_with("adds a side remark"));
        assert!(entry("–").starts_with("joins a range"));
        assert!(entry("⸮").starts_with("shows a joke or irony"));
        // Every name opens with a use phrase, not a bare mark name.
        let ov = UnicodeOverlay::new();
        for e in &ov.catalog {
            let first = e.name.split_whitespace().next().unwrap_or("");
            assert!(
                [
                    "shows",
                    "marks",
                    "warns",
                    "points",
                    "starts",
                    "ends",
                    "opens",
                    "closes",
                    "joins",
                    "adds",
                    "divides",
                    "decorates",
                    "separates",
                    "reloads",
                    "holds",
                    "stops",
                    "goes",
                    "plays",
                    "shouts"
                ]
                .contains(&first),
                "{} does not say when it is used: {}",
                e.symbol,
                e.name
            );
        }
    }

    #[test]
    fn punctuation_group_is_searchable_and_unique() {
        let mut ov = UnicodeOverlay::new();
        ov.update(UnicodeMessage::SearchChanged("sarcasm".into()));
        let hits = ov.filtered();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].symbol, "⸮");

        ov.update(UnicodeMessage::SearchChanged("punctuation".into()));
        assert!(ov.filtered().len() >= 30);

        ov.update(UnicodeMessage::SearchChanged("death".into()));
        assert!(ov.filtered().iter().any(|e| e.symbol == "†"));

        let mut seen: Vec<&str> = ov.catalog.iter().map(|e| e.symbol).collect();
        seen.sort_unstable();
        let total = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), total, "catalog has a repeated glyph");
    }

    #[test]
    fn labels_use_two_lines_and_cut_what_is_left() {
        assert_eq!(UnicodeOverlay::fit_label("yes", 8), "yes");
        assert_eq!(
            UnicodeOverlay::fit_label("marks a second note", 12),
            "marks a\nsecond note"
        );
        assert_eq!(
            UnicodeOverlay::fit_label("check mark tick", 12),
            "check mark\ntick"
        );
        assert_eq!(
            UnicodeOverlay::fit_label("marks a second note footnote dagger", 12),
            "marks a\nsecond note…"
        );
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
