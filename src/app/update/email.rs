//! Email-related update handlers, extracted from `app/update.rs`.
//!
//! Covers `Message::Email(msg)` — the entire email overlay dispatch.

use crate::app::{Message, MoonBeautyApp};
use iced::Task as Command;
use moonbeauty::overlays::email::{EmailEffect, EmailMessage};

/// Apply the local index changes for a message the server accepted as moved or
/// deleted. Nothing is written before the network request succeeds, so a
/// failed request leaves the cached list in its previous state.
fn finalize_email_removal(
    folder: &str,
    source: &str,
    id: &str,
    trash_env: Option<moonbeauty::libraries::backend::email::client::NativeEnvelope>,
) {
    let folder_key = if folder == "Unread" { "INBOX" } else { folder };
    let mut envs = moonbeauty::libraries::backend::email::client::load_index(folder_key);
    envs.retain(|e| e.id != id);
    moonbeauty::libraries::backend::email::client::save_index(folder_key, &envs);
    if source != folder_key {
        let mut src_envs = moonbeauty::libraries::backend::email::client::load_index(source);
        src_envs.retain(|e| e.id != id);
        moonbeauty::libraries::backend::email::client::save_index(source, &src_envs);
    }
    if let Some(env) = trash_env {
        let mut trash = moonbeauty::libraries::backend::email::client::load_index("Trash");
        if !trash.iter().any(|e| e.id == env.id) {
            trash.insert(0, env);
            moonbeauty::libraries::backend::email::client::save_index("Trash", &trash);
        }
    }
}

impl MoonBeautyApp {
    fn email_post_remove_commands(&mut self, next_id: Option<String>) -> Vec<Command<Message>> {
        let mut cmds = Vec::new();
        if let Some(id) = next_id {
            cmds.push(self.handle_email(EmailMessage::SelectMail(id)));
        }
        let vis_pos = self
            .email
            .visible_envelopes()
            .iter()
            .position(|(i, _)| *i == self.email.selected_index)
            .unwrap_or(0);
        let scroll_y = (vis_pos as f32 * 64.0 - 180.0).max(0.0);
        cmds.push(iced::widget::operation::scroll_to(
            iced::widget::Id::new("email_mail_list"),
            iced::widget::scrollable::AbsoluteOffset {
                x: 0.0,
                y: scroll_y,
            },
        ));
        cmds
    }

    pub(crate) fn handle_email(&mut self, msg: EmailMessage) -> Command<Message> {
        let effect = self.email.update(msg);
        self.run_email_effect(effect)
    }

    fn run_email_effect(&mut self, effect: EmailEffect) -> Command<Message> {
        match effect {
            EmailEffect::None => Command::none(),
            EmailEffect::Batch(effects) => Command::batch(
                effects
                    .into_iter()
                    .map(|effect| self.run_email_effect(effect))
                    .collect::<Vec<_>>(),
            ),
            EmailEffect::CloseOrExit => self.close_or_exit(),
            EmailEffect::FocusSearch => {
                iced::widget::operation::focus(moonbeauty::overlays::email::EMAIL_SEARCH_ID)
                    .map(Message::Email)
            }
            EmailEffect::FocusCompose => {
                let target_id = if self.email.compose_to.is_empty() {
                    moonbeauty::overlays::email::COMPOSE_TO_ID
                } else {
                    moonbeauty::overlays::email::COMPOSE_BODY_ID
                };
                iced::widget::operation::focus(target_id).map(Message::Email)
            }
            EmailEffect::LoadFolder(folder) => {
                let f_fetch = folder.clone();
                Command::perform(
                    async move {
                        moonbeauty::libraries::backend::email::client::load_envelopes_cached(
                            &f_fetch,
                        )
                    },
                    move |envs| Message::Email(EmailMessage::EnvelopesLoaded(folder, envs)),
                )
            }
            EmailEffect::LoadMail { folder, id, gen } => {
                let source = moonbeauty::libraries::backend::email::local_sort::source_folder_for(
                    &id, &folder,
                )
                .unwrap_or_else(|| folder.clone());
                let id_resp = id.clone();
                let gen_state = self.email.mail_load_gen.clone();
                Command::perform(
                    async move {
                        // A quick scroll selects many rows in a row. Wait a
                        // short moment so only the row the user stops on opens
                        // an IMAP session.
                        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                        if gen_state.load(std::sync::atomic::Ordering::Relaxed) != gen {
                            return None;
                        }
                        Some(
                            moonbeauty::libraries::backend::email::client::read_message(
                                &id, &source,
                            )
                            .await,
                        )
                    },
                    move |body| match body {
                        Some(body) => {
                            Message::Email(EmailMessage::MessageLoadedFor(folder, id_resp, body))
                        }
                        None => Message::Noop,
                    },
                )
            }
            EmailEffect::FetchNetwork {
                folder,
                cache_empty,
            } => {
                let folder_for_fetch = folder.clone();
                Command::perform(
                    async move {
                        moonbeauty::libraries::backend::email::client::fetch_from_network(
                            &folder_for_fetch,
                        )
                        .await
                    },
                    move |res| match res {
                        Ok(envs) => {
                            Message::Email(EmailMessage::NetworkEnvelopesLoaded(folder, envs))
                        }
                        Err(e) if cache_empty => Message::Email(EmailMessage::Error(e)),
                        Err(_) => Message::Email(EmailMessage::SyncDone),
                    },
                )
            }
            EmailEffect::ScrollList(pos) => {
                let scroll_y = (pos as f32 * 64.0 - 180.0).max(0.0);
                iced::widget::operation::scroll_to(
                    iced::widget::Id::new("email_mail_list"),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: 0.0,
                        y: scroll_y,
                    },
                )
            }
            EmailEffect::OpenLink(url) => {
                let lower = url.trim().to_ascii_lowercase();
                if lower.starts_with("https://") || lower.starts_with("http://") {
                    moonbeauty::libraries::util::open_external(url.trim());
                }
                Command::none()
            }
            EmailEffect::OpenInBrowser => {
                if let Some(id) = &self.email.active_mail_id {
                    if moonbeauty::libraries::backend::email::client::is_safe_imap_uid(id) {
                        let source =
                            moonbeauty::libraries::backend::email::local_sort::source_folder_for(
                                id,
                                &self.email.active_folder,
                            )
                            .unwrap_or_else(|| self.email.active_folder.clone());
                        let cache_file =
                            moonbeauty::libraries::backend::email::client::message_cache_path(
                                &source, id,
                            );
                        if cache_file.exists() {
                            return Command::perform(
                                async move {
                                    moonbeauty::libraries::util::open_external(&cache_file);
                                },
                                |_| Message::Noop,
                            );
                        }
                    }
                }
                Command::none()
            }
            EmailEffect::SaveAttachment(name) => {
                if let Some(email) = &self.email.parsed_email {
                    if let Some((_, data)) = email.attachments.iter().find(|(n, _)| n == &name) {
                        // Sanitize: keep only the basename, strip leading dots.
                        let safe_name: String = std::path::Path::new(&name)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .map(|s| s.trim_start_matches('.').to_string())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "attachment".to_string());
                        let data = data.clone();
                        let configured_dir = self
                            .settings
                            .email
                            .attachment_download_dir
                            .trim()
                            .to_string();
                        return Command::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let home = crate::libraries::process::home_dir();
                                    let download_dir = if !configured_dir.is_empty() {
                                        std::path::PathBuf::from(configured_dir)
                                    } else {
                                        let fallback_dl = home.join("Downloads");
                                        match dirs::download_dir() {
                                            Some(d) => d,
                                            None if fallback_dl.exists() => fallback_dl,
                                            None => {
                                                let _ = std::fs::create_dir_all(&fallback_dl);
                                                fallback_dl
                                            }
                                        }
                                    };
                                    let _ = std::fs::create_dir_all(&download_dir);
                                    let out_path =
                                        moonbeauty::overlays::email::unique_download_path(
                                            &download_dir,
                                            &safe_name,
                                        );
                                    moonbeauty::dbg_log!("[attach] saving to {:?}", out_path);
                                    if moonbeauty::libraries::process::private_write_new(
                                        &out_path, &data,
                                    )
                                    .is_ok()
                                    {
                                        if moonbeauty::overlays::email::is_safe_to_auto_open(
                                            &out_path,
                                        ) {
                                            moonbeauty::libraries::util::notify(
                                                "Email",
                                                "Attachment Saved",
                                                &format!("Saved to {}", out_path.display()),
                                            );
                                            moonbeauty::libraries::util::open_external(&out_path);
                                        } else {
                                            moonbeauty::libraries::util::notify(
                                                "Email",
                                                "Attachment Saved",
                                                &format!(
                                                    "Saved (not auto-opened for safety) → {}",
                                                    out_path.display()
                                                ),
                                            );
                                        }
                                    } else {
                                        moonbeauty::libraries::util::notify(
                                            "Email",
                                            "Save Failed",
                                            &format!("Could not write to {}", out_path.display()),
                                        );
                                    }
                                })
                                .await
                                .ok();
                            },
                            |_| Message::Noop,
                        );
                    }
                }
                Command::none()
            }
            EmailEffect::ToggleStar { id, source, star } => {
                let key_id = id.clone();
                Command::perform(
                    async move {
                        moonbeauty::libraries::backend::email::client::toggle_star(
                            &id, &source, star,
                        )
                        .await
                    },
                    move |res| match res {
                        Ok(_) => Message::Email(EmailMessage::SyncDone),
                        Err(e) => Message::Email(EmailMessage::ToggleStarFailed {
                            id: key_id,
                            star,
                            error: e,
                        }),
                    },
                )
            }
            EmailEffect::DeleteSelected { vis_pos } => {
                if let Some(mail) = self.email.envelopes.get(self.email.selected_index) {
                    let id = mail.id.clone();
                    let mail_clone = mail.clone();
                    let folder = self.email.active_folder.clone();
                    let source =
                        moonbeauty::libraries::backend::email::local_sort::source_folder_for(
                            &id, &folder,
                        )
                        .unwrap_or_else(|| folder.clone());

                    if folder == "Drafts" {
                        if let Err(e) =
                            moonbeauty::libraries::backend::email::client::delete_draft(&id)
                        {
                            self.email.imap_error = Some(e);
                            return Command::none();
                        }
                        self.email.envelopes =
                            moonbeauty::libraries::backend::email::client::load_drafts();
                        self.email.parsed_cache.clear();
                        let next_id = self.email.select_after_removal(Some(vis_pos));
                        let cmds = self.email_post_remove_commands(next_id);
                        return Command::batch(cmds);
                    }

                    let removed_index = self.email.selected_index;
                    // Tombstone before the request goes out: a poll that
                    // started earlier must not put the row back.
                    self.email.optimistic_delete(&folder, &id);
                    if source != folder {
                        self.email.optimistic_delete(&source, &id);
                    }
                    let next_id = self.email.select_after_removal(Some(vis_pos));
                    let mut cmds = self.email_post_remove_commands(next_id);

                    let is_trash = folder == "Trash" || source == "Trash";
                    let key_folder = folder.clone();
                    let key_source = source.clone();
                    let key_id = id.clone();
                    let finalize_folder = folder.clone();
                    let finalize_source = source.clone();
                    let finalize_id = id.clone();
                    let trash_env = if !is_trash {
                        Some(mail_clone.clone())
                    } else {
                        None
                    };
                    cmds.push(Command::perform(
                        async move {
                            let res = if is_trash {
                                moonbeauty::libraries::backend::email::client::delete_message(
                                    &id, &source,
                                )
                                .await
                            } else {
                                moonbeauty::libraries::backend::email::client::move_to_trash(
                                    &id, &source,
                                )
                                .await
                            };
                            if res.is_ok() {
                                finalize_email_removal(
                                    &finalize_folder,
                                    &finalize_source,
                                    &finalize_id,
                                    trash_env,
                                );
                            }
                            res
                        },
                        move |res| match res {
                            Ok(_) => Message::Email(EmailMessage::SyncDone),
                            Err(e) => Message::Email(EmailMessage::DeleteFailed {
                                folder: key_folder,
                                source: key_source,
                                id: key_id,
                                error: e,
                                restore: Some((removed_index, mail_clone)),
                            }),
                        },
                    ));
                    return Command::batch(cmds);
                }
                Command::none()
            }
            EmailEffect::CopyGmailFilter => {
                let folder = self.email.active_folder.clone();
                if let Some(filter_text) =
                    moonbeauty::libraries::backend::email::local_sort::gmail_filter_text_for(
                        &folder,
                    )
                {
                    return Command::perform(
                        async move {
                            if let Ok(mut child) = tokio::process::Command::new("wl-copy")
                                .stdin(std::process::Stdio::piped())
                                .spawn()
                            {
                                use tokio::io::AsyncWriteExt;
                                if let Some(mut stdin) = child.stdin.take() {
                                    let _ = stdin.write_all(filter_text.as_bytes()).await;
                                }
                                let _ = child.wait().await;
                            }
                            moonbeauty::libraries::util::notify(
                                "Email",
                                "Gmail Filter Copied",
                                "Paste into Gmail Settings → Filters → Create new filter",
                            );
                        },
                        |_| Message::Email(EmailMessage::SyncDone),
                    );
                } else {
                    moonbeauty::libraries::util::notify(
                        "Email",
                        "No filter available",
                        "Select a locally-sorted folder (like Steam (local)) first",
                    );
                }
                Command::none()
            }
            EmailEffect::MarkSpam { vis_pos } => {
                if let Some(mail) = self.email.envelopes.get(self.email.selected_index) {
                    let id = mail.id.clone();
                    let mail_clone = mail.clone();
                    let removed_index = self.email.selected_index;
                    let folder = self.email.active_folder.clone();
                    let source =
                        moonbeauty::libraries::backend::email::local_sort::source_folder_for(
                            &id, &folder,
                        )
                        .unwrap_or_else(|| folder.clone());
                    self.email.optimistic_delete(&folder, &id);
                    if source != folder {
                        self.email.optimistic_delete(&source, &id);
                    }
                    let next_id = self.email.select_after_removal(Some(vis_pos));
                    let mut cmds = self.email_post_remove_commands(next_id);
                    let key_folder = folder.clone();
                    let key_source = source.clone();
                    let key_id = id.clone();
                    let finalize_folder = folder.clone();
                    let finalize_source = source.clone();
                    let finalize_id = id.clone();
                    cmds.push(Command::perform(
                        async move {
                            let res = moonbeauty::libraries::backend::email::client::move_to_spam(
                                &id, &source,
                            )
                            .await;
                            if res.is_ok() {
                                finalize_email_removal(
                                    &finalize_folder,
                                    &finalize_source,
                                    &finalize_id,
                                    None,
                                );
                            }
                            res
                        },
                        move |res| match res {
                            Ok(_) => Message::Email(EmailMessage::SyncDone),
                            Err(e) => Message::Email(EmailMessage::DeleteFailed {
                                folder: key_folder,
                                source: key_source,
                                id: key_id,
                                error: e,
                                restore: Some((removed_index, mail_clone)),
                            }),
                        },
                    ));
                    return Command::batch(cmds);
                }
                Command::none()
            }
            EmailEffect::MarkNotSpam { vis_pos } => {
                if let Some(mail) = self.email.envelopes.get(self.email.selected_index) {
                    let id = mail.id.clone();
                    let mail_clone = mail.clone();
                    let removed_index = self.email.selected_index;
                    let folder = self.email.active_folder.clone();
                    self.email.optimistic_delete(&folder, &id);
                    let next_id = self.email.select_after_removal(Some(vis_pos));
                    let mut cmds = self.email_post_remove_commands(next_id);
                    let key_folder = folder.clone();
                    let key_id = id.clone();
                    cmds.push(Command::perform(
                        async move {
                            let res =
                                moonbeauty::libraries::backend::email::client::mark_not_spam(&id)
                                    .await;
                            if res.is_ok() {
                                finalize_email_removal(&folder, &folder, &id, None);
                            }
                            res
                        },
                        move |res| match res {
                            Ok(_) => Message::Email(EmailMessage::SyncDone),
                            Err(e) => Message::Email(EmailMessage::DeleteFailed {
                                folder: key_folder.clone(),
                                source: key_folder,
                                id: key_id,
                                error: e,
                                restore: Some((removed_index, mail_clone)),
                            }),
                        },
                    ));
                    return Command::batch(cmds);
                }
                Command::none()
            }
            EmailEffect::SendMail {
                to,
                subject,
                body,
                attachments,
                draft_id,
            } => {
                crate::dbg_log!(
                    "[send] sending to={:?} subject={:?} attachments={}",
                    to,
                    subject,
                    attachments.len()
                );
                Command::perform(
                    async move {
                        let mut attachment_data = Vec::new();
                        for path in &attachments {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .ok_or_else(|| {
                                    format!("invalid attachment path: {}", path.display())
                                })?;
                            let data = tokio::fs::read(path).await.map_err(|e| {
                                format!("cannot read attachment {}: {e}", path.display())
                            })?;
                            crate::dbg_log!("[attach] attached {} ({} bytes)", name, data.len());
                            attachment_data.push((name, data));
                        }
                        let res = moonbeauty::libraries::backend::email::client::send_message(
                            &to,
                            &subject,
                            &body,
                            attachment_data,
                        )
                        .await;
                        // Remove the edited draft only after the mail really left.
                        if res.is_ok() {
                            if let Some(id) = draft_id {
                                if let Err(e) =
                                    moonbeauty::libraries::backend::email::client::delete_draft(&id)
                                {
                                    eprintln!("[draft] delete failed for {}: {e}", id);
                                }
                            }
                        }
                        res
                    },
                    |res| {
                        Message::Email(EmailMessage::SendFinished {
                            ok: res.is_ok(),
                            error: res.err(),
                        })
                    },
                )
            }
            EmailEffect::AddAttachment => Command::perform(
                async {
                    let files = rfd::AsyncFileDialog::new()
                        .add_filter("All Files", &["*"])
                        .pick_files()
                        .await;
                    let paths = files
                        .map(|f| {
                            f.into_iter()
                                .map(|file| file.path().to_path_buf())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    crate::dbg_log!("[attach] rfd picked: {:?}", paths);
                    paths
                },
                |paths| Message::Email(EmailMessage::AttachmentsPicked(paths)),
            ),
            EmailEffect::SaveContact => {
                if let Some(mail) = self.email.envelopes.get(self.email.selected_index) {
                    let email = mail.sender_email.clone();
                    if !email.is_empty() {
                        let email_resp = email.clone();
                        return Command::perform(
                            async move {
                                moonbeauty::libraries::backend::email::client::save_contact(&email)
                                    .await
                            },
                            move |res| match res {
                                Ok(_) => Message::Email(EmailMessage::ContactSaved(email_resp)),
                                Err(e) => Message::Email(EmailMessage::Error(e)),
                            },
                        );
                    }
                }
                Command::none()
            }
            EmailEffect::SaveLogin => {
                let cfg = moonbeauty::libraries::backend::email::client::EmailConfig {
                    email: self.email.login_email.clone(),
                    password: Some(self.email.login_password.clone()),
                    password_cmd: None,
                    imap_host: self.email.login_imap.clone(),
                    imap_port: 993,
                    smtp_host: self.email.login_smtp.clone(),
                    smtp_port: 465,
                    sops_key: if self.email.login_sops_key.trim().is_empty() {
                        None
                    } else {
                        Some(self.email.login_sops_key.clone())
                    },
                };
                let use_sops = self.email.use_sops;
                Command::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            moonbeauty::libraries::backend::email::client::save_config(
                                &cfg, use_sops,
                            )
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("save task failed: {e}")))
                    },
                    |res| Message::Email(EmailMessage::LoginSaved(res)),
                )
            }
        }
    }

    pub(crate) fn handle_compose_tab_pressed(&mut self, shift: bool) -> Command<Message> {
        if self.email.is_composing {
            if !self.email.get_autocomplete_matches().is_empty() {
                self.email.update(EmailMessage::ConfirmAutocomplete);
                return Command::none();
            }
            // Iced 0.14 only has focus_next, so Shift+Tab will just go forward.
            let _ = shift;
            return iced::widget::operation::focus_next();
        }
        Command::none()
    }
}
