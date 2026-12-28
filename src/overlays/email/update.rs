//! The message handler: every email message changes this overlay's state and
//! returns the outside work the app layer must run.

use super::*;

impl EmailOverlay {
    /// Keep the parsed-message cache at five entries. The map keeps no order,
    /// so the entry that goes is whichever the iterator yields first; it is a
    /// bound on memory, not a use-tracking cache.
    fn cache_parsed(
        &mut self,
        cache_key: (String, String),
        mail: crate::libraries::backend::email::client::ParsedEmail,
    ) {
        if self.parsed_cache.len() >= 5 && !self.parsed_cache.contains_key(&cache_key) {
            // check-ok: any entry will do, this only bounds the map.
            if let Some(victim) = self.parsed_cache.keys().next().cloned() {
                self.parsed_cache.remove(&victim);
            }
        }
        self.parsed_cache.insert(cache_key, mail);
    }

    /// Applies the message to the overlay's own state and returns the external
    /// work (network, clipboard, file dialogs) the app layer must run.
    pub fn update(&mut self, message: EmailMessage) -> EmailEffect {
        match message {
            EmailMessage::SelectFolder(f) => self.select_folder(f),
            EmailMessage::SelectMail(id) => self.select_mail(id),
            EmailMessage::EnvelopesLoaded(folder, envs) => {
                if folder == "Drafts" {
                    // NEVER accept IMAP updates for Drafts.
                    if self.active_folder == "Drafts" {
                        return self.draft_mail_effect().unwrap_or(EmailEffect::None);
                    }
                    return EmailEffect::None;
                }
                // Stale load for a folder the user has already left.
                if folder != self.active_folder {
                    return EmailEffect::None;
                }
                let cache_empty = envs.is_empty();
                self.apply_envelopes(&folder, envs, false);
                if cache_empty {
                    // No cache for this folder: hold the spinner until the
                    // network list lands instead of flashing "No messages".
                    self.is_loading = true;
                }
                let mut effects = Vec::new();
                if let Some(effect) = self.draft_mail_effect() {
                    effects.push(effect);
                }
                effects.push(EmailEffect::FetchNetwork {
                    folder,
                    cache_empty,
                });
                EmailEffect::Batch(effects)
            }
            EmailMessage::NetworkEnvelopesLoaded(folder, envs) => {
                if folder == "Drafts" || folder != self.active_folder {
                    return EmailEffect::None;
                }
                self.apply_envelopes(&folder, envs, true);
                if folder != "Unread" {
                    crate::libraries::backend::email::client::save_index(&folder, &self.envelopes);
                }
                self.draft_mail_effect().unwrap_or(EmailEffect::None)
            }
            EmailMessage::FoldersLoaded(raw) => {
                let aliases = crate::libraries::backend::email::client::DEFAULT_FOLDERS;
                let mut merged: Vec<String> = aliases.iter().map(|s| s.to_string()).collect();
                let mut user_folders: Vec<String> = raw
                    .into_iter()
                    .filter(|f| {
                        !f.is_empty()
                            && f != "INBOX"
                            && !f.starts_with("[Gmail]")
                            && !aliases.contains(&f.as_str())
                    })
                    .collect();
                user_folders.sort();
                user_folders.dedup();
                merged.extend(user_folders.clone());
                if let Some(idx) = merged.iter().position(|f| f == &self.active_folder) {
                    self.active_folder_idx = idx;
                } else {
                    self.active_folder = "INBOX".into();
                    self.active_folder_idx = 0;
                }
                crate::libraries::backend::email::client::save_folders_cache(&user_folders);
                self.folders = merged;
                EmailEffect::None
            }
            EmailMessage::MessageLoadedFor(folder, id, b) => {
                let total_att_bytes: usize = b.attachments.iter().map(|(_, d)| d.len()).sum();
                // Never cache a fetch error. A later open must try again
                // instead of showing the old error for the rest of the session.
                let is_fetch_error = b.text.starts_with("Failed to fetch message:");
                if !is_fetch_error && total_att_bytes <= 1024 * 1024 {
                    self.cache_parsed((folder.clone(), id.clone()), b.clone());
                }
                if self.active_folder == folder
                    && self.active_mail_id.as_deref() == Some(id.as_str())
                {
                    self.parsed_email = Some(b);
                }
                EmailEffect::None
            }
            EmailMessage::MessageLoaded(b) => {
                let trimmed = b.text.trim_start();
                let is_synthetic = trimmed.starts_with('✓') || trimmed.starts_with('✗');
                let total_att_bytes: usize = b.attachments.iter().map(|(_, d)| d.len()).sum();
                if !is_synthetic && total_att_bytes <= 1024 * 1024 {
                    if let Some(id) = self.active_mail_id.clone() {
                        self.cache_parsed((self.active_folder.clone(), id), b.clone());
                    }
                }
                self.parsed_email = Some(b);
                EmailEffect::None
            }
            EmailMessage::Error(e) => {
                self.imap_error = Some(e);
                self.is_loading = false;
                EmailEffect::None
            }
            EmailMessage::DeleteFailed {
                folder,
                source,
                id,
                error,
                restore,
            } => {
                self.pending_deletes
                    .remove(&envelope_tombstone_key(&folder, &id));
                if source != folder {
                    self.pending_deletes
                        .remove(&envelope_tombstone_key(&source, &id));
                }
                if let Some((index, env)) = restore {
                    if folder == self.active_folder
                        && !self.envelopes.iter().any(|e| e.id == env.id)
                    {
                        let old_len = self.envelopes.len();
                        let at = index.min(old_len);
                        self.envelopes.insert(at, env);
                        if old_len > 0 && at <= self.selected_index {
                            self.selected_index =
                                (self.selected_index + 1).min(self.envelopes.len() - 1);
                        }
                    }
                }
                self.imap_error = Some(error);
                self.is_loading = false;
                EmailEffect::None
            }
            EmailMessage::SyncDone => EmailEffect::None,
            EmailMessage::SetLoading => {
                self.is_loading = true;
                self.imap_error = None;
                self.envelopes.clear();
                self.parsed_email = None;
                EmailEffect::None
            }
            EmailMessage::OpenComposer => {
                self.fullscreen_read = false;
                self.reply_from_fullview = false;
                self.is_composing = true;
                self.active_mail_id = None;
                self.editing_draft_id = None;
                self.compose_attachments.clear();
                EmailEffect::FocusCompose
            }
            EmailMessage::ToChanged(t) => {
                self.compose_to = t;
                self.selected_autocomplete_idx = Some(0);
                EmailEffect::None
            }
            EmailMessage::SubjectChanged(s) => {
                self.compose_subject = s;
                EmailEffect::None
            }
            EmailMessage::BodyChanged(b) => {
                self.compose_body.perform(b);
                EmailEffect::None
            }
            EmailMessage::ManualAttachChanged(v) => {
                self.compose_manual_attach = v;
                EmailEffect::None
            }
            EmailMessage::SubmitManualAttach => {
                let path = std::path::PathBuf::from(self.compose_manual_attach.trim());
                if path.exists() {
                    self.compose_attachments.push(path);
                    self.compose_manual_attach.clear();
                }
                EmailEffect::None
            }
            EmailMessage::SelectContact(c) => {
                self.compose_to = c;
                self.selected_autocomplete_idx = None;
                EmailEffect::None
            }
            EmailMessage::ConfirmAutocomplete => {
                let matches = self.get_autocomplete_matches();
                if let Some(idx) = self.selected_autocomplete_idx {
                    if let Some(contact) = matches.get(idx) {
                        self.compose_to = contact.clone();
                        self.selected_autocomplete_idx = None;
                    }
                }
                EmailEffect::None
            }
            EmailMessage::AttachmentsPicked(paths) => {
                for p in paths {
                    self.compose_attachments.push(p);
                }
                EmailEffect::None
            }
            EmailMessage::RemoveAttachment(i) => {
                if i < self.compose_attachments.len() {
                    self.compose_attachments.remove(i);
                }
                EmailEffect::None
            }
            EmailMessage::SendMail => {
                let effect = EmailEffect::SendMail {
                    to: self.compose_to.clone(),
                    subject: self.compose_subject.clone(),
                    body: self.compose_body.text().to_string(),
                    attachments: self.compose_attachments.clone(),
                    draft_id: self.editing_draft_id.take(),
                };
                self.is_composing = false;
                self.compose_body = iced::widget::text_editor::Content::new();
                self.active_compose_field = 0;
                self.compose_to.clear();
                self.compose_subject.clear();
                self.compose_attachments.clear();
                self.reply_from_fullview = false;
                effect
            }
            EmailMessage::SendFinished { ok, error } => {
                let text = if ok {
                    if self.active_folder == "Drafts" {
                        self.envelopes = crate::libraries::backend::email::client::load_drafts();
                        if self.selected_index >= self.envelopes.len() && !self.envelopes.is_empty()
                        {
                            self.selected_index = self.envelopes.len() - 1;
                        }
                        self.active_mail_id = None;
                        self.parsed_cache.clear();
                    }
                    "✓ Message sent.".to_string()
                } else {
                    format!("✗ Send failed: {}", error.unwrap_or_default())
                };
                self.parsed_email = Some(crate::libraries::backend::email::client::ParsedEmail {
                    text,
                    images: Vec::new(),
                    attachments: Vec::new(),
                    links: Vec::new(),
                });
                EmailEffect::None
            }
            EmailMessage::LoginSaved(res) => match res {
                Ok(()) => {
                    self.is_logging_in = false;
                    self.login_error = None;
                    EmailEffect::LoadFolder(self.active_folder.clone())
                }
                Err(e) => {
                    self.login_error = Some(e);
                    EmailEffect::None
                }
            },
            EmailMessage::OpenLogin => {
                let cfg = crate::libraries::backend::email::client::load_config();
                self.login_email = cfg.email;
                self.login_password = cfg.password.unwrap_or_default();
                self.login_imap = cfg.imap_host;
                self.login_smtp = cfg.smtp_host;
                self.login_sops_key = cfg.sops_key.unwrap_or_default();
                self.is_logging_in = true;
                EmailEffect::None
            }
            EmailMessage::DismissLogin => {
                self.is_logging_in = false;
                EmailEffect::None
            }
            EmailMessage::LoginEmailChanged(v) => {
                self.login_email = v;
                let domain = self
                    .login_email
                    .split('@')
                    .nth(1)
                    .unwrap_or("")
                    .to_lowercase();
                if domain == "gmail.com" || domain == "googlemail.com" {
                    self.login_imap = "imap.gmail.com".into();
                    self.login_smtp = "smtp.gmail.com".into();
                }
                EmailEffect::None
            }
            EmailMessage::LoginPasswordChanged(v) => {
                self.login_password = v;
                EmailEffect::None
            }
            EmailMessage::LoginImapChanged(v) => {
                self.login_imap = v;
                EmailEffect::None
            }
            EmailMessage::LoginSmtpChanged(v) => {
                self.login_smtp = v;
                EmailEffect::None
            }
            EmailMessage::ToggleSops(v) => {
                self.use_sops = v;
                EmailEffect::None
            }
            EmailMessage::LoginSopsKeyChanged(v) => {
                self.login_sops_key = v;
                EmailEffect::None
            }
            EmailMessage::Dismiss => {
                if self.is_searching {
                    return self.close_search();
                }
                if self.fullscreen_read {
                    self.fullscreen_read = false;
                    return EmailEffect::None;
                }
                if self.is_composing {
                    if !self.cancel_compose() {
                        return EmailEffect::None;
                    }
                    if self.active_folder == "Drafts" {
                        return self.select_mail_effect().unwrap_or(EmailEffect::None);
                    }
                    return EmailEffect::None;
                }
                EmailEffect::CloseOrExit
            }
            EmailMessage::ToggleFullscreen => {
                if self.parsed_email.is_some() {
                    self.fullscreen_read = !self.fullscreen_read;
                }
                EmailEffect::None
            }
            EmailMessage::ExitFullscreen => {
                self.fullscreen_read = false;
                EmailEffect::None
            }
            EmailMessage::GetAppPassword => EmailEffect::None,
            EmailMessage::ToggleAdvancedServers => {
                self.show_advanced_servers = !self.show_advanced_servers;
                EmailEffect::None
            }
            EmailMessage::StartAddFolder => {
                self.is_adding_folder = true;
                self.new_folder_name.clear();
                EmailEffect::None
            }
            EmailMessage::AddFolderChanged(v) => {
                self.new_folder_name = v;
                EmailEffect::None
            }
            EmailMessage::SubmitAddFolder => {
                let name = self.new_folder_name.trim().to_string();
                if !name.is_empty() && !self.folders.contains(&name) {
                    self.folders.push(name);
                    let aliases = crate::libraries::backend::email::client::DEFAULT_FOLDERS;
                    let user_folders: Vec<String> = self
                        .folders
                        .iter()
                        .filter(|f| !aliases.contains(&f.as_str()))
                        .cloned()
                        .collect();
                    crate::libraries::backend::email::client::save_folders_cache(&user_folders);
                }
                self.is_adding_folder = false;
                EmailEffect::None
            }
            EmailMessage::RemoveFolder(f) => {
                if !crate::libraries::backend::email::client::DEFAULT_FOLDERS.contains(&f.as_str())
                {
                    self.folders.retain(|x| x != &f);
                    if self.active_folder == f {
                        self.active_folder = "INBOX".into();
                        self.active_folder_idx = 0;
                        self.selected_index = 0;
                    }
                }
                EmailEffect::None
            }
            EmailMessage::OpenInBrowser => EmailEffect::OpenInBrowser,
            EmailMessage::SaveAttachment(name) => EmailEffect::SaveAttachment(name),
            EmailMessage::OpenLink(url) => EmailEffect::OpenLink(url),
            EmailMessage::CopyGmailFilter => EmailEffect::CopyGmailFilter,
            EmailMessage::SaveLogin => EmailEffect::SaveLogin,
            EmailMessage::AddAttachment => EmailEffect::AddAttachment,
            EmailMessage::OpenSearch => {
                if self.is_composing || self.is_logging_in || self.is_adding_folder {
                    return EmailEffect::None;
                }
                self.is_searching = true;
                EmailEffect::FocusSearch
            }
            EmailMessage::SearchChanged(q) => {
                self.search_query = q;
                let visible: Vec<usize> = self
                    .visible_envelopes()
                    .into_iter()
                    .map(|(i, _)| i)
                    .collect();
                let Some(&first_idx) = visible.first() else {
                    self.active_mail_id = None;
                    self.parsed_email = None;
                    return EmailEffect::None;
                };
                let mut effects = Vec::new();
                if !visible.contains(&self.selected_index) {
                    self.selected_index = first_idx;
                    if let Some(effect) = self.select_mail_effect() {
                        effects.push(effect);
                    }
                }
                let vis_pos = visible
                    .iter()
                    .position(|&i| i == self.selected_index)
                    .unwrap_or(0);
                effects.push(EmailEffect::ScrollList(vis_pos));
                EmailEffect::Batch(effects)
            }
            EmailMessage::CloseSearch => self.close_search(),
            EmailMessage::SelectMailNext | EmailMessage::SelectMailPrev => {
                if self.is_composing || self.is_logging_in || self.is_adding_folder {
                    return EmailEffect::None;
                }
                let visible: Vec<usize> = self
                    .visible_envelopes()
                    .into_iter()
                    .map(|(i, _)| i)
                    .collect();
                if let Some(first) = visible.first().copied() {
                    self.selected_index =
                        match visible.iter().position(|&i| i == self.selected_index) {
                            Some(pos) if matches!(message, EmailMessage::SelectMailNext) => {
                                visible[(pos + 1).min(visible.len() - 1)]
                            }
                            Some(pos) => visible[pos.saturating_sub(1)],
                            None => first,
                        };
                }
                let mut effects = Vec::new();
                if let Some(effect) = self.select_mail_effect() {
                    effects.push(effect);
                }
                let vis_pos = visible
                    .iter()
                    .position(|&i| i == self.selected_index)
                    .unwrap_or(0);
                effects.push(EmailEffect::ScrollList(vis_pos));
                EmailEffect::Batch(effects)
            }
            EmailMessage::SelectFolderNext | EmailMessage::SelectFolderPrev => {
                if self.is_composing
                    || self.is_logging_in
                    || self.is_adding_folder
                    || self.folders.is_empty()
                {
                    return EmailEffect::None;
                }
                let next_idx = if matches!(message, EmailMessage::SelectFolderNext) {
                    (self.active_folder_idx + 1) % self.folders.len()
                } else if self.active_folder_idx == 0 {
                    self.folders.len() - 1
                } else {
                    self.active_folder_idx - 1
                };
                let folder = self.folders[next_idx].clone();
                self.select_folder(folder)
            }
            EmailMessage::OpenSelected => {
                if self.is_composing || self.is_logging_in || self.is_adding_folder {
                    return EmailEffect::None;
                }
                if self.visible_pos().is_none() {
                    return EmailEffect::None;
                }
                if self.fullscreen_read {
                    return self.reply_selected();
                }
                if let Some(mail) = self.envelopes.get(self.selected_index).cloned() {
                    if mail.id.starts_with("draft_") || self.active_folder == "Drafts" {
                        return self.edit_draft(mail.id);
                    }
                    let already_loaded = self.active_mail_id.as_deref() == Some(mail.id.as_str())
                        && self.parsed_email.is_some();
                    if already_loaded {
                        self.fullscreen_read = true;
                        return EmailEffect::None;
                    }
                    return self.select_mail(mail.id);
                }
                EmailEffect::None
            }
            EmailMessage::ReplySelected => self.reply_selected(),
            EmailMessage::EditDraft(id) => self.edit_draft(id),
            EmailMessage::ToggleStarFailed { id, star, error } => {
                if let Some(mail) = self.envelopes.iter_mut().find(|m| m.id == id) {
                    if mail.is_starred == star {
                        mail.is_starred = !star;
                    }
                }
                self.imap_error = Some(error);
                self.is_loading = false;
                EmailEffect::None
            }
            EmailMessage::ToggleStar => {
                if self.visible_pos().is_none() {
                    return EmailEffect::None;
                }
                if let Some(mail) = self.envelopes.get_mut(self.selected_index) {
                    let id = mail.id.clone();
                    let star = !mail.is_starred;
                    mail.is_starred = star;
                    let folder = self.active_folder.clone();
                    let source = crate::libraries::backend::email::local_sort::source_folder_for(
                        &id, &folder,
                    )
                    .unwrap_or_else(|| folder.clone());
                    return EmailEffect::ToggleStar { id, source, star };
                }
                EmailEffect::None
            }
            EmailMessage::DeleteSelected => {
                if self.is_composing || self.is_logging_in || self.is_adding_folder {
                    return EmailEffect::None;
                }
                let Some(vis_pos) = self.visible_pos() else {
                    return EmailEffect::None;
                };
                let Some(mail) = self.envelopes.get(self.selected_index) else {
                    return EmailEffect::None;
                };
                if mail.is_starred {
                    self.imap_error =
                        Some("Cannot delete a starred email. Unstar it first.".into());
                    return EmailEffect::None;
                }
                EmailEffect::DeleteSelected { vis_pos }
            }
            EmailMessage::SaveContact => {
                if let Some(mail) = self.envelopes.get(self.selected_index) {
                    let email = mail.sender_email.clone();
                    if !email.is_empty() {
                        if self.contacts.iter().any(|c| c.eq_ignore_ascii_case(&email)) {
                            self.status_notice =
                                Some(format!("✓ Contact already saved: {}", email));
                            return EmailEffect::None;
                        }
                        return EmailEffect::SaveContact;
                    }
                }
                EmailEffect::None
            }
            EmailMessage::ContactSaved(email) => {
                if !email.is_empty()
                    && !self.contacts.iter().any(|c| c.eq_ignore_ascii_case(&email))
                {
                    self.contacts.push(email.clone());
                }
                self.status_notice = Some(format!("✓ Saved contact: {}", email));
                EmailEffect::None
            }
            EmailMessage::MarkSpam => match self.visible_pos() {
                Some(vis_pos) => EmailEffect::MarkSpam { vis_pos },
                None => EmailEffect::None,
            },
            EmailMessage::MarkNotSpam => match self.visible_pos() {
                Some(vis_pos) => EmailEffect::MarkNotSpam { vis_pos },
                None => EmailEffect::None,
            },
        }
    }
}
