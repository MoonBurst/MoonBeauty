//! Clipboard-related update handlers, extracted from `app/update.rs`.
//!
//! Covers `Message::Clipboard(msg)` — the entire clipboard overlay dispatch,
//! including image preview (JXL via `handle_for_path`), OCR, and reveal.

use crate::app::{Message, MoonBeautyApp};
use iced::Task as Command;
use moonbeauty::overlays::clipboard::{
    list_scroll_y, window_size, ClipFilter, ClipTab, ClipboardMessage, ClipboardOverlay,
    CLIPBOARD_SEARCH_ID,
};

impl MoonBeautyApp {
    fn clipboard_focus_cmd(&self) -> Command<Message> {
        iced::widget::operation::focus(CLIPBOARD_SEARCH_ID).map(Message::Clipboard)
    }

    fn clipboard_select_cmd(&self, id: u64, pos: usize) -> Command<Message> {
        let (_, win_h) = window_size(&self.settings);
        Command::batch([
            Command::perform(
                ClipboardOverlay::load_preview(id),
                move |(text, image_data)| {
                    Message::Clipboard(ClipboardMessage::PreviewLoaded {
                        id,
                        text,
                        image_data,
                    })
                },
            ),
            iced::widget::operation::scroll_to(
                iced::widget::Id::new("clip_list"),
                iced::widget::scrollable::AbsoluteOffset {
                    x: 0.0,
                    y: list_scroll_y(win_h, pos),
                },
            ),
        ])
    }

    /// Select the first visible entry after a filter or query change, or
    /// clear the preview when nothing matches.
    fn clipboard_select_first_cmd(&mut self) -> Command<Message> {
        let ids = self.clipboard.filtered_ids();
        if let Some(&first_id) = ids.first() {
            self.clipboard.selected_id = Some(first_id);
            self.clipboard_select_cmd(first_id, 0)
        } else {
            self.clipboard.selected_id = None;
            self.clipboard.preview_text.clear();
            self.clipboard.preview_image = None;
            Command::none()
        }
    }

    pub(crate) fn handle_clipboard(&mut self, msg: ClipboardMessage) -> Command<Message> {
        match msg {
            ClipboardMessage::Refocus => return self.clipboard_focus_cmd(),
            ClipboardMessage::WipeAll => {
                self.clipboard.entries.clear();
                self.clipboard.selected_id = None;
                self.clipboard.preview_text.clear();
                self.clipboard.preview_image = None;
                return Command::perform(
                    async move {
                        ClipboardOverlay::wipe().await;
                    },
                    |_| Message::DismissActiveOverlay,
                );
            }
            ClipboardMessage::SetFilter(f) => {
                self.clipboard.focused_tab = None;
                self.clipboard.filter = f;
                let select = self.clipboard_select_first_cmd();
                let focus = self.clipboard_focus_cmd();
                return Command::batch([focus, select]);
            }
            ClipboardMessage::CycleTab(backward) => {
                let tab = self.clipboard.cycle_tab(backward);
                let focus = self.clipboard_focus_cmd();
                if let Some(filter) = tab.filter() {
                    self.clipboard.filter = filter;
                    let select = self.clipboard_select_first_cmd();
                    return Command::batch([focus, select]);
                }
                return focus;
            }
            ClipboardMessage::Confirm => match self.clipboard.focused_tab {
                Some(ClipTab::Text) => {
                    return self.handle_clipboard(ClipboardMessage::SetFilter(ClipFilter::Text))
                }
                Some(ClipTab::Images) => {
                    return self.handle_clipboard(ClipboardMessage::SetFilter(ClipFilter::Images))
                }
                Some(ClipTab::Reveal) => {
                    if let Some(id) = self.clipboard.selected_id {
                        let is_image = self
                            .clipboard
                            .entries
                            .iter()
                            .any(|e| e.id == id && e.is_image);
                        if is_image {
                            return self.handle_clipboard(ClipboardMessage::RevealImage(id));
                        }
                    }
                }
                None => return self.handle_clipboard(ClipboardMessage::CopySelected),
            },
            ClipboardMessage::SearchChanged(q) => {
                self.clipboard.focused_tab = None;
                self.clipboard.search_query = q;
                let vis = self.clipboard.filtered_ids();
                if let Some(&first_id) = vis.first() {
                    if self
                        .clipboard
                        .selected_id
                        .is_none_or(|id| !vis.contains(&id))
                    {
                        self.clipboard.selected_id = Some(first_id);
                        return self.clipboard_select_cmd(first_id, 0);
                    }
                } else {
                    self.clipboard.selected_id = None;
                    self.clipboard.preview_text.clear();
                    self.clipboard.preview_image = None;
                }
            }
            ClipboardMessage::Reloaded(entries) => {
                self.clipboard.entries = entries;
                let has_selected = self
                    .clipboard
                    .selected_id
                    .is_some_and(|id| self.clipboard.entries.iter().any(|e| e.id == id));
                if !has_selected {
                    return self.clipboard_select_first_cmd();
                }
            }
            ClipboardMessage::SelectNext => {
                self.clipboard.focused_tab = None;
                let ids = self.clipboard.filtered_ids();
                if ids.is_empty() {
                    return Command::none();
                }
                let next_idx = self
                    .clipboard
                    .selected_id
                    .and_then(|sel| ids.iter().position(|&id| id == sel))
                    .map(|p| (p + 1) % ids.len())
                    .unwrap_or(0);
                let next_id = ids[next_idx];
                self.clipboard.selected_id = Some(next_id);
                return self.clipboard_select_cmd(next_id, next_idx);
            }
            ClipboardMessage::SelectPrev => {
                self.clipboard.focused_tab = None;
                let ids = self.clipboard.filtered_ids();
                if ids.is_empty() {
                    return Command::none();
                }
                let prev_idx = self
                    .clipboard
                    .selected_id
                    .and_then(|sel| ids.iter().position(|&id| id == sel))
                    .map(|p| (p + ids.len() - 1) % ids.len())
                    .unwrap_or(0);
                let prev_id = ids[prev_idx];
                self.clipboard.selected_id = Some(prev_id);
                return self.clipboard_select_cmd(prev_id, prev_idx);
            }
            ClipboardMessage::DeleteSelected => {
                self.clipboard.focused_tab = None;
                // Delete in a focused search field edits the query; it must
                // not remove a saved entry while the query has text.
                if !self.clipboard.search_query.is_empty() {
                    return Command::none();
                }
                if let Some(id) = self.clipboard.selected_id {
                    ClipboardOverlay::delete(id);
                    if let Some((next_id, next_pos)) = self.clipboard.delete_selected_in_memory() {
                        return self.clipboard_select_cmd(next_id, next_pos);
                    }
                }
                return Command::none();
            }
            ClipboardMessage::RevealImage(id) => {
                let dir = ClipboardOverlay::clipboard_dir();
                if let Some(path) = ClipboardOverlay::get_file_path(&dir, id) {
                    if let Ok(bytes) = std::fs::read(&path) {
                        if let Ok(revealed) =
                            moonbeauty::overlays::screenshot::watermark::reveal(&bytes)
                        {
                            let out_path = dir.join(format!("revealed_{}.jxl", id));
                            let tmp = dir.join(format!(".revealed-{}.tmp.png", id));
                            let ok = std::fs::write(&tmp, &revealed).is_ok()
                                && moonbeauty::overlays::screenshot::annotator::png_to_jxl(
                                    &tmp, &out_path,
                                )
                                .is_ok();
                            let _ = std::fs::remove_file(&tmp);
                            if ok {
                                moonbeauty::libraries::util::open_external(&out_path);
                            }
                        }
                    }
                }
                return Command::none();
            }
            ClipboardMessage::RunOcr(id) => {
                moonbeauty::dbg_log!("[ocr] RunOcr triggered for id {}", id);
                let is_img = self
                    .clipboard
                    .entries
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.is_image)
                    .unwrap_or(false);
                moonbeauty::dbg_log!("[ocr] entry found, is_image={}", is_img);
                let ocr_fut = async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        let tmp_path = moonbeauty::libraries::process::mbs_subdir("mbs-clip")
                            .join(format!("mbs-ocr-{}.png", id));
                        let ocr_ready = if let Some(src) = ClipboardOverlay::resolve_path(id) {
                            let ext = src
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            if ext == "jxl" {
                                std::process::Command::new("djxl")
                                    .arg(&src)
                                    .arg(&tmp_path)
                                    .status()
                                    .map(|s| s.success())
                                    .unwrap_or(false)
                            } else {
                                std::fs::copy(&src, &tmp_path).is_ok()
                            }
                        } else {
                            eprintln!("[ocr] could not resolve path for id={}", id);
                            false
                        };
                        if ocr_ready {
                            // Same resolution as the amogus scan: the ingest
                            // child inherits a systemd PATH that may be shorter
                            // than a terminal's.
                            let tess_out = match moonbeauty::libraries::process::find_bin(
                                "tesseract",
                                &["/run/current-system/sw/bin/tesseract"],
                            ) {
                                Some(tesseract) => std::process::Command::new(tesseract)
                                    .args([tmp_path.to_str().unwrap_or(""), "stdout"])
                                    .env_remove("LD_LIBRARY_PATH")
                                    .output(),
                                None => {
                                    eprintln!(
                                        "[ocr] tesseract not found in PATH or /run/current-system/sw/bin"
                                    );
                                    Err(std::io::Error::new(
                                        std::io::ErrorKind::NotFound,
                                        "tesseract missing",
                                    ))
                                }
                            };

                            if let Ok(tess_out) = tess_out {
                                let text =
                                    String::from_utf8_lossy(&tess_out.stdout).trim().to_string();
                                if !text.is_empty() {
                                    moonbeauty::dbg_log!("[ocr] {} chars extracted", text.len());
                                    if let Ok(mut child) = std::process::Command::new("wl-copy")
                                        .stdin(std::process::Stdio::piped())
                                        .spawn()
                                    {
                                        use std::io::Write;
                                        if let Some(mut stdin) = child.stdin.take() {
                                            let _ = stdin.write_all(text.as_bytes());
                                        }
                                        let _ = child.wait();
                                    }
                                } else {
                                    crate::dbg_log!(
                                        "[ocr] no text found — stderr: {}",
                                        String::from_utf8_lossy(&tess_out.stderr)
                                    );
                                }
                            }
                        }
                        let _ = std::fs::remove_file(&tmp_path);
                    })
                    .await;
                };

                return self.run_and_close_or_exit(ocr_fut);
            }
            ClipboardMessage::CopySelected => {
                if let Some(id) = self.clipboard.selected_id {
                    return self.run_and_close_or_exit(ClipboardOverlay::copy(id));
                }
            }
            ClipboardMessage::SelectEntry(id) => {
                self.clipboard.focused_tab = None;
                // Only reset the preview if we're actually switching to a different item.
                // This prevents the UI from flashing "Loading..." when clicking the same image.
                if self.clipboard.selected_id != Some(id) {
                    self.clipboard.preview_text = "Loading...".to_string();
                    self.clipboard.preview_image = None;
                }
                self.clipboard.selected_id = Some(id);
                return Command::perform(
                    ClipboardOverlay::load_preview(id),
                    move |(text, image_data)| {
                        Message::Clipboard(ClipboardMessage::PreviewLoaded {
                            id,
                            text,
                            image_data,
                        })
                    },
                );
            }
            ClipboardMessage::PreviewLoaded {
                id,
                text,
                image_data,
            } => {
                // Ignore stale async results from older clicks
                if Some(id) == self.clipboard.selected_id {
                    self.clipboard.preview_text = text;
                    self.clipboard.preview_image = image_data
                        .map(|(w, h, data)| iced::widget::image::Handle::from_rgba(w, h, data));
                }
            }
        }
        Command::none()
    }
}
