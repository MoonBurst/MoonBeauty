use super::*;
use moonbeauty::overlays::screenshot;
use moonbeauty::overlays::screenshot::annotator::AnnotatorMessage;
use moonbeauty::overlays::screenshot::annotator::Tool;
use moonbeauty::overlays::screenshot::save_annotated_image;

impl MoonBeautyApp {
    pub(crate) fn handle_annotator(&mut self, msg: AnnotatorMessage) -> Command<Message> {
        let is_text_press =
            matches!(msg, AnnotatorMessage::Pressed(_)) && self.annotator.tool == Tool::Text;
        match msg {
            AnnotatorMessage::ToggleReveal => {
                self.annotator.reveal_mode = !self.annotator.reveal_mode;
                if !self.annotator.reveal_mode {
                    self.annotator.status = "Draw · Enter saves & closes · ESC cancels".into();
                } else if self.annotator.reveal_bytes.is_some() {
                    self.annotator.status = "Reveal: watermark amplified".into();
                } else if let Some(source) = self.annotator.source_path.clone() {
                    self.annotator.status = "Revealing watermark...".into();
                    return Command::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                std::fs::read(&source)
                                    .map_err(|e| e.to_string())
                                    .and_then(|b| screenshot::watermark::reveal(&b))
                            })
                            .await
                            .map_err(|e| e.to_string())
                            .and_then(|r| r)
                        },
                        |res| Message::Annotator(AnnotatorMessage::RevealReady(res)),
                    );
                } else {
                    self.annotator.status = "Reveal: no source image".into();
                    self.annotator.reveal_mode = false;
                }
            }
            AnnotatorMessage::Save => {
                if self.annotator.saving {
                    return Command::none();
                }
                if self.annotator.reveal_mode {
                    if let Some(bytes) = self.annotator.reveal_bytes.clone() {
                        self.annotator.saving = true;
                        self.annotator.status = "Saving revealed image...".into();
                        return Command::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let save_dir = dirs::picture_dir()
                                        .unwrap_or_else(|| {
                                            moonbeauty::libraries::process::home_dir()
                                                .join("Pictures")
                                        })
                                        .join("Screenshots");
                                    std::fs::create_dir_all(&save_dir)
                                        .map_err(|e| format!("Reveal save failed: {e}"))?;
                                    let time_str =
                                        chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
                                    let stem = format!("Revealed {time_str}");
                                    // Two saves in the same second must not overwrite
                                    // each other.
                                    let mut out = save_dir.join(format!("{stem}.jxl"));
                                    let mut dup = 2;
                                    while out.exists() {
                                        out = save_dir.join(format!("{stem}-{dup}.jxl"));
                                        dup += 1;
                                    }

                                    // reveal() emits PNG bytes; encode to JXL for disk.
                                    let tmp_reveal = save_dir.join(format!(
                                        ".mbs-reveal-{}.png",
                                        std::process::id()
                                    ));
                                    std::fs::write(&tmp_reveal, &bytes)
                                        .map_err(|e| format!("Reveal save failed: {e}"))?;
                                    let convert_res =
                                        moonbeauty::overlays::screenshot::annotator::png_to_jxl(
                                            &tmp_reveal,
                                            &out,
                                        );
                                    let _ = std::fs::remove_file(&tmp_reveal);
                                    convert_res.map_err(|_| {
                                        "Reveal save failed: JXL encode".to_string()
                                    })?;

                                    eprintln!("[annotator] saved revealed proof -> {:?}", out);
                                    let filename = out
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .to_string();
                                    let display_name = format!("📸 {}", filename);
                                    let _ =
                                        moonbeauty::overlays::clipboard::ClipboardOverlay::add_entry(
                                            &out,
                                            Some(display_name),
                                        );
                                    moonbeauty::overlays::clipboard::serve_uri_list(&[out]);
                                    Ok(())
                                })
                                .await
                                .map_err(|e| format!("Save failed: {e}"))
                                .and_then(|r| r)
                            },
                            |res| Message::Annotator(AnnotatorMessage::SaveDone(res)),
                        );
                    } else {
                        self.annotator.status = "Reveal not ready".into();
                    }
                } else {
                    let source = self.annotator.source_path.clone();
                    let annotations = self.annotator.annotations.clone();
                    let watermark = if self.annotator.watermark_input.is_empty() {
                        None
                    } else {
                        Some(self.annotator.watermark_input.clone())
                    };
                    let fmt = self.settings.media.screenshot_save_format;
                    match source {
                        Some(p) => {
                            self.annotator.saving = true;
                            self.annotator.status = "Saving...".into();
                            return Command::perform(
                                async move {
                                    tokio::task::spawn_blocking(move || {
                                        save_annotated_image(p, annotations, watermark, fmt)
                                            .map(|paths| {
                                                eprintln!(
                                                    "[annotator] saved {} file(s)",
                                                    paths.len()
                                                );
                                            })
                                            .map_err(|e| format!("Save failed: {e}"))
                                    })
                                    .await
                                    .map_err(|e| format!("Save failed: {e}"))
                                    .and_then(|r| r)
                                },
                                |res| Message::Annotator(AnnotatorMessage::SaveDone(res)),
                            );
                        }
                        None => self.annotator.status = "Save failed: no source image".into(),
                    }
                }
            }
            AnnotatorMessage::RevealReady(res) => match res {
                Ok(bytes) => {
                    self.annotator.reveal_handle =
                        Some(iced::widget::image::Handle::from_bytes(bytes.clone()));
                    self.annotator.reveal_bytes = Some(bytes);
                    if self.annotator.reveal_mode {
                        self.annotator.status = "Reveal: watermark amplified".into();
                    }
                }
                Err(e) => {
                    self.annotator.status = format!("Reveal failed: {e}");
                    self.annotator.reveal_mode = false;
                }
            },
            AnnotatorMessage::SaveDone(res) => {
                self.annotator.saving = false;
                match res {
                    Ok(()) => return self.close_or_exit(),
                    Err(e) => self.annotator.status = e,
                }
            }
            AnnotatorMessage::Cancel => return self.close_or_exit(),
            other => self.annotator.update(other),
        }
        if is_text_press {
            return Command::none();
        }

        Command::none()
    }
}
