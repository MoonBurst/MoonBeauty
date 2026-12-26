use chrono::Local;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length, Padding};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    hex_card_insets, inset_row, themed_hex_card, ShapeBox, ShapeType,
};
use crate::libraries::style::{
    box_cut, close_button, flat_btn, hex_button, inset_top_bottom, inset_x, overlay_input_padding,
    overlay_input_style, overlay_scroll_style, shell_font,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: u64,
    pub content: String,
    pub ts: String,
}

pub const NOTES_INPUT_ID: &str = "notes_input";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Alphabetical,
    Newest,
    Oldest,
}

impl SortMode {
    fn next(self) -> Self {
        match self {
            SortMode::Alphabetical => SortMode::Newest,
            SortMode::Newest => SortMode::Oldest,
            SortMode::Oldest => SortMode::Alphabetical,
        }
    }
    fn label(self) -> &'static str {
        match self {
            SortMode::Alphabetical => "A-Z",
            SortMode::Newest => "Newest",
            SortMode::Oldest => "Oldest",
        }
    }
}

#[derive(Debug, Clone)]
pub enum NotesMessage {
    SearchOrNewChanged(String),
    AddNote,
    DeleteNote(u64),
    CopyNote(String),
    SelectNext,
    SelectPrev,
    DeleteSelected,
    CycleSortMode,
    Refocus,
}

pub struct NotesOverlay {
    pub input_text: String,
    pub notes: Vec<NoteItem>,
    pub selected_id: Option<u64>,
    pub sort_mode: SortMode,
}

impl Default for NotesOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl NotesOverlay {
    pub fn new() -> Self {
        Self {
            notes: Self::load(),
            ..Self::empty()
        }
    }

    pub fn empty() -> Self {
        Self {
            input_text: String::new(),
            notes: Vec::new(),
            selected_id: None,
            sort_mode: SortMode::Newest,
        }
    }

    fn visible_notes(&self) -> Vec<u64> {
        let query = self.input_text.trim().to_lowercase();
        let mut notes: Vec<&NoteItem> = self
            .notes
            .iter()
            .filter(|n| {
                query.is_empty()
                    || crate::libraries::util::contains_ignore_case(&n.content, &query)
                    || n.ts.contains(&query)
            })
            .collect();
        match self.sort_mode {
            SortMode::Alphabetical => notes.sort_by_cached_key(|a| a.content.to_lowercase()),
            SortMode::Newest => notes.sort_by_key(|x| std::cmp::Reverse(x.id)),
            SortMode::Oldest => notes.sort_by_key(|a| a.id),
        }
        notes.into_iter().map(|n| n.id).collect()
    }

    /// Move the list selection forward or backward through the visible notes.
    fn step_selection(&mut self, forward: bool) {
        let visible = self.visible_notes();
        let cur = self
            .selected_id
            .and_then(|id| visible.iter().position(|v| *v == id));
        if let Some(i) = crate::libraries::util::step_wrap(cur, visible.len(), forward) {
            self.selected_id = Some(visible[i]);
        }
    }

    fn delete_note_advance(&mut self, id: u64) {
        let was_selected = self.selected_id == Some(id);
        let visible_before = self.visible_notes();
        let pos = visible_before.iter().position(|v| *v == id);

        self.notes.retain(|n| n.id != id);
        self.save();

        if !was_selected {
            return;
        }

        let visible_after = self.visible_notes();
        if visible_after.is_empty() {
            self.selected_id = None;
        } else {
            let new_pos = pos.map(|p| p.min(visible_after.len() - 1)).unwrap_or(0);
            self.selected_id = Some(visible_after[new_pos]);
        }
    }

    fn storage_path() -> PathBuf {
        crate::libraries::process::data_path("notes.json")
    }

    pub fn load() -> Vec<NoteItem> {
        Self::load_from(&Self::storage_path())
    }

    fn load_from(path: &std::path::Path) -> Vec<NoteItem> {
        if !path.exists() {
            return Vec::new();
        }
        // 8 MB cap, the same as the todo list.
        if let Some(items) =
            crate::libraries::process::read_json_capped::<Vec<NoteItem>>(path, 8 * 1024 * 1024)
        {
            return items;
        }
        let backup = path.with_extension("json.corrupt");
        match fs::rename(path, &backup) {
            Ok(()) => eprintln!(
                "[notes] unreadable notes moved aside to {}; starting with an empty list",
                backup.display()
            ),
            Err(e) => eprintln!(
                "[notes] unreadable notes at {} could not be moved aside: {e}",
                path.display()
            ),
        }
        Vec::new()
    }

    pub fn save(&self) {
        crate::libraries::process::write_json_private(&Self::storage_path(), &self.notes);
    }

    pub fn update(&mut self, message: NotesMessage) {
        match message {
            NotesMessage::SearchOrNewChanged(val) => {
                self.input_text = val;
            }
            NotesMessage::AddNote => {
                let clean = self.input_text.trim();
                if !clean.is_empty() {
                    let max_id = self.notes.iter().map(|n| n.id).max().unwrap_or(0);
                    let ts = Local::now().format("%Y-%m-%d %H:%M").to_string();
                    self.notes.insert(
                        0,
                        NoteItem {
                            id: max_id + 1,
                            content: clean.to_string(),
                            ts,
                        },
                    );
                    self.input_text.clear();
                    self.save();
                }
            }
            NotesMessage::DeleteNote(id) => {
                self.delete_note_advance(id);
            }
            NotesMessage::SelectNext => self.step_selection(true),
            NotesMessage::SelectPrev => self.step_selection(false),
            NotesMessage::DeleteSelected => {
                if !self.input_text.is_empty() {
                    return;
                }
                if let Some(id) = self.selected_id {
                    self.delete_note_advance(id);
                }
            }
            NotesMessage::CycleSortMode => {
                self.sort_mode = self.sort_mode.next();
            }
            // The app copies and focuses before the overlay sees these.
            NotesMessage::CopyNote(_) | NotesMessage::Refocus => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, NotesMessage> {
        let (win_w, win_h) = settings.get_window_size("notes", 840, 650);

        let (cut_f, angle_deg, header_inset, body_inset, footer_inset) =
            hex_card_insets(theme, win_w, win_h);

        let input = text_input("Type note to save [Enter to add]...", &self.input_text)
            .id(NOTES_INPUT_ID)
            .font(shell_font(iced::font::Weight::Normal))
            .on_input(NotesMessage::SearchOrNewChanged)
            .on_submit(NotesMessage::AddNote)
            .padding(overlay_input_padding(theme))
            .size(theme.font_size_overlay as f32)
            .style(overlay_input_style(theme));

        let visible_ids = self.visible_notes();
        let mut list_col = column![].spacing(8.0 * theme.scale);

        for id in &visible_ids {
            let Some(note) = self.notes.iter().find(|n| n.id == *id) else {
                continue;
            };
            let id = note.id;
            let content_clone = note.content.clone();
            let is_sel = self.selected_id == Some(id);

            let row_item = row![
                text("📌").size(theme.font_size_overlay as f32),
                column![
                    text(&note.ts)
                        .size((theme.font_size_overlay as f32) * 0.85)
                        .color(theme.warning),
                    text(&note.content)
                        .size(theme.font_size_overlay as f32)
                        .color(theme.text),
                ]
                .width(Length::Fill)
                .spacing(4.0 * theme.scale),
                close_button(
                    NotesMessage::DeleteNote(id),
                    theme.font_size_overlay as f32,
                    [6.0 * theme.scale, 6.0 * theme.scale],
                    theme.danger,
                ),
            ]
            .spacing(16.0 * theme.scale)
            .align_y(Alignment::Center);

            let bg = if is_sel {
                theme.surface_alt
            } else {
                theme.background
            };
            // Every note gets a visible box; the selected one only changes
            // its colour. The chamfered row matches the other list modules;
            // the content is the base layer so it sets the row height.
            let border_col = if is_sel { theme.text } else { theme.border };
            let border_w = theme.control_border_width;

            let row_content = container(row_item)
                .padding([10.0 * theme.scale, 14.0 * theme.scale])
                .width(Length::Fill);
            let row_bg = ShapeBox::new()
                .shape(ShapeType::Hexagon {
                    cut: box_cut(theme.scale),
                })
                .background(bg)
                .border(border_col, border_w)
                .size(Length::Fill, Length::Fill);

            let note_card = button(Stack::new().push(row_content).push_under(row_bg.view()))
                .on_press(NotesMessage::CopyNote(content_clone))
                .padding(0.0 * theme.scale)
                .width(Length::Fill)
                .style(flat_btn);

            // Inset the row slightly so highlight doesn't touch corners
            list_col = list_col.push(container(note_card).padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: 8.0,
                right: 8.0,
            }));
        }

        let sort_btn = hex_button(
            text(format!("Sort: {}", self.sort_mode.label()))
                .size((theme.font_size_overlay as f32) * 0.85)
                .color(theme.text),
            Some(NotesMessage::CycleSortMode),
            theme.surface_alt,
            theme.border,
            1.0,
            box_cut(theme.scale),
            Padding::from([6.0 * theme.scale, 12.0 * theme.scale]),
            Length::Shrink,
        );

        let header_row = inset_row(
            row![
                // Fill + clip keeps the sort button on the card even when the
                // overlay font is large.
                container(
                    text("📝 QUICK NOTES")
                        .size(theme.font_size_overlay as f32)
                        .color(theme.text),
                )
                .width(Length::Fill)
                .clip(true),
                sort_btn,
            ]
            .align_y(Alignment::Center),
            header_inset,
        );

        let input_row = container(input)
            .width(Length::Fill)
            .padding(inset_x(body_inset));

        let list_container = container(
            scrollable(list_col)
                .style(overlay_scroll_style(theme))
                .height(Length::Fill),
        )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(inset_x(body_inset));

        let footer_row = inset_row(
            text("Click note to copy  •  ✕ to delete  •  ESC to dismiss")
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
    use super::{NoteItem, NotesOverlay};

    fn temp_file(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "mbs-notes-{}-{}",
            tag,
            crate::libraries::process::random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.json");
        (dir, path)
    }

    #[test]
    fn unreadable_notes_are_moved_aside() {
        let (dir, path) = temp_file("corrupt");
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(NotesOverlay::load_from(&path).is_empty());
        assert!(!path.exists());
        assert!(dir.join("notes.json.corrupt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oversized_notes_are_moved_aside() {
        let (dir, path) = temp_file("large");
        std::fs::write(&path, vec![b' '; 9 * 1024 * 1024]).unwrap();
        assert!(NotesOverlay::load_from(&path).is_empty());
        assert!(dir.join("notes.json.corrupt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn valid_notes_load() {
        let (dir, path) = temp_file("valid");
        let notes = vec![NoteItem {
            id: 1,
            content: "hello".into(),
            ts: "2026-01-01 10:00".into(),
        }];
        std::fs::write(&path, serde_json::to_string(&notes).unwrap()).unwrap();
        let loaded = NotesOverlay::load_from(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].content, "hello");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
