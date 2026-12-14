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
                                    screenshot::annotator::save_revealed_proof(&bytes)
                                        .map(|p| {
                                            eprintln!("[annotator] saved revealed proof -> {:?}", p)
                                        })
                                        .map_err(|e| format!("Reveal save failed: {e}"))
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
