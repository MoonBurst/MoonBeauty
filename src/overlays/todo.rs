use iced::widget::{button, checkbox, column, container, row, scrollable, text, text_input, Stack};
use iced::{Alignment, Element, Length, Padding};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{
    hex_insets, inset_row, themed_hex_card, ShapeBox, ShapeType,
};
use crate::libraries::style::TextExt;
use crate::libraries::style::{
    flat_btn, inset_top_bottom, inset_x, overlay_input_padding, overlay_input_style,
    overlay_scroll_style, shell_font,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: u64,
    pub task: String,
    pub completed: bool,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TodoDb {
    pub categories: Vec<String>,
    pub todos: Vec<TodoItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoFilter {
    All,
    Active,
    Completed,
}

#[derive(Debug, Clone)]
pub enum TodoMessage {
    SelectCategory(String),
    DeleteCategory(String),
    FilterChanged(TodoFilter),
    NewTaskInputChanged(String),
    AddTask,
    ToggleTask(u64),
    DeleteTask(u64),
    CategoryPrev,
    CategoryNext,
    FilterPrev,
    TaskSelectPrev,
    TaskSelectNext,
    DeleteSelected,
    EditSelected,
    EditTask(u64),
    CancelEdit,
    Refocus,
}

pub const TODO_INPUT_ID: &str = "todo_input";

pub struct TodoOverlay {
    pub db: TodoDb,
    pub active_category: String,
    pub filter: TodoFilter,
    pub new_task_text: String,
    /// Which task (by id) is keyboard-highlighted. Cleared when the task
    /// disappears (deleted, toggled off a filter, category switch).
    pub selected_task_id: Option<u64>,
    /// Which task (by id) is currently being edited. When Some, the input
    /// field contains that task's text and Enter saves back to it (instead
    /// of adding a new task). Cleared on Enter-save, Escape-cancel, or when
    /// the underlying task is deleted.
    pub editing_task_id: Option<u64>,
}

impl Default for TodoOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl TodoOverlay {
    pub fn new() -> Self {
        let mut db = Self::load();
        if db.categories.is_empty() {
            db.categories.push("Inbox".into());
        }
        let active_category = db
            .categories
            .first()
            .cloned()
            .unwrap_or_else(|| "Inbox".into());

        Self {
            db,
            active_category,
            filter: TodoFilter::All,
            new_task_text: String::new(),
            selected_task_id: None,
            editing_task_id: None,
        }
    }

    pub fn empty() -> Self {
        Self {
            db: TodoDb {
                categories: vec!["Inbox".into()],
                todos: Vec::new(),
            },
            active_category: "Inbox".into(),
            filter: TodoFilter::All,
            new_task_text: String::new(),
            selected_task_id: None,
            editing_task_id: None,
        }
    }

    pub fn visible_task_ids(&self) -> Vec<u64> {
        self.db
            .todos
            .iter()
            .filter(|t| t.category == self.active_category)
            .filter(|t| match self.filter {
                TodoFilter::All => true,
                TodoFilter::Active => !t.completed,
                TodoFilter::Completed => t.completed,
            })
            .map(|t| t.id)
            .collect()
    }

    /// Leave edit mode and clear the text its input held.
    fn stop_editing(&mut self) {
        self.editing_task_id = None;
        self.new_task_text.clear();
    }

    /// Drop the keyboard selection when its task is no longer visible.
    fn keep_selection_visible(&mut self) {
        if let Some(id) = self.selected_task_id {
            if !self.visible_task_ids().contains(&id) {
                self.selected_task_id = None;
            }
        }
    }

    /// Flip one task's done state and keep the selection valid.
    fn toggle_task(&mut self, id: u64) {
        if let Some(t) = self.db.todos.iter_mut().find(|t| t.id == id) {
            t.completed = !t.completed;
            self.save();
            self.keep_selection_visible();
        }
    }

    /// Move the active category by `step` places, wrapping around.
    /// Blocked while the user types in the task input.
    fn step_category(&mut self, step: isize) {
        if !self.new_task_text.is_empty() || self.editing_task_id.is_some() {
            return;
        }
        let count = self.db.categories.len();
        if count == 0 {
            return;
        }
        let idx = self
            .db
            .categories
            .iter()
            .position(|c| c == &self.active_category)
            .unwrap_or(0);
        let next = (idx as isize + step).rem_euclid(count as isize) as usize;
        self.active_category = self.db.categories[next].clone();
        self.selected_task_id = None;
    }

    /// Move the filter by `step` places: All → Active → Completed → All.
    fn step_filter(&mut self, step: isize) {
        const ORDER: [TodoFilter; 3] = [TodoFilter::All, TodoFilter::Active, TodoFilter::Completed];
        let idx = ORDER.iter().position(|f| *f == self.filter).unwrap_or(0);
        self.filter = ORDER[(idx as isize + step).rem_euclid(ORDER.len() as isize) as usize];
        self.keep_selection_visible();
    }

    /// Move the task selection by `step` places, wrapping around.
    /// Blocked while the user types in the task input.
    fn step_task(&mut self, step: isize) {
        if !self.new_task_text.is_empty() || self.editing_task_id.is_some() {
            return;
        }
        let visible = self.visible_task_ids();
        let Some(last) = visible.len().checked_sub(1) else {
            return;
        };
        let current = self
            .selected_task_id
            .and_then(|id| visible.iter().position(|v| *v == id));
        let pos = match current {
            Some(i) => (i as isize + step).rem_euclid(visible.len() as isize) as usize,
            None if step < 0 => last,
            None => 0,
        };
        self.selected_task_id = Some(visible[pos]);
    }

    fn storage_path() -> PathBuf {
        crate::libraries::process::data_path("todos.json")
    }

    pub fn load() -> TodoDb {
        // 8 MB cap.
        crate::libraries::process::read_json_capped::<TodoDb>(
            &Self::storage_path(),
            8 * 1024 * 1024,
        )
        .unwrap_or_else(|| TodoDb {
            categories: vec!["Inbox".into()],
            todos: Vec::new(),
        })
    }

    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        crate::libraries::process::write_json_private(&Self::storage_path(), &self.db);
    }

    pub fn update(&mut self, message: TodoMessage) {
        match message {
            TodoMessage::SelectCategory(cat) => {
                self.active_category = cat;
                self.selected_task_id = None;
                self.stop_editing();
            }
            TodoMessage::DeleteCategory(name) => {
                if name != "Inbox" {
                    self.db.categories.retain(|c| c != &name);
                    self.db.todos.retain(|t| t.category != name);
                    if self.active_category == name {
                        self.active_category = "Inbox".into();
                        self.selected_task_id = None;
                        if self.editing_task_id.is_some() {
                            self.editing_task_id = None;
                            self.new_task_text.clear();
                        }
                    } else {
                        self.keep_selection_visible();
                        if let Some(id) = self.editing_task_id {
                            if !self.db.todos.iter().any(|t| t.id == id) {
                                self.editing_task_id = None;
                                self.new_task_text.clear();
                            }
                        }
                    }
                    self.save();
                }
            }
            TodoMessage::FilterChanged(f) => {
                self.filter = f;
                self.selected_task_id = None;
                self.stop_editing();
            }
            TodoMessage::NewTaskInputChanged(txt) => {
                // 'e' / 'E' as an edit shortcut. text_input captures every
                // character key so the subscription never sees this — the
                // only hook is here, on the resulting text change. Gate on:
                //   (a) input was empty before this keystroke
                //   (b) new value is exactly "e" or "E"
                //   (c) a task is selected
                //   (d) not already editing
                // Trade-off: cannot start a new task whose first letter is
                // 'e' while a task is selected. Deselect first (Escape or
                // click another category) to type 'e' as normal.
                let first_char_e = self.new_task_text.is_empty()
                    && txt.chars().count() == 1
                    && txt
                        .chars()
                        .next()
                        .map(|c| c.eq_ignore_ascii_case(&'e'))
                        .unwrap_or(false);
                if first_char_e && self.selected_task_id.is_some() && self.editing_task_id.is_none()
                {
                    if let Some(id) = self.selected_task_id {
                        if let Some(t) = self.db.todos.iter().find(|t| t.id == id) {
                            self.editing_task_id = Some(id);
                            self.new_task_text = t.task.clone();
                            crate::dbg_log!("[todo] 'e' intercepted → edit mode (id={})", id);
                            return;
                        }
                    }
                }
                self.new_task_text = txt;
            }
            TodoMessage::AddTask => {
                // 3-way dispatch on Enter (fires via text_input::on_submit):
                //   non-empty input + editing -> save edit
                //   non-empty input + not editing -> add new task
                //   empty input + selection -> toggle complete
                let clean = self.new_task_text.trim().to_string();
                if !clean.is_empty() {
                    if let Some(edit_id) = self.editing_task_id {
                        if let Some(t) = self.db.todos.iter_mut().find(|t| t.id == edit_id) {
                            t.task = clean;
                            self.save();
                        }
                        self.editing_task_id = None;
                        self.new_task_text.clear();
                        self.selected_task_id = Some(edit_id);
                    } else {
                        let max_id = self.db.todos.iter().map(|t| t.id).max().unwrap_or(0);
                        let new_id = max_id + 1;
                        self.db.todos.push(TodoItem {
                            id: new_id,
                            task: clean,
                            completed: false,
                            category: self.active_category.clone(),
                        });
                        self.new_task_text.clear();
                        self.save();
                        self.selected_task_id = Some(new_id);
                    }
                } else if let Some(id) = self.selected_task_id {
                    // Empty input: treat Enter as "toggle selected"
                    self.toggle_task(id);
                }
            }
            TodoMessage::ToggleTask(id) => self.toggle_task(id),
            TodoMessage::DeleteTask(id) => {
                self.db.todos.retain(|t| t.id != id);
                if self.selected_task_id == Some(id) {
                    self.selected_task_id = None;
                }
                if self.editing_task_id == Some(id) {
                    self.editing_task_id = None;
                    self.new_task_text.clear();
                }
                self.save();
            }
            TodoMessage::CategoryPrev => self.step_category(-1),
            TodoMessage::CategoryNext => self.step_category(1),
            TodoMessage::FilterPrev => self.step_filter(-1),
            TodoMessage::TaskSelectPrev => self.step_task(-1),
            TodoMessage::TaskSelectNext => self.step_task(1),
            TodoMessage::DeleteSelected => {
                // Guard: if input has text, Delete means "delete char
                // before/after cursor", NOT "delete selected task".
                // text_input handles the char; we no-op.
                if !self.new_task_text.is_empty() {
                    return;
                }
                crate::dbg_log!(
                    "[todo] DeleteSelected fired (sel={:?})",
                    self.selected_task_id
                );
                if let Some(id) = self.selected_task_id {
                    self.db.todos.retain(|t| t.id != id);
                    if self.editing_task_id == Some(id) {
                        self.editing_task_id = None;
                        self.new_task_text.clear();
                    }
                    self.selected_task_id = None;
                    self.save();
                }
            }
            TodoMessage::EditSelected => {
                if let Some(id) = self.selected_task_id {
                    if let Some(t) = self.db.todos.iter().find(|t| t.id == id) {
                        self.editing_task_id = Some(id);
                        self.new_task_text = t.task.clone();
                    }
                }
            }
            TodoMessage::EditTask(id) => {
                if let Some(t) = self.db.todos.iter().find(|t| t.id == id) {
                    self.selected_task_id = Some(id);
                    self.editing_task_id = Some(id);
                    self.new_task_text = t.task.clone();
                }
            }
            TodoMessage::CancelEdit => {
                self.editing_task_id = None;
                self.new_task_text.clear();
            }
            TodoMessage::Refocus => {}
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &crate::libraries::config::settings::ShellSettings,
    ) -> Element<'a, TodoMessage> {
        {
            use std::sync::OnceLock;
            static ONCE: OnceLock<()> = OnceLock::new();
            ONCE.get_or_init(|| {
                crate::dbg_log!(
                    "[todo-view] overlay_font_size={} normal_font_size={}",
                    theme.font_size_overlay,
                    theme.font_size_normal
                );
            });
        }

        let (win_w, win_h) = settings.get_window_size("todo", 840, 650);
        let mut cat_row = row![].spacing(8.0 * theme.scale).align_y(Alignment::Center);
        for cat in &self.db.categories {
            let is_sel = cat == &self.active_category;
            let col = if is_sel { theme.success } else { theme.text };
            let cat_clone = cat.clone();

            let cat_btn = button(
                text(cat)
                    .size((theme.font_size_normal) as f32)
                    .color(col)
                    .bold(),
            )
            .on_press(TodoMessage::SelectCategory(cat_clone))
            .padding([6.0 * theme.scale, 12.0 * theme.scale])
            .style(flat_btn);

            cat_row = cat_row.push(cat_btn);
        }

        let input = text_input("Add a task and press [Enter]...", &self.new_task_text)
            .id(TODO_INPUT_ID)
            .font(shell_font(iced::font::Weight::Normal))
            .on_input(TodoMessage::NewTaskInputChanged)
            .on_submit(TodoMessage::AddTask)
            .padding(overlay_input_padding(theme))
            .size(theme.font_size_overlay as f32)
            .style(overlay_input_style(theme));

        let mut list_col = column![].spacing(6.0 * theme.scale);
        for item in self.db.todos.iter().filter(|t| {
            t.category == self.active_category
                && match self.filter {
                    TodoFilter::All => true,
                    TodoFilter::Active => !t.completed,
                    TodoFilter::Completed => t.completed,
                }
        }) {
            let id = item.id;
            let is_done = item.completed;

            let is_editing = self.editing_task_id == Some(id);
            let row_item = row![
                checkbox(is_done).on_toggle(move |_| TodoMessage::ToggleTask(id)),
                text(&item.task)
                    .size(theme.font_size_overlay as f32)
                    .color(if is_done { theme.muted } else { theme.text })
                    .width(Length::Fill),
                button(
                    text("✎")
                        .size(theme.font_size_overlay as f32)
                        .color(if is_editing {
                            theme.success
                        } else {
                            theme.text
                        })
                )
                .on_press(TodoMessage::EditTask(id))
                .padding(4.0 * theme.scale)
                .style(flat_btn),
                button(
                    text("✕")
                        .size(theme.font_size_overlay as f32)
                        .color(theme.danger)
                )
                .on_press(TodoMessage::DeleteTask(id))
                .padding(4.0 * theme.scale)
                .style(flat_btn),
            ]
            .spacing(16.0 * theme.scale)
            .align_y(Alignment::Center);

            let is_sel = self.selected_task_id == Some(id);
            // Row bg is applied to a narrower wrapper than the row
            // content itself (below), so at the top of the list the
            // highlight can't touch the octagon corners.
            let bg = if is_editing {
                theme.background
            } else if is_sel {
                theme.surface_alt
            } else {
                theme.background
            };
            let border_col = if is_editing {
                theme.success
            } else if is_sel {
                theme.text
            } else {
                theme.border
            };
            // Every task gets a visible box; the selected one only changes
            // colour, and an editing one thickens.
            let border_w = if is_editing {
                theme.control_border_width * 1.5
            } else {
                theme.control_border_width
            };
            // Chamfered row like the other list modules. The content is the
            // base layer so it sets the row height; the shape fills it.
            let row_content = container(row_item)
                .padding([10.0 * theme.scale, 14.0 * theme.scale])
                .width(Length::Fill);
            let row_bg = ShapeBox::new()
                .shape(ShapeType::Hexagon {
                    cut: (16.0 * theme.scale).round() as u16,
                })
                .background(bg)
                .border(border_col, border_w)
                .size(Length::Fill, Length::Fill);
            // Wrap the styled row in an outer container with horizontal
            // margin, so the highlight never touches the card edges.
            list_col = list_col.push(
                container(Stack::new().push(row_content).push_under(row_bg.view()))
                    .width(Length::Fill)
                    .padding(Padding {
                        top: 0.0,
                        bottom: 0.0,
                        left: 8.0,
                        right: 8.0,
                    }),
            );
        }

        let filter_row = row![
            text("Filter:")
                .size((theme.font_size_normal) as f32)
                .bold()
                .color(theme.text),
            button(
                text("All")
                    .size((theme.font_size_overlay as f32) * 0.85)
                    .color(if self.filter == TodoFilter::All {
                        theme.success
                    } else {
                        theme.text
                    })
            )
            .on_press(TodoMessage::FilterChanged(TodoFilter::All))
            .style(flat_btn),
            button(
                text("Active")
                    .size((theme.font_size_overlay as f32) * 0.85)
                    .color(if self.filter == TodoFilter::Active {
                        theme.success
                    } else {
                        theme.text
                    })
            )
            .on_press(TodoMessage::FilterChanged(TodoFilter::Active))
            .style(flat_btn),
            button(
                text("Completed")
                    .size((theme.font_size_overlay as f32) * 0.85)
                    .color(if self.filter == TodoFilter::Completed {
                        theme.success
                    } else {
                        theme.text
                    })
            )
            .on_press(TodoMessage::FilterChanged(TodoFilter::Completed))
            .style(flat_btn),
        ]
        .spacing(12.0 * theme.scale)
        .align_y(Alignment::Center);

        // Angled hexagon matches the rest of the shell (launcher, calc,
        // lockscreen, dictionary). The shape needs an explicit size —
        // without it, ShapeBox fills the parent and gets squeezed when
        // rendered inside the bar's 42px-tall window.
        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        // Per-row horizontal insets so content clears the angled-hexagon
        // corner cuts.
        let pad_top = 20.0_f32;
        let pad_bottom = 20.0_f32;
        let (header_inset, body_inset, footer_inset) = hex_insets(cut_f, angle_deg, win_w, win_h);
        crate::dbg_log!(
            "[todo-size] win={}x{} cut={} angle={} header_inset={:.1} body_inset={:.1} footer_inset={:.1}",
            win_w, win_h, cut_f, angle_deg, header_inset, body_inset, footer_inset
        );
        // Per-row containers get independent horizontal insets so content
        // clears the octagon diagonals at top and bottom.
        let header_row = inset_row(
            row![
                text("✅ TASK BOARD")
                    .size(theme.font_size_overlay as f32)
                    .color(theme.text),
                scrollable(cat_row)
                    .style(overlay_scroll_style(theme))
                    .width(Length::Fill),
            ]
            .spacing(16.0 * theme.scale)
            .align_y(Alignment::Center),
            header_inset,
        );

        let input_row = container(input)
            .width(Length::Fill)
            .padding(inset_x(body_inset));

        let list_container = container(
            scrollable(list_col)
                .id(iced::widget::Id::new("todo_list"))
                .style(overlay_scroll_style(theme))
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(inset_x(body_inset));

        let filter_container = container(filter_row)
            .width(Length::Fill)
            .padding(inset_x(footer_inset));

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![header_row, input_row, list_container, filter_container]
                .spacing(14.0 * theme.scale)
                .padding(inset_top_bottom(pad_top, pad_bottom)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{TodoFilter, TodoItem, TodoMessage, TodoOverlay};

    fn seeded_todo() -> TodoOverlay {
        let mut ov = TodoOverlay::empty();
        ov.db.categories = vec!["Inbox".into(), "Work".into()];
        ov.db.todos = vec![
            TodoItem {
                id: 1,
                task: "Inbox A".into(),
                completed: false,
                category: "Inbox".into(),
            },
            TodoItem {
                id: 2,
                task: "Inbox B".into(),
                completed: true,
                category: "Inbox".into(),
            },
            TodoItem {
                id: 3,
                task: "Work A".into(),
                completed: false,
                category: "Work".into(),
            },
        ];
        ov
    }

    #[test]
    fn task_select_prev_respects_typing_and_edit_guards() {
        let mut ov = seeded_todo();
        ov.selected_task_id = Some(2);

        ov.new_task_text = "draft".into();
        ov.update(TodoMessage::TaskSelectPrev);
        assert_eq!(ov.selected_task_id, Some(2));

        ov.new_task_text.clear();
        ov.editing_task_id = Some(2);
        ov.update(TodoMessage::TaskSelectPrev);
        assert_eq!(ov.selected_task_id, Some(2));

        ov.editing_task_id = None;
        ov.update(TodoMessage::TaskSelectPrev);
        assert_eq!(ov.selected_task_id, Some(1));
    }

    #[test]
    fn category_prev_next_clears_selection_and_respects_edit_guard() {
        let mut ov = seeded_todo();
        ov.selected_task_id = Some(1);
        ov.update(TodoMessage::CategoryNext);
        assert_eq!(ov.active_category, "Work");
        assert_eq!(ov.selected_task_id, None);

        ov.selected_task_id = Some(3);
        ov.editing_task_id = Some(3);
        ov.update(TodoMessage::CategoryPrev);
        assert_eq!(ov.active_category, "Work");

        ov.editing_task_id = None;
        ov.update(TodoMessage::CategoryPrev);
        assert_eq!(ov.active_category, "Inbox");
        assert_eq!(ov.selected_task_id, None);
    }

    #[test]
    fn filter_prev_next_clears_hidden_selection() {
        let mut ov = seeded_todo();
        ov.selected_task_id = Some(1); // active task
        ov.update(TodoMessage::FilterPrev); // All -> Completed
        assert_eq!(ov.filter, TodoFilter::Completed);
        assert_eq!(ov.selected_task_id, None);

        ov.selected_task_id = Some(2); // completed task
        ov.update(TodoMessage::FilterPrev); // Completed -> Active
        assert_eq!(ov.filter, TodoFilter::Active);
        assert_eq!(ov.selected_task_id, None);
    }

    #[test]
    fn delete_category_clears_stale_selection_and_edit() {
        let mut ov = seeded_todo();
        ov.update(TodoMessage::SelectCategory("Work".into()));
        ov.update(TodoMessage::EditTask(3));
        ov.update(TodoMessage::DeleteCategory("Work".into()));
        assert_eq!(ov.active_category, "Inbox");
        assert_eq!(ov.selected_task_id, None);
        assert_eq!(ov.editing_task_id, None);
        assert!(ov.new_task_text.is_empty());
    }
}
