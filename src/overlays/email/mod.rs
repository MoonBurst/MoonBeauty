use iced::widget::{button, checkbox, column, container, row, scrollable, text, text_input, Stack};
use iced::{Color, Element, Length};
use std::collections::HashMap;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{hex_insets, themed_hex_card, ShapeBox, ShapeType};
use crate::libraries::style::{
    bordered_box, close_button, flat_btn, inset_top_bottom, opt_btn, solid_btn, TextExt,
};

pub const COMPOSE_TO_ID: &str = "compose_to";
pub const COMPOSE_SUBJ_ID: &str = "compose_subj";
pub const COMPOSE_BODY_ID: &str = "compose_body";
pub const EMAIL_SEARCH_ID: &str = "email_search";

/// Reject auto-opening attachments whose extension could yield code execution on double-click.
pub fn is_safe_to_auto_open(path: &std::path::Path) -> bool {
    // Default-deny allowlist: only known-safe media/doc formats auto-open.
    const ALLOW_EXT: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "svg", "pdf", "txt", "md", "csv", "mp3", "mp4", "ogg",
        "webm", "flac",
    ];
    match path.extension().and_then(|s| s.to_str()) {
        Some(ext) => ALLOW_EXT.iter().any(|a| ext.eq_ignore_ascii_case(a)),
        None => false,
    }
}

fn envelope_tombstone_key(folder: &str, id: &str) -> String {
    format!("{}|{}", folder, id)
}

/// Case-insensitive substring test that avoids allocating a lowercased copy
/// for ASCII text — the common case for subjects, senders and addresses.
/// `needle` must already be lowercase.
fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        haystack
            .as_bytes()
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
    } else {
        haystack.to_lowercase().contains(needle)
    }
}

#[derive(Debug, Clone)]
pub enum EmailMessage {
    SelectFolder(String),
    SelectMail(String),
    EnvelopesLoaded(
        String,
        Vec<crate::libraries::backend::email::client::NativeEnvelope>,
    ),
    NetworkEnvelopesLoaded(
        String,
        Vec<crate::libraries::backend::email::client::NativeEnvelope>,
    ),
    FoldersLoaded(Vec<String>),
    SyncDone,
    MessageLoaded(crate::libraries::backend::email::client::ParsedEmail),
    MessageLoadedFor(
        String,
        String,
        crate::libraries::backend::email::client::ParsedEmail,
    ),
    Error(String),
    /// A delete/move-out failed after the row was already hidden. Carries the
    /// tombstone bookkeeping so the row is not hidden for the rest of the
    /// session.
    DeleteFailed {
        folder: String,
        source: String,
        id: String,
        error: String,
    },
    SetLoading,
    OpenComposer,
    ToChanged(String),
    SubjectChanged(String),
    BodyChanged(iced::widget::text_editor::Action),
    AttachmentsPicked(Vec<std::path::PathBuf>),
    SendMail,
    AddAttachment,
    ManualAttachChanged(String),
    SubmitManualAttach,
    SelectContact(String),
    SelectAutocompleteNext,
    SelectAutocompletePrev,
    ConfirmAutocomplete,
    AttachmentPicked(std::path::PathBuf),
    RemoveAttachment(usize),
    CancelCompose,
    OpenLogin,
    DismissLogin,
    LoginEmailChanged(String),
    LoginPasswordChanged(String),
    LoginImapChanged(String),
    LoginSmtpChanged(String),
    ToggleSops(bool),
    LoginSopsKeyChanged(String),
    SaveLogin,
    Dismiss,
    GetAppPassword,
    SelectMailNext,
    SelectMailPrev,
    SelectFolderNext,
    SelectFolderPrev,
    OpenSelected,
    ReplySelected,
    EditDraft(String),
    OpenSearch,
    SearchChanged(String),
    CloseSearch,
    OpenLink(String),
    ToggleStar,
    DeleteSelected,
    SaveContact,
    ContactSaved(String),
    DraftSaved,
    FocusNextPane,
    FocusPrevPane,
    OpenInBrowser,
    ToggleAdvancedServers,
    StartAddFolder,
    AddFolderChanged(String),
    SubmitAddFolder,
    RemoveFolder(String),
    SaveAttachment(String),
    CopyGmailFilter,
    MarkSpam,
    MarkNotSpam,
    /// Enter on a loaded email, or the Full View button, enters fullscreen
    /// read. Enter again or Escape exits.
    ToggleFullscreen,
    /// Back button in fullscreen header. Same effect as Escape.
    ExitFullscreen,
}

/// External work an `EmailMessage` asks for after the overlay has applied it to
/// its own state. The app layer executes these; the message itself is matched
/// only once, inside `EmailOverlay::update`.
#[derive(Debug, Clone)]
pub enum EmailEffect {
    None,
    Batch(Vec<EmailEffect>),
    CloseOrExit,
    LoadFolder(String),
    LoadMail {
        folder: String,
        id: String,
    },
    FetchNetwork {
        folder: String,
        cache_empty: bool,
    },
    /// Scroll the mail list so row `pos` (visible-list position) is in view.
    ScrollList(usize),
    FocusSearch,
    FocusCompose,
    OpenLink(String),
    OpenInBrowser,
    SaveAttachment(String),
    ToggleStar {
        id: String,
        source: String,
        star: bool,
    },
    DeleteSelected {
        vis_pos: usize,
    },
    MarkSpam {
        vis_pos: usize,
    },
    MarkNotSpam {
        vis_pos: usize,
    },
    SendMail {
        to: String,
        subject: String,
        body: String,
        attachments: Vec<std::path::PathBuf>,
    },
    AddAttachment,
    SaveContact,
    CopyGmailFilter,
    SaveLogin,
}

pub struct EmailOverlay {
    pub folders: Vec<String>,
    pub active_folder: String,
    pub active_folder_idx: usize,
    pub envelopes: Vec<crate::libraries::backend::email::client::NativeEnvelope>,
    pub active_mail_id: Option<String>,
    pub selected_index: usize,
    pub focus_pane: usize,
    pub parsed_email: Option<crate::libraries::backend::email::client::ParsedEmail>,
    pub is_composing: bool,
    pub compose_to: String,
    pub compose_subject: String,
    pub compose_body: iced::widget::text_editor::Content,
    pub active_compose_field: usize,
    pub compose_attachments: Vec<std::path::PathBuf>,
    pub compose_manual_attach: String,
    pub contacts: Vec<String>,
    pub selected_autocomplete_idx: Option<usize>,
    pub is_loading: bool,
    pub imap_error: Option<String>,
    pub is_logging_in: bool,
    pub show_advanced_servers: bool,
    pub login_email: String,
    pub login_password: String,
    pub login_imap: String,
    pub login_smtp: String,
    pub use_sops: bool,
    pub login_sops_key: String,
    pub login_error: Option<String>,
    pub is_adding_folder: bool,
    pub new_folder_name: String,
    /// When true and a message is loaded, render it fullscreen with a
    /// back button instead of the 3-pane layout. Enter toggles.
    pub fullscreen_read: bool,
    /// When true, compose was entered from fullview's Enter-reply
    /// action. Cancel restores fullview; send stays 3-pane.
    pub reply_from_fullview: bool,
    pub editing_draft_id: Option<String>,
    pub is_searching: bool,
    pub search_query: String,
    pub status_notice: Option<String>,
    /// In-memory parsed-email cache keyed by message id. Populated on
    /// every successful load; cleared on folder switch. Eliminates the
    /// Some->None->Some flicker when re-viewing an already-seen email.
    pub parsed_cache: HashMap<String, crate::libraries::backend::email::client::ParsedEmail>,
    /// Tombstones for in-flight deletes, keyed `"<folder>|<id>"`. An
    /// optimistic delete inserts here so a poll that predates the IMAP ack
    /// can't resurrect the row. Pruned when a response omits the item.
    pub pending_deletes: std::collections::HashSet<String>,
}

impl Default for EmailOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl EmailOverlay {
    /// Cheap constructor — skips config/contacts load. Used when the
    /// email overlay is not the target (spawning for another overlay).
    pub fn empty() -> Self {
        let mut folders: Vec<String> = vec!["INBOX".into()];
        for f in crate::libraries::backend::email::client::load_folders_cache() {
            if !f.is_empty() && !folders.contains(&f) {
                folders.push(f);
            }
        }
        Self {
            folders,
            active_folder: "INBOX".into(),
            active_folder_idx: 0,
            envelopes: Vec::new(),
            active_mail_id: None,
            selected_index: 0,
            focus_pane: 0,
            parsed_email: None,
            is_composing: false,
            compose_to: String::new(),
            compose_subject: String::new(),
            compose_body: iced::widget::text_editor::Content::new(),
            active_compose_field: 0,
            compose_attachments: Vec::new(),
            compose_manual_attach: String::new(),
            contacts: Vec::new(),
            selected_autocomplete_idx: None,
            is_loading: false,
            imap_error: None,
            is_logging_in: false,
            show_advanced_servers: false,
            login_email: String::new(),
            login_password: String::new(),
            login_imap: "imap.gmail.com".into(),
            login_smtp: "smtp.gmail.com".into(),
            use_sops: false,
            login_sops_key: String::new(),
            login_error: None,
            is_adding_folder: false,
            new_folder_name: String::new(),
            fullscreen_read: false,
            reply_from_fullview: false,
            editing_draft_id: None,
            is_searching: false,
            search_query: String::new(),
            status_notice: None,
            parsed_cache: HashMap::new(),
            pending_deletes: std::collections::HashSet::new(),
        }
    }

    pub fn new() -> Self {
        let is_logging_in = !crate::libraries::backend::email::client::config_exists();
        let mut folders: Vec<String> = crate::libraries::backend::email::client::DEFAULT_FOLDERS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        for f in crate::libraries::backend::email::client::load_folders_cache() {
            if !f.is_empty() && !folders.contains(&f) {
                folders.push(f);
            }
        }
        Self {
            folders,
            active_folder: "INBOX".into(),
            active_folder_idx: 0,
            envelopes: Vec::new(),
            active_mail_id: None,
            selected_index: 0,
            focus_pane: 0,
            parsed_email: None,
            is_composing: false,
            compose_to: String::new(),
            compose_subject: String::new(),
            compose_body: iced::widget::text_editor::Content::new(),
            active_compose_field: 0,
            compose_attachments: Vec::new(),
            compose_manual_attach: String::new(),
            contacts: crate::libraries::backend::email::client::load_contacts(),
            selected_autocomplete_idx: None,
            is_loading: false,
            imap_error: None,
            is_logging_in,
            show_advanced_servers: false,
            login_email: String::new(),
            login_password: String::new(),
            login_imap: "imap.gmail.com".into(),
            login_smtp: "smtp.gmail.com".into(),
            use_sops: false,
            login_sops_key: String::new(),
            login_error: None,
            is_adding_folder: false,
            new_folder_name: String::new(),
            fullscreen_read: false,
            reply_from_fullview: false,
            editing_draft_id: None,
            is_searching: false,
            search_query: String::new(),
            status_notice: None,
            parsed_cache: HashMap::new(),
            pending_deletes: std::collections::HashSet::new(),
        }
    }

    pub fn visible_envelopes(
        &self,
    ) -> Vec<(
        usize,
        &crate::libraries::backend::email::client::NativeEnvelope,
    )> {
        let q = self.search_query.trim().to_lowercase();
        self.envelopes
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                if q.is_empty() {
                    return true;
                }
                if contains_ignore_case(&m.subject, &q)
                    || contains_ignore_case(&m.sender, &q)
                    || contains_ignore_case(&m.sender_email, &q)
                {
                    return true;
                }
                let cache_key = format!("{}|{}", self.active_folder, m.id);
                self.parsed_cache
                    .get(&cache_key)
                    .is_some_and(|p| contains_ignore_case(&p.text, &q))
            })
            .collect()
    }

    /// Called by the delete path before issuing the IMAP move/delete: hide
    /// the row immediately and tombstone it so a poll that started before the
    /// server ack can't put it back.
    pub fn optimistic_delete(&mut self, folder: &str, id: &str) {
        self.pending_deletes
            .insert(envelope_tombstone_key(folder, id));
        if folder == self.active_folder {
            self.envelopes.retain(|m| m.id != id);
        }
    }

    /// Apply a fetched envelope list. `from_network` distinguishes server
    /// truth from a cached list: only the server can confirm that a delete
    /// landed, so a cache load must never prune a tombstone.
    fn apply_envelopes(
        &mut self,
        folder: &str,
        envs: Vec<crate::libraries::backend::email::client::NativeEnvelope>,
        from_network: bool,
    ) {
        // Drop stale responses for a folder the user has since left.
        // Without this a slow INBOX fetch can overwrite the Drafts
        // list (and re-show a mail the user just deleted).
        if folder != self.active_folder {
            return;
        }

        if from_network {
            // Prune tombstones the server no longer reports (ack landed).
            let prefix = format!("{}|", folder);
            let present: std::collections::HashSet<String> = envs
                .iter()
                .map(|m| envelope_tombstone_key(folder, &m.id))
                .collect();
            self.pending_deletes.retain(|k| {
                if !k.starts_with(&prefix) {
                    return true;
                }
                present.contains(k)
            });
        }

        // Hide rows whose delete is still in flight.
        let tombstones = self.pending_deletes.clone();
        self.envelopes = envs
            .into_iter()
            .filter(|m| !tombstones.contains(&envelope_tombstone_key(folder, &m.id)))
            .collect();

        if self.selected_index >= self.envelopes.len() {
            self.selected_index = self.envelopes.len().saturating_sub(1);
        }
        let active_gone = self
            .active_mail_id
            .as_ref()
            .is_some_and(|id| !self.envelopes.iter().any(|m| &m.id == id));
        if active_gone {
            self.active_mail_id = None;
            self.parsed_email = None;
        }

        self.is_loading = false;
        self.imap_error = None;
    }

    pub fn select_after_removal(&mut self, vis_pos: Option<usize>) -> Option<String> {
        self.parsed_email = None;
        self.active_mail_id = None;
        self.fullscreen_read = false;
        let vis_after: Vec<usize> = self
            .visible_envelopes()
            .into_iter()
            .map(|(i, _)| i)
            .collect();
        if vis_after.is_empty() {
            self.selected_index = 0;
            None
        } else {
            let target_pos = vis_pos.map(|p| p.min(vis_after.len() - 1)).unwrap_or(0);
            self.selected_index = vis_after[target_pos];
            self.envelopes
                .get(self.selected_index)
                .map(|m| m.id.clone())
        }
    }

    pub fn get_autocomplete_matches(&self) -> Vec<String> {
        if self.compose_to.is_empty() {
            return Vec::new();
        }
        let q = self.compose_to.to_lowercase();
        self.contacts
            .iter()
            .filter(|c| c.to_lowercase().contains(&q) && c.to_lowercase() != q)
            .take(5)
            .cloned()
            .collect()
    }

    fn select_folder(&mut self, f: String) -> EmailEffect {
        if let Some(idx) = self.folders.iter().position(|x| x == &f) {
            self.active_folder_idx = idx;
        }
        self.active_folder = f.clone();
        self.selected_index = 0;
        self.active_mail_id = None;
        self.parsed_email = None;
        self.envelopes.clear();
        self.parsed_cache.clear();
        self.editing_draft_id = None;
        self.status_notice = None;

        if f == "Drafts" {
            self.is_loading = false;
            self.envelopes = crate::libraries::backend::email::client::load_drafts();
            return self.draft_mail_effect().unwrap_or(EmailEffect::None);
        }
        self.is_loading = true;
        EmailEffect::LoadFolder(f)
    }

    fn close_search(&mut self) -> EmailEffect {
        self.is_searching = false;
        self.search_query.clear();
        let mut effects = Vec::new();
        if self.active_mail_id.is_none() {
            if let Some(effect) = self.select_mail_effect() {
                effects.push(effect);
            }
        }
        effects.push(EmailEffect::ScrollList(self.selected_index));
        EmailEffect::Batch(effects)
    }

    /// Applies the same state transition as `SelectMail` and asks the app to
    /// fetch the body.
    fn select_mail(&mut self, id: String) -> EmailEffect {
        self.fullscreen_read = false;
        self.status_notice = None;
        if let Some(idx) = self.envelopes.iter().position(|m| m.id == id) {
            self.selected_index = idx;
        }
        let same_and_loaded =
            self.active_mail_id.as_deref() == Some(id.as_str()) && self.parsed_email.is_some();
        if same_and_loaded {
            return EmailEffect::None;
        }
        self.active_mail_id = Some(id.clone());
        self.parsed_email = None;
        let cache_key = format!("{}|{}", self.active_folder, id);
        if let Some(cached) = self.parsed_cache.get(&cache_key).cloned() {
            self.parsed_email = Some(cached);
        }
        EmailEffect::LoadMail {
            folder: self.active_folder.clone(),
            id,
        }
    }

    fn select_mail_effect(&mut self) -> Option<EmailEffect> {
        let id = self
            .envelopes
            .get(self.selected_index)
            .map(|m| m.id.clone())?;
        Some(self.select_mail(id))
    }

    fn draft_mail_effect(&mut self) -> Option<EmailEffect> {
        if self.active_mail_id.is_some() || self.is_composing || self.is_logging_in {
            return None;
        }
        self.select_mail_effect()
    }

    fn visible_pos(&self) -> Option<usize> {
        self.visible_envelopes()
            .iter()
            .position(|(i, _)| *i == self.selected_index)
    }

    fn cancel_compose(&mut self) {
        if let Some(draft_id) = self.editing_draft_id.take() {
            if let Err(e) = crate::libraries::backend::email::client::delete_draft(&draft_id) {
                eprintln!("[draft] delete failed for {}: {e}", draft_id);
                self.imap_error = Some(format!("Draft delete failed: {e}"));
            }
        }
        self.save_current_draft();
        let was_reply = self.reply_from_fullview;
        self.is_composing = false;
        self.compose_body = iced::widget::text_editor::Content::new();
        self.active_compose_field = 0;
        self.compose_to.clear();
        self.compose_subject.clear();
        self.compose_attachments.clear();
        self.reply_from_fullview = false;
        if self.active_folder == "Drafts" {
            self.envelopes = crate::libraries::backend::email::client::load_drafts();
            self.selected_index = 0;
            self.active_mail_id = None;
            self.parsed_email = None;
            self.parsed_cache.clear();
        } else if was_reply && self.parsed_email.is_some() {
            self.fullscreen_read = true;
        }
    }

    fn edit_draft(&mut self, id: String) -> EmailEffect {
        if let Some(mail) = self.envelopes.iter().find(|e| e.id == id).cloned() {
            let body = if self.active_mail_id.as_deref() == Some(id.as_str()) {
                self.parsed_email.as_ref().map(|p| p.text.clone())
            } else {
                None
            }
            .or_else(|| crate::libraries::backend::email::client::read_draft(&id).map(|p| p.text))
            .unwrap_or_default();

            let to = if !mail.sender_email.trim().is_empty() {
                mail.sender_email
            } else {
                mail.sender
            };
            self.fullscreen_read = false;
            self.is_composing = true;
            self.reply_from_fullview = false;
            self.editing_draft_id = Some(id);
            self.compose_to = to;
            self.compose_subject = mail.subject;
            self.compose_body = iced::widget::text_editor::Content::with_text(&body);
            self.compose_attachments.clear();
            self.selected_autocomplete_idx = None;
        }
        EmailEffect::FocusCompose
    }

    fn reply_selected(&mut self) -> EmailEffect {
        if let Some(mail) = self
            .envelopes
            .iter()
            .find(|e| Some(&e.id) == self.active_mail_id.as_ref())
            .or_else(|| self.envelopes.get(self.selected_index))
            .cloned()
        {
            let to = if !mail.sender_email.trim().is_empty() {
                mail.sender_email
            } else {
                mail.sender
            };
            let subj = if mail
                .subject
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("re:")
            {
                mail.subject
            } else {
                format!("Re: {}", mail.subject)
            };
            self.fullscreen_read = false;
            self.is_composing = true;
            self.reply_from_fullview = true;
            self.compose_to = to;
            self.compose_subject = subj;
            self.compose_body = iced::widget::text_editor::Content::new();
            self.compose_attachments.clear();
            self.selected_autocomplete_idx = None;
        }
        EmailEffect::FocusCompose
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
                let cache_key = format!("{}|{}", folder, id);
                let total_att_bytes: usize = b.attachments.iter().map(|(_, d)| d.len()).sum();
                if total_att_bytes <= 1024 * 1024 {
                    if self.parsed_cache.len() >= 5 && !self.parsed_cache.contains_key(&cache_key) {
                        if let Some(oldest) = self.parsed_cache.keys().next().cloned() {
                            self.parsed_cache.remove(&oldest);
                        }
                    }
                    self.parsed_cache.insert(cache_key, b.clone());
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
                        let cache_key = format!("{}|{}", self.active_folder, id);
                        if self.parsed_cache.len() >= 5
                            && !self.parsed_cache.contains_key(&cache_key)
                        {
                            if let Some(oldest) = self.parsed_cache.keys().next().cloned() {
                                self.parsed_cache.remove(&oldest);
                            }
                        }
                        self.parsed_cache.insert(cache_key, b.clone());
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
            } => {
                self.pending_deletes
                    .remove(&envelope_tombstone_key(&folder, &id));
                if source != folder {
                    self.pending_deletes
                        .remove(&envelope_tombstone_key(&source, &id));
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
            EmailMessage::SelectAutocompleteNext => {
                let matches = self.get_autocomplete_matches();
                if !matches.is_empty() {
                    let idx = self.selected_autocomplete_idx.unwrap_or(0);
                    self.selected_autocomplete_idx = Some((idx + 1) % matches.len());
                }
                EmailEffect::None
            }
            EmailMessage::SelectAutocompletePrev => {
                let matches = self.get_autocomplete_matches();
                if !matches.is_empty() {
                    let idx = self.selected_autocomplete_idx.unwrap_or(0);
                    self.selected_autocomplete_idx =
                        Some(if idx == 0 { matches.len() - 1 } else { idx - 1 });
                }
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
            EmailMessage::AttachmentPicked(p) => {
                self.compose_attachments.push(p);
                EmailEffect::None
            }
            EmailMessage::RemoveAttachment(i) => {
                self.compose_attachments.remove(i);
                EmailEffect::None
            }
            EmailMessage::SendMail => {
                let effect = EmailEffect::SendMail {
                    to: self.compose_to.clone(),
                    subject: self.compose_subject.clone(),
                    body: self.compose_body.text().to_string(),
                    attachments: self.compose_attachments.clone(),
                };
                if let Some(draft_id) = self.editing_draft_id.take() {
                    if let Err(e) =
                        crate::libraries::backend::email::client::delete_draft(&draft_id)
                    {
                        eprintln!("[draft] delete failed for {}: {e}", draft_id);
                        self.imap_error = Some(format!("Draft delete failed: {e}"));
                    }
                    if self.active_folder == "Drafts" {
                        self.envelopes = crate::libraries::backend::email::client::load_drafts();
                        if self.selected_index >= self.envelopes.len() && !self.envelopes.is_empty()
                        {
                            self.selected_index = self.envelopes.len() - 1;
                        }
                        self.active_mail_id = None;
                        self.parsed_email = None;
                        self.parsed_cache.clear();
                    }
                }
                self.is_composing = false;
                self.compose_body = iced::widget::text_editor::Content::new();
                self.active_compose_field = 0;
                self.compose_to.clear();
                self.compose_subject.clear();
                self.compose_attachments.clear();
                self.reply_from_fullview = false;
                effect
            }
            EmailMessage::CancelCompose => {
                self.cancel_compose();
                EmailEffect::None
            }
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
                    self.cancel_compose();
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
            EmailMessage::FocusNextPane => {
                self.focus_pane = (self.focus_pane + 1).min(2);
                EmailEffect::None
            }
            EmailMessage::FocusPrevPane => {
                self.focus_pane = self.focus_pane.saturating_sub(1);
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
            EmailMessage::DraftSaved => {
                self.status_notice =
                    Some("✓ Draft saved to ~/.local/share/moonbeauty/drafts.txt".into());
                EmailEffect::None
            }
        }
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &'a ShellSettings,
    ) -> Element<'a, EmailMessage> {
        let (win_w, win_h) = settings.get_window_size("email", 1280, 800);
        let us = (win_h / 1000.0).clamp(0.6, 2.0);
        let fs_main = theme.font_size_overlay as f32;
        let fs_sub = (theme.font_size_overlay as f32) - 2.0;
        let fs_head = (theme.font_size_overlay as f32) + 4.0;

        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 20.0_f32;
        let pad_bottom = 20.0_f32;
        let (header_inset, body_inset, footer_inset) = hex_insets(cut_f, angle_deg, win_w, win_h);

        if self.is_logging_in {
            let email_input = text_input("you@gmail.com", &self.login_email)
                .on_input(EmailMessage::LoginEmailChanged)
                .padding(10.0 * theme.scale);
            let pass_input = text_input("App Password", &self.login_password)
                .on_input(EmailMessage::LoginPasswordChanged)
                .secure(true)
                .padding(10.0 * theme.scale);
            let imap_input = text_input("imap.gmail.com", &self.login_imap)
                .on_input(EmailMessage::LoginImapChanged)
                .padding(10.0 * theme.scale);
            let smtp_input = text_input("smtp.gmail.com", &self.login_smtp)
                .on_input(EmailMessage::LoginSmtpChanged)
                .padding(10.0 * theme.scale);

            let sops_check = checkbox(self.use_sops)
                .label("Encrypt with SOPS")
                .on_toggle(EmailMessage::ToggleSops)
                .size(us * 16.0)
                .text_size(fs_main);

            let sops_key_input = if self.use_sops {
                Some(column![
                    text_input("Age Key (age1... or path/to/keys.txt)", &self.login_sops_key).on_input(EmailMessage::LoginSopsKeyChanged).padding(10.0 * theme.scale),
                    text("Manual CLI equivalent: sops --encrypt --age <key> (or --pgp <fingerprint>) email.json").size(us * 11.0).color(theme.muted)
                ].spacing(4.0 * theme.scale))
            } else {
                None
            };

            let mut form_col = column![
                text("Connect Email Account")
                    .size(fs_head)
                    .bold()
                    .color(theme.text),
                text("Enter your email and app password.").color(theme.muted),
                email_input,
                pass_input,
                button(
                    container(
                        text("Get Google App Password ↗")
                            .size(us * 12.0)
                            .color(theme.background)
                    )
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                )
                .on_press(EmailMessage::GetAppPassword)
                .width(Length::Fill)
                .style(solid_btn(theme.success, theme.success, 1.0, 4.0))
                .padding(8.0 * theme.scale),
            ]
            .spacing(12.0 * theme.scale);

            if self.show_advanced_servers {
                form_col = form_col.push(imap_input).push(smtp_input);
            }

            form_col = form_col.push(
                button(
                    text(if self.show_advanced_servers {
                        "Hide Manual Setup"
                    } else {
                        "Manual Server Setup"
                    })
                    .size(us * 12.0)
                    .color(theme.muted),
                )
                .on_press(EmailMessage::ToggleAdvancedServers)
                .style(flat_btn)
                .padding(0.0 * theme.scale),
            );

            form_col = form_col.push(sops_check);
            if let Some(k) = sops_key_input {
                form_col = form_col.push(k);
            }

            form_col = form_col.push(if let Some(err) = &self.login_error {
                text(err).color(theme.danger)
            } else {
                text("").color(theme.danger)
            });

            form_col = form_col.push(
                row![
                    button(text("Save & Login").color(theme.background))
                        .on_press(EmailMessage::SaveLogin)
                        .style(solid_btn(theme.success, Color::TRANSPARENT, 0.0, 0.0))
                        .padding(10.0 * theme.scale),
                    button(text("Cancel").color(theme.text))
                        .on_press(EmailMessage::DismissLogin)
                        .style(solid_btn(theme.surface_alt, Color::TRANSPARENT, 0.0, 0.0))
                        .padding(10.0 * theme.scale),
                ]
                .spacing(10.0 * theme.scale),
            );

            let login_form = form_col
                .spacing(16.0 * theme.scale)
                .padding(40.0 * theme.scale)
                .width(Length::Fixed(500.0 * theme.scale));
            return themed_hex_card(
                win_w,
                win_h,
                cut_f,
                angle_deg,
                theme,
                container(login_form)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            );
        }

        // Main Mail UI
        let mut folder_col = column![].spacing(4.0 * theme.scale);
        for f in &self.folders {
            let is_sel = &self.active_folder == f;
            let col = if is_sel { theme.background } else { theme.text };
            let f_clone = f.clone();

            let f_btn = button(
                text(f)
                    .size(fs_main)
                    .bold()
                    .color(col)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            )
            .on_press(EmailMessage::SelectFolder(f_clone))
            .padding([8.0 * theme.scale, 12.0 * theme.scale])
            .width(Length::Fill)
            .style(opt_btn(
                is_sel.then_some(theme.success),
                theme.border,
                1.0,
                4.0,
            ));
            folder_col = folder_col.push(f_btn);
        }

        if self.is_adding_folder {
            let input = text_input("Folder name...", &self.new_folder_name)
                .on_input(EmailMessage::AddFolderChanged)
                .on_submit(EmailMessage::SubmitAddFolder)
                .padding(8.0 * theme.scale);
            folder_col = folder_col.push(input);
        } else {
            let add_btn = button(text("+").size(fs_main).bold().color(theme.background))
                .on_press(EmailMessage::StartAddFolder)
                .style(solid_btn(theme.success, Color::TRANSPARENT, 0.0, 0.0))
                .padding(8.0 * theme.scale)
                .width(Length::FillPortion(1));

            let rem_btn = button(text("-").size(fs_main).bold().color(theme.background))
                .on_press(EmailMessage::RemoveFolder(self.active_folder.clone()))
                .style(solid_btn(theme.danger, Color::TRANSPARENT, 0.0, 0.0))
                .padding(8.0 * theme.scale)
                .width(Length::FillPortion(1));

            let copy_filter_btn =
                button(text("COPY").size(us * 12.0).bold().color(theme.background))
                    .on_press(EmailMessage::CopyGmailFilter)
                    .style(solid_btn(theme.text, Color::TRANSPARENT, 0.0, 0.0))
                    .padding(8.0 * theme.scale)
                    .width(Length::FillPortion(1));

            folder_col =
                folder_col.push(row![add_btn, rem_btn, copy_filter_btn].spacing(4.0 * theme.scale));
        }

        let folder_border = if self.focus_pane == 0 {
            theme.success
        } else {
            theme.border
        };
        let folder_bg = ShapeBox::new()
            .shape(ShapeType::Hexagon { cut: 16 })
            .background(theme.surface_alt)
            .border(folder_border, theme.control_border_width)
            .size(Length::Fixed(260.0 * theme.scale), Length::Fill);

        let folder_pane = Stack::new().push(folder_bg.view()).push(
            container(folder_col)
                .width(Length::Fixed(260.0 * theme.scale))
                .padding(20.0 * theme.scale),
        );

        let mut mail_col = column![].spacing(6.0 * theme.scale);
        if self.is_loading {
            mail_col = mail_col.push(
                container(text("Loading emails...").color(theme.muted)).padding(10.0 * theme.scale),
            );
        } else if let Some(err) = &self.imap_error {
            mail_col = mail_col.push(
                container(
                    column![
                        text("IMAP Error").color(theme.danger),
                        text(err).color(theme.text),
                        button(text("Reconfigure").size(us * 12.0).color(theme.background))
                            .on_press(EmailMessage::OpenLogin)
                            .style(solid_btn(theme.danger, theme.danger, 1.0, 4.0))
                            .padding(8.0 * theme.scale)
                    ]
                    .spacing(10.0 * theme.scale),
                )
                .padding(10.0 * theme.scale),
            );
        } else if self.envelopes.is_empty() {
            mail_col = mail_col.push(
                container(text("No messages found.").color(theme.muted))
                    .padding(10.0 * theme.scale),
            );
        } else {
            let visible = self.visible_envelopes();
            if visible.is_empty() {
                mail_col = mail_col.push(
                    container(text("No matching emails.").color(theme.muted))
                        .padding(10.0 * theme.scale),
                );
            }
            for (i, mail) in visible {
                let id = mail.id.clone();
                // ONLY highlight the currently focused index.
                let is_sel = i == self.selected_index;
                let text_color = if is_sel {
                    theme.text_strong
                } else {
                    theme.text
                };
                let border_color = if is_sel { theme.text } else { theme.border };
                let border_width = if is_sel { 2.0 } else { 1.0 };

                let star_icon = if mail.is_starred { "★" } else { "☆" };
                let star_col = if mail.is_starred {
                    theme.success
                } else {
                    theme.muted
                };

                let row_item = button(
                    row![
                        text(star_icon).size(fs_main).color(star_col),
                        column![
                            text(&mail.sender)
                                .size(fs_main)
                                .bold()
                                .color(text_color)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                            text(&mail.subject)
                                .size(fs_sub)
                                .color(theme.muted)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        ]
                        .spacing(2.0 * theme.scale)
                        .width(Length::Fill)
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(iced::alignment::Vertical::Center)
                    .width(Length::Fill),
                )
                .on_press(EmailMessage::SelectMail(id))
                .padding(10.0 * theme.scale)
                .width(Length::Fill)
                .style(opt_btn(
                    is_sel.then_some(theme.surface_alt),
                    border_color,
                    border_width,
                    4.0,
                ));
                mail_col = mail_col.push(row_item);
            }
        }

        let mail_border = if self.focus_pane == 1 {
            theme.success
        } else {
            theme.border
        };
        let mail_bg = ShapeBox::new()
            .shape(ShapeType::Hexagon { cut: 16 })
            .background(theme.surface_alt)
            .border(mail_border, theme.control_border_width)
            .size(Length::Fixed(320.0 * theme.scale), Length::Fill);

        let mail_pane = Stack::new().push(mail_bg.view()).push(
            container(
                scrollable(mail_col)
                    .id(iced::widget::Id::new("email_mail_list"))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .width(Length::Fixed(320.0 * theme.scale))
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 20.0,
                right: 36.0,
                bottom: 20.0,
                left: 20.0,
            })
            .clip(true),
        );

        let preview_content: Element<'a, EmailMessage> = if self.is_composing {
            let to_input = text_input("To:", &self.compose_to)
                .id(COMPOSE_TO_ID)
                .on_input(EmailMessage::ToChanged)
                .padding(8.0 * theme.scale);

            let subj_input = text_input("Subject:", &self.compose_subject)
                .id(COMPOSE_SUBJ_ID)
                .on_input(EmailMessage::SubjectChanged)
                .padding(8.0 * theme.scale);

            let body_input = iced::widget::text_editor(&self.compose_body)
                .id(COMPOSE_BODY_ID)
                .on_action(EmailMessage::BodyChanged)
                .padding(8.0 * theme.scale)
                .height(Length::Fill);

            let suggestions = if !self.compose_to.is_empty() {
                let q = self.compose_to.to_lowercase();
                let matches: Vec<String> = self
                    .contacts
                    .iter()
                    .filter(|c| c.to_lowercase().contains(&q) && c.to_lowercase() != q)
                    .take(5)
                    .cloned()
                    .collect();

                if !matches.is_empty() {
                    let mut col = column![].spacing(2.0 * theme.scale).width(Length::Fill);
                    for (i, m) in matches.into_iter().enumerate() {
                        let is_sel = self.selected_autocomplete_idx == Some(i);
                        let bg = if is_sel {
                            theme.success
                        } else {
                            theme.surface_alt
                        };
                        let fg = if is_sel { theme.background } else { theme.text };
                        col = col.push(
                            button(text(m.clone()).size(fs_main).color(fg))
                                .on_press(EmailMessage::SelectContact(m.clone()))
                                .style(solid_btn(bg, theme.border, 1.0, 4.0))
                                .padding(4.0 * theme.scale)
                                .width(Length::Fill),
                        );
                    }
                    Some(col)
                } else {
                    None
                }
            } else {
                None
            };

            let mut attach_row = row![].spacing(6.0 * theme.scale);
            for (i, p) in self.compose_attachments.iter().enumerate() {
                if let Some(name) = p.file_name() {
                    attach_row = attach_row.push(
                        button(
                            text(format!("{} ✕", name.to_string_lossy()))
                                .size(us * 11.0)
                                .color(theme.background),
                        )
                        .on_press(EmailMessage::RemoveAttachment(i))
                        .style(solid_btn(theme.warning, Color::TRANSPARENT, 0.0, 0.0))
                        .padding(4.0 * theme.scale),
                    );
                }
            }

            // Fallback: manual file path input for drag-and-drop users
            let manual_attach = row![
                text_input("Or paste file path here...", &self.compose_manual_attach)
                    .on_input(EmailMessage::ManualAttachChanged)
                    .on_submit(EmailMessage::SubmitManualAttach)
                    .padding(6.0 * theme.scale)
                    .size(us * 12.0)
                    .width(Length::Fill),
                button(text("Add").size(us * 12.0).color(theme.background))
                    .on_press(EmailMessage::SubmitManualAttach)
                    .style(solid_btn(theme.warning, Color::TRANSPARENT, 0.0, 0.0))
                    .padding(6.0 * theme.scale)
            ]
            .spacing(4.0 * theme.scale)
            .width(Length::Fill);

            let compose_heading = if self.reply_from_fullview {
                "↩ REPLY"
            } else if self.editing_draft_id.is_some() {
                "EDIT DRAFT"
            } else {
                "NEW MESSAGE"
            };
            let mut compose_col = column![
                text(compose_heading).size(fs_main).color(theme.success),
                to_input,
            ]
            .spacing(10.0 * theme.scale);

            if let Some(s) = suggestions {
                compose_col =
                    compose_col.push(container(s).padding(4.0 * theme.scale).style(bordered_box(
                        theme.background,
                        theme.border,
                        1.0,
                        4.0,
                    )));
            }

            compose_col = compose_col.push(subj_input);
            compose_col = compose_col.push(body_input);
            compose_col = compose_col.push(attach_row);
            compose_col = compose_col.push(manual_attach);
            compose_col = compose_col.push(
                row![
                    button(text("Send").color(theme.background))
                        .on_press(EmailMessage::SendMail)
                        .style(solid_btn(theme.success, Color::TRANSPARENT, 0.0, 0.0))
                        .padding(8.0 * theme.scale),
                    button(text("Attach").color(theme.background))
                        .on_press(EmailMessage::AddAttachment)
                        .style(solid_btn(theme.warning, Color::TRANSPARENT, 0.0, 0.0))
                        .padding(8.0 * theme.scale),
                    button(text("Cancel").color(theme.text))
                        .on_press(EmailMessage::Dismiss)
                        .style(solid_btn(theme.surface_alt, Color::TRANSPARENT, 0.0, 0.0))
                        .padding(8.0 * theme.scale),
                    text("Ctrl+S / Ctrl+Enter to send")
                        .size(us * 11.0)
                        .color(theme.muted),
                ]
                .spacing(10.0 * theme.scale)
                .align_y(iced::alignment::Vertical::Center),
            );

            compose_col
                .padding(20.0 * theme.scale)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else if let Some(email) = &self.parsed_email {
            let mut body_col = column![].spacing(16.0 * theme.scale);

            // Action bar for the currently-viewed message
            let is_draft = self.active_folder == "Drafts"
                || self
                    .active_mail_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("draft_"));
            let action_bar = if is_draft {
                let draft_id = self.active_mail_id.clone().unwrap_or_default();
                row![
                    button(
                        text("✎ Edit Draft")
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background)
                    )
                    .on_press(EmailMessage::EditDraft(draft_id))
                    .padding([6.0 * theme.scale, 14.0 * theme.scale])
                    .style(solid_btn(theme.success, theme.success, 1.0, 4.0)),
                    button(
                        text("Delete Draft")
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background)
                    )
                    .on_press(EmailMessage::DeleteSelected)
                    .padding([6.0 * theme.scale, 14.0 * theme.scale])
                    .style(solid_btn(theme.danger, theme.danger, 1.0, 4.0)),
                ]
                .spacing(8.0 * theme.scale)
            } else {
                let in_spam = self.active_folder == "Spam" || self.active_folder == "[Gmail]/Spam";
                let spam_label = if in_spam { "Not Spam" } else { "Mark Spam" };
                let spam_msg = if in_spam {
                    EmailMessage::MarkNotSpam
                } else {
                    EmailMessage::MarkSpam
                };
                row![
                    button(
                        text(spam_label)
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background)
                    )
                    .on_press(spam_msg)
                    .padding([6.0 * theme.scale, 14.0 * theme.scale])
                    .style(solid_btn(theme.warning, theme.warning, 1.0, 4.0)),
                    button(
                        text("Move to Trash")
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background)
                    )
                    .on_press(EmailMessage::DeleteSelected)
                    .padding([6.0 * theme.scale, 14.0 * theme.scale])
                    .style(solid_btn(theme.danger, theme.danger, 1.0, 4.0)),
                    if email.links.len() == 1 {
                        let first_url = email.links[0].1.clone();
                        Element::from(
                            button(
                                text("Open Link")
                                    .size((theme.font_size_normal) as f32)
                                    .color(theme.background),
                            )
                            .on_press(EmailMessage::OpenLink(first_url))
                            .padding([6.0 * theme.scale, 14.0 * theme.scale])
                            .style(solid_btn(
                                theme.success,
                                theme.success,
                                1.0,
                                4.0,
                            )),
                        )
                    } else if !email.links.is_empty() {
                        Element::from(
                            text(format!("{} links below", email.links.len()))
                                .size(fs_sub)
                                .color(theme.success),
                        )
                    } else {
                        Element::from(text(""))
                    },
                ]
                .align_y(iced::alignment::Vertical::Center)
                .spacing(8.0 * theme.scale)
            };
            body_col = body_col.push(action_bar);

            // Render Images
            for img_path in &email.images {
                body_col = body_col.push(
                    iced::widget::image(iced::widget::image::Handle::from_path(img_path))
                        .width(Length::Fill)
                        .content_fit(iced::ContentFit::Contain),
                );
            }

            // In-body search matches when Ctrl+F search is active
            let q = self.search_query.trim().to_lowercase();
            if !q.is_empty() {
                let matching_lines: Vec<&str> = email
                    .text
                    .lines()
                    .filter(|l| l.to_lowercase().contains(&q))
                    .take(8)
                    .collect();
                if !matching_lines.is_empty() {
                    let mut m_col =
                        column![text(format!("Matches for '{}':", self.search_query.trim()))
                            .size(fs_sub)
                            .bold()
                            .color(theme.success)]
                        .spacing(4.0 * theme.scale);
                    for line in matching_lines {
                        m_col = m_col.push(
                            text(line)
                                .size(fs_sub)
                                .font(iced::Font::MONOSPACE)
                                .color(theme.warning)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        );
                    }
                    body_col = body_col.push(
                        container(m_col)
                            .padding(10.0 * theme.scale)
                            .width(Length::Fill)
                            .style(bordered_box(theme.background, theme.success, 1.0, 4.0)),
                    );
                }
            }

            // Render Text
            body_col = body_col.push(
                text(&email.text)
                    .size(fs_main)
                    .color(theme.text)
                    .font(iced::Font::MONOSPACE)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );

            // Render Clickable Links (extracted from HTML <a href> & plain text)
            if !email.links.is_empty() {
                body_col = body_col.push(
                    text("Links (Click to Open in Browser):")
                        .size(fs_main)
                        .bold()
                        .color(theme.success),
                );
                let mut links_col = column![].spacing(6.0 * theme.scale);
                for (label, url) in &email.links {
                    let display_url = if url.chars().count() > 72 {
                        let s: String = url.chars().take(69).collect();
                        format!("{}...", s)
                    } else {
                        url.clone()
                    };
                    let btn_label = if label.is_empty() {
                        display_url
                    } else {
                        format!("{} — {}", label, display_url)
                    };
                    links_col = links_col.push(
                        button(
                            text(btn_label)
                                .size(fs_sub)
                                .color(theme.text)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        )
                        .on_press(EmailMessage::OpenLink(url.clone()))
                        .padding([6.0 * theme.scale, 10.0 * theme.scale])
                        .style(solid_btn(
                            theme.background,
                            theme.border,
                            1.0,
                            4.0,
                        )),
                    );
                }
                body_col = body_col.push(links_col);
            }

            // Render Attachments
            if !email.attachments.is_empty() {
                body_col = body_col.push(
                    text("Attachments (Click to Preview/Open):")
                        .size(fs_main)
                        .bold()
                        .color(theme.success),
                );
                let mut att_row = row![].spacing(6.0 * theme.scale);
                for (name, _data) in &email.attachments {
                    att_row = att_row.push(
                        button(text(format!("Save {}", name)).color(theme.background))
                            .on_press(EmailMessage::SaveAttachment(name.clone()))
                            .style(opt_btn(Some(theme.warning), theme.warning, 0.0, 0.0))
                            .padding(6.0 * theme.scale),
                    );
                }
                body_col = body_col.push(att_row);
            }

            scrollable(
                container(body_col)
                    .padding(20.0 * theme.scale)
                    .width(Length::Fill),
            )
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
        } else {
            let display_text = if self.active_mail_id.is_some() {
                "Loading..."
            } else {
                "No message loaded. Select an email with ↑/↓."
            };
            scrollable(
                container(text(display_text).size(fs_main).color(theme.muted))
                    .padding(20.0 * theme.scale)
                    .width(Length::Fill),
            )
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
        };

        let preview_border = if self.focus_pane == 2 {
            theme.success
        } else {
            theme.border
        };
        let preview_bg = ShapeBox::new()
            .shape(ShapeType::Hexagon { cut: 16 })
            .background(theme.surface_alt)
            .border(preview_border, theme.control_border_width)
            .size(Length::Fill, Length::Fill);

        let preview_pane = Stack::new().push(preview_bg.view()).push(
            container(preview_content)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(20.0 * theme.scale),
        );

        // Fullscreen: single-column preview with a back button.
        // 3-pane: folders | list | preview.
        let main_row: Element<'a, EmailMessage> = if self.fullscreen_read
            && self.parsed_email.is_some()
            && !self.is_composing
            && !self.is_logging_in
        {
            let (cur_subject, cur_sender) = self
                .envelopes
                .iter()
                .find(|e| Some(&e.id) == self.active_mail_id.as_ref())
                .map(|e| (e.subject.clone(), e.sender.clone()))
                .unwrap_or_default();
            let back_btn = button(text("\u{2190} Back (Esc)").size(fs_sub).color(theme.text))
                .on_press(EmailMessage::ExitFullscreen)
                .padding([6.0 * theme.scale, 12.0 * theme.scale])
                .style(solid_btn(theme.surface_alt, theme.border, 1.0, 4.0));
            let fullscreen_header = container(
                row![
                    back_btn,
                    // Subject takes the free middle and wraps inside it, so a
                    // long subject cannot push the sender and Reply off-card.
                    container(
                        text(cur_subject)
                            .size(fs_head)
                            .bold()
                            .color(theme.text)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                            .align_x(iced::Alignment::Center),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    text(cur_sender).size(fs_sub).color(theme.muted),
                    text("· Enter to reply ·").size(fs_sub).color(theme.muted),
                    button(text("↩ Reply").size(fs_sub).color(theme.text),)
                        .on_press(EmailMessage::ReplySelected)
                        .padding([4.0 * theme.scale, 8.0 * theme.scale])
                        .style(solid_btn(theme.surface_alt, theme.border, 1.0, 4.0)),
                ]
                .spacing(16.0 * theme.scale)
                .align_y(iced::alignment::Vertical::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: body_inset,
                bottom: 0.0,
                left: body_inset,
            });
            column![fullscreen_header, preview_pane]
                .spacing(12.0 * theme.scale)
                .height(Length::Fill)
                .into()
        } else {
            let layout = row![folder_pane, mail_pane, preview_pane]
                .spacing(16.0 * theme.scale)
                .height(Length::Fill);
            layout.into()
        };

        let mut header_row = row![text("EMAIL CLIENT").size(fs_head).bold().color(theme.text),]
            .align_y(iced::alignment::Vertical::Center)
            .spacing(10.0 * theme.scale);

        if let Some(ref notice) = self.status_notice {
            header_row = header_row.push(text(notice).size(fs_sub).color(theme.success));
        }
        header_row = header_row.push(iced::widget::space::horizontal());

        if !self.is_composing && self.active_mail_id.is_some() {
            header_row = header_row
                .push(
                    button(text("View in Browser").size(fs_sub).color(theme.background))
                        .on_press(EmailMessage::OpenInBrowser)
                        .padding([4.0 * theme.scale, 8.0 * theme.scale])
                        .style(solid_btn(theme.warning, theme.warning, 1.0, 4.0)),
                )
                .push(
                    button(text("Save Contact").size(fs_sub).color(theme.text))
                        .on_press(EmailMessage::SaveContact)
                        .padding([4.0 * theme.scale, 8.0 * theme.scale])
                        .style(solid_btn(theme.surface_alt, theme.border, 1.0, 4.0)),
                );
        }

        header_row = header_row
            .push(
                button(
                    text("Search")
                        .size(fs_main)
                        .bold()
                        .color(if self.is_searching {
                            theme.success
                        } else {
                            theme.text
                        }),
                )
                .on_press(if self.is_searching {
                    EmailMessage::CloseSearch
                } else {
                    EmailMessage::OpenSearch
                })
                .padding([6.0 * theme.scale, 12.0 * theme.scale])
                .style(opt_btn(
                    Some(theme.surface_alt),
                    if self.is_searching {
                        theme.success
                    } else {
                        theme.text
                    },
                    1.0,
                    4.0,
                )),
            )
            .push(
                button(text("Settings").size(fs_main).bold().color(theme.text))
                    .on_press(EmailMessage::OpenLogin)
                    .padding([6.0 * theme.scale, 12.0 * theme.scale])
                    .style(opt_btn(Some(theme.surface_alt), theme.text, 1.0, 4.0)),
            );

        if self.parsed_email.is_some() && !self.is_composing && !self.fullscreen_read {
            header_row = header_row.push(
                button(text("Full View (Enter)").size(fs_sub).color(theme.text))
                    .on_press(EmailMessage::ToggleFullscreen)
                    .padding([4.0 * theme.scale, 8.0 * theme.scale])
                    .style(solid_btn(theme.surface_alt, theme.border, 1.0, 4.0)),
            );
        }

        header_row = header_row.push(
            button(text("Compose").size(fs_main).bold().color(theme.success))
                .on_press(EmailMessage::OpenComposer)
                .padding([6.0 * theme.scale, 12.0 * theme.scale])
                .style(opt_btn(Some(theme.surface_alt), theme.success, 1.0, 4.0)),
        );

        let footer = container(
            text("Ctrl+↑/↓: Folders  •  ↑/↓: Navigate  •  Enter: Open  •  Ctrl+F: Search  •  n: New  •  s: Star  •  d: Delete  •  c: Save Contact")
                .size(us * 11.0)
                .color(theme.muted)
        ).width(Length::Fill).align_x(iced::alignment::Horizontal::Center);

        let header_container =
            container(header_row.wrap())
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: header_inset,
                    bottom: 0.0,
                    left: header_inset,
                });

        let main_row_container = container(main_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: body_inset,
                bottom: 0.0,
                left: body_inset,
            });

        let footer_container = container(footer)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: footer_inset,
                bottom: 0.0,
                left: footer_inset,
            });

        let mut root_col = column![header_container].spacing(12.0 * theme.scale);
        if self.is_searching && !self.is_composing && !self.is_logging_in {
            let search_bar = container(
                row![
                    text("🔍").size(fs_main).color(theme.success),
                    text_input("Search sender, subject, or message...", &self.search_query)
                        .id(EMAIL_SEARCH_ID)
                        .on_input(EmailMessage::SearchChanged)
                        .padding(8.0 * theme.scale)
                        .size(fs_main)
                        .width(Length::Fill),
                    close_button(
                        EmailMessage::CloseSearch,
                        fs_main,
                        [4.0 * theme.scale, 8.0 * theme.scale],
                        theme.muted,
                    ),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(iced::alignment::Vertical::Center),
            )
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: body_inset,
                bottom: 0.0,
                left: body_inset,
            });
            root_col = root_col.push(search_bar);
        }
        root_col = root_col.push(main_row_container).push(footer_container);

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            root_col.padding(inset_top_bottom(pad_top, pad_bottom)),
        )
    }
}

impl EmailOverlay {
    fn save_current_draft(&self) {
        let to = &self.compose_to;
        let sub = &self.compose_subject;
        let body = self.compose_body.text();
        if to.is_empty() && sub.is_empty() && body.trim().is_empty() {
            crate::dbg_log!("[draft] compose is empty, skipping save");
            return;
        }
        crate::dbg_log!(
            "[draft] saving from overlay: to={:?}, subj={:?}, body_len={}",
            to,
            sub,
            body.len()
        );
        if let Err(e) = crate::libraries::backend::email::client::save_draft_sync(to, sub, &body) {
            eprintln!("[draft] save failed: {e}");
        }
    }
}

#[cfg(test)]
mod search_delete_tests {
    use super::{contains_ignore_case, EmailMessage, EmailOverlay};
    use crate::libraries::backend::email::client::NativeEnvelope;

    #[test]
    fn case_insensitive_match_covers_ascii_unicode_and_edge_cases() {
        assert!(contains_ignore_case("Steam Receipt", "steam"));
        assert!(contains_ignore_case("Ärger im Büro", "ärger"));
        assert!(!contains_ignore_case("Steam", "stema"));
        assert!(!contains_ignore_case("abc", "abcd"));
        assert!(contains_ignore_case("anything", ""));
    }

    fn env(id: &str, subject: &str) -> NativeEnvelope {
        NativeEnvelope {
            id: id.into(),
            subject: subject.into(),
            sender: "Sender".into(),
            sender_email: "s@example.com".into(),
            is_starred: false,
            is_read: true,
            dedup_key: String::new(),
        }
    }

    #[test]
    fn delete_tombstone_survives_cached_loads_and_stale_polls() {
        let mut ov = EmailOverlay::empty();
        ov.active_folder = "INBOX".into();
        ov.envelopes = vec![env("1", "one"), env("2", "two")];
        ov.selected_index = 1;
        ov.optimistic_delete("INBOX", "2");
        assert_eq!(ov.envelopes.len(), 1);

        // A cached list can't prove the delete landed, so it leaves the
        // tombstone alone even though the row is already absent.
        ov.update(EmailMessage::EnvelopesLoaded(
            "INBOX".into(),
            vec![env("1", "one")],
        ));
        assert!(ov.pending_deletes.contains("INBOX|2"));

        // A poll that started before the IMAP ack still lists the row.
        ov.update(EmailMessage::NetworkEnvelopesLoaded(
            "INBOX".into(),
            vec![env("1", "one"), env("2", "two")],
        ));
        assert_eq!(ov.envelopes.len(), 1);

        // Only a server list without the row confirms the delete.
        ov.update(EmailMessage::NetworkEnvelopesLoaded(
            "INBOX".into(),
            vec![env("1", "one")],
        ));
        assert!(ov.pending_deletes.is_empty());
    }

    #[test]
    fn failed_delete_releases_the_tombstone() {
        let mut ov = EmailOverlay::empty();
        ov.active_folder = "INBOX".into();
        ov.optimistic_delete("INBOX", "7");
        ov.update(EmailMessage::DeleteFailed {
            folder: "INBOX".into(),
            source: "INBOX".into(),
            id: "7".into(),
            error: "imap down".into(),
        });
        assert!(ov.pending_deletes.is_empty());
        ov.update(EmailMessage::NetworkEnvelopesLoaded(
            "INBOX".into(),
            vec![env("7", "back")],
        ));
        assert_eq!(
            ov.envelopes.len(),
            1,
            "a failed delete must not hide the message forever"
        );
    }

    #[test]
    fn delete_while_searching_stays_on_matching_results() {
        let mut ov = EmailOverlay::empty();
        ov.envelopes = vec![
            env("1", "Noise A"),
            env("2", "Steam receipt 1"),
            env("3", "Noise B"),
            env("4", "Steam receipt 2"),
            env("5", "Noise C"),
            env("6", "Steam receipt 3"),
        ];
        ov.is_searching = true;
        ov.search_query = "steam".into();
        ov.selected_index = 3; // "Steam receipt 2" (visible pos 1)

        let vis_pos = ov
            .visible_envelopes()
            .iter()
            .position(|(i, _)| *i == ov.selected_index);
        assert_eq!(vis_pos, Some(1));

        ov.envelopes.remove(ov.selected_index);
        let next = ov.select_after_removal(vis_pos);
        // Should land on "Steam receipt 3" (now at index 4), NOT index 3 ("Noise C") or index 1 ("top")
        assert_eq!(next.as_deref(), Some("6"));
        assert_eq!(ov.selected_index, 4);

        // Delete last visible item -> moves up to "Steam receipt 1"
        let vis_pos = ov
            .visible_envelopes()
            .iter()
            .position(|(i, _)| *i == ov.selected_index);
        ov.envelopes.remove(ov.selected_index);
        let next = ov.select_after_removal(vis_pos);
        assert_eq!(next.as_deref(), Some("2"));
        assert_eq!(ov.selected_index, 1);
    }
}

pub fn unique_download_path(dir: &std::path::Path, safe_name: &str) -> std::path::PathBuf {
    let direct = dir.join(safe_name);
    if !direct.exists() {
        return direct;
    }
    let path = std::path::Path::new(safe_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("attachment");
    let ext = path.extension().and_then(|s| s.to_str());
    for n in 1..1000u32 {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{} ({}).{}", stem, n, e),
            _ => format!("{} ({})", stem, n),
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!(
        "{}-{}",
        crate::libraries::process::random_token(),
        safe_name
    ))
}

#[cfg(test)]
mod contact_attach_tests {
    use super::{unique_download_path, EmailMessage, EmailOverlay};

    #[test]
    fn unique_download_path_avoids_overwriting_existing_files() {
        let dir = std::env::temp_dir().join(format!(
            "mbs-attach-test-{}",
            crate::libraries::process::random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let p0 = unique_download_path(&dir, "report.pdf");
        assert_eq!(p0.file_name().unwrap(), "report.pdf");
        std::fs::write(&p0, b"one").unwrap();

        let p1 = unique_download_path(&dir, "report.pdf");
        assert_eq!(p1.file_name().unwrap(), "report (1).pdf");
        std::fs::write(&p1, b"two").unwrap();

        let p2 = unique_download_path(&dir, "report.pdf");
        assert_eq!(p2.file_name().unwrap(), "report (2).pdf");

        let r0 = unique_download_path(&dir, "README");
        assert_eq!(r0.file_name().unwrap(), "README");
        std::fs::write(&r0, b"readme").unwrap();
        let r1 = unique_download_path(&dir, "README");
        assert_eq!(r1.file_name().unwrap(), "README (1)");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn contact_saved_updates_list_and_status_without_imap_error() {
        let mut ov = EmailOverlay::empty();
        ov.update(EmailMessage::ContactSaved("alice@example.com".into()));
        assert_eq!(ov.imap_error, None);
        assert!(ov
            .status_notice
            .as_deref()
            .unwrap()
            .contains("alice@example.com"));
        assert_eq!(
            ov.contacts
                .iter()
                .filter(|c| c.as_str() == "alice@example.com")
                .count(),
            1
        );

        ov.update(EmailMessage::ContactSaved("ALICE@example.com".into()));
        assert_eq!(
            ov.contacts
                .iter()
                .filter(|c| c.eq_ignore_ascii_case("alice@example.com"))
                .count(),
            1
        );
    }
}

#[cfg(test)]
mod effect_tests {
    use super::{EmailEffect, EmailMessage, EmailOverlay};
    use crate::libraries::backend::email::client::NativeEnvelope;

    fn env(id: &str, subject: &str) -> NativeEnvelope {
        NativeEnvelope {
            id: id.into(),
            subject: subject.into(),
            sender: "Sender".into(),
            sender_email: "s@example.com".into(),
            is_starred: false,
            is_read: true,
            dedup_key: String::new(),
        }
    }

    #[test]
    fn dismiss_idle_closes_and_folder_switch_requests_a_load() {
        let mut ov = EmailOverlay::empty();
        assert!(matches!(
            ov.update(EmailMessage::Dismiss),
            EmailEffect::CloseOrExit
        ));

        ov.envelopes = vec![env("1", "one")];
        match ov.update(EmailMessage::SelectFolder("INBOX".into())) {
            EmailEffect::LoadFolder(f) => assert_eq!(f, "INBOX"),
            other => panic!("expected LoadFolder, got {other:?}"),
        }
        assert!(ov.envelopes.is_empty());
        assert!(ov.is_loading);
    }

    #[test]
    fn toggle_star_reports_pre_toggle_state_and_updates_overlay() {
        let mut ov = EmailOverlay::empty();
        ov.active_folder = "INBOX".into();
        ov.envelopes = vec![env("1", "one")];
        ov.selected_index = 0;
        match ov.update(EmailMessage::ToggleStar) {
            EmailEffect::ToggleStar { id, star, .. } => {
                assert_eq!(id, "1");
                assert!(star);
            }
            other => panic!("expected ToggleStar, got {other:?}"),
        }
        assert!(ov.envelopes[0].is_starred);

        // Starred rows are refused before any IMAP request goes out.
        assert!(matches!(
            ov.update(EmailMessage::DeleteSelected),
            EmailEffect::None
        ));
        assert!(ov.imap_error.as_deref().unwrap().contains("starred"));
    }

    #[test]
    fn search_selects_first_match_and_scrolls() {
        let mut ov = EmailOverlay::empty();
        ov.active_folder = "INBOX".into();
        ov.envelopes = vec![env("1", "alpha"), env("2", "beta")];
        ov.selected_index = 1;
        match ov.update(EmailMessage::SearchChanged("alpha".into())) {
            EmailEffect::Batch(effects) => {
                assert!(effects
                    .iter()
                    .any(|e| matches!(e, EmailEffect::LoadMail { id, .. } if id == "1")));
                assert!(effects
                    .iter()
                    .any(|e| matches!(e, EmailEffect::ScrollList(0))));
            }
            other => panic!("expected Batch, got {other:?}"),
        }
        assert_eq!(ov.selected_index, 0);
        assert_eq!(ov.active_mail_id.as_deref(), Some("1"));
    }
}
