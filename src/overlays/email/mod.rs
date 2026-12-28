use iced::widget::{button, checkbox, container, row, scrollable, text, text_input, Stack};
use iced::{Element, Length, Padding};
use std::collections::HashMap;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{hex_card_insets, themed_hex_card, ShapeBox, ShapeType};
use crate::libraries::style::{
    box_cut, close_button, flat_btn, hex_box, hex_button, inset_top_bottom, overlay_input_padding,
    overlay_input_style, overlay_scroll_style, shell_font, TextExt,
};

pub const COMPOSE_TO_ID: &str = "compose_to";
pub const COMPOSE_SUBJ_ID: &str = "compose_subj";
pub const COMPOSE_BODY_ID: &str = "compose_body";
pub const EMAIL_SEARCH_ID: &str = "email_search";

/// The message handler and the window, each in its own file.
mod update;
mod view;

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

use crate::libraries::util::contains_ignore_case;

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
        /// The hidden row to put back when the server request failed.
        restore: Option<(
            usize,
            crate::libraries::backend::email::client::NativeEnvelope,
        )>,
    },
    SetLoading,
    OpenComposer,
    ToChanged(String),
    SubjectChanged(String),
    BodyChanged(iced::widget::text_editor::Action),
    AttachmentsPicked(Vec<std::path::PathBuf>),
    SendMail,
    SendFinished {
        ok: bool,
        error: Option<String>,
    },
    LoginSaved(Result<(), String>),
    AddAttachment,
    ManualAttachChanged(String),
    SubmitManualAttach,
    SelectContact(String),
    ConfirmAutocomplete,
    RemoveAttachment(usize),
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
    /// The server rejected the star change; put the row back how it was.
    ToggleStarFailed {
        id: String,
        star: bool,
        error: String,
    },
    DeleteSelected,
    SaveContact,
    ContactSaved(String),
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
        gen: u64,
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
        draft_id: Option<String>,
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
    /// In-memory parsed-email cache keyed by `(folder, message id)`. Populated
    /// on every successful load; cleared on folder switch. Eliminates the
    /// Some->None->Some flicker when re-viewing an already-seen email.
    pub parsed_cache:
        HashMap<(String, String), crate::libraries::backend::email::client::ParsedEmail>,
    /// Tombstones for in-flight deletes, keyed `"<folder>|<id>"`. An
    /// optimistic delete inserts here so a poll that predates the IMAP ack
    /// can't resurrect the row. Pruned when a response omits the item.
    pub pending_deletes: std::collections::HashSet<String>,
    /// Latest mail load request number. A quick scroll changes it many times;
    /// older load tasks check it and stop before they open an IMAP session.
    pub mail_load_gen: std::sync::Arc<std::sync::atomic::AtomicU64>,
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
            mail_load_gen: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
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
            contacts: crate::libraries::backend::email::client::load_contacts(),
            is_logging_in,
            ..Self::empty()
        }
    }

    /// Parsed message for `folder`/`id`, if it is still in the small cache.
    fn cached_parsed(
        &self,
        folder: &str,
        id: &str,
    ) -> Option<&crate::libraries::backend::email::client::ParsedEmail> {
        self.parsed_cache
            .iter()
            .find(|((f, i), _)| f == folder && i == id)
            .map(|(_, mail)| mail)
    }

    pub fn visible_envelopes(
        &self,
    ) -> Vec<(
        usize,
        &crate::libraries::backend::email::client::NativeEnvelope,
    )> {
        let q = self.search_query.trim();
        self.envelopes
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                if q.is_empty() {
                    return true;
                }
                if contains_ignore_case(&m.subject, q)
                    || contains_ignore_case(&m.sender, q)
                    || contains_ignore_case(&m.sender_email, q)
                {
                    return true;
                }
                self.cached_parsed(&self.active_folder, &m.id)
                    .is_some_and(|p| contains_ignore_case(&p.text, q))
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
        let envelopes: Vec<_> = {
            let tombstones = &self.pending_deletes;
            envs.into_iter()
                .filter(|m| !tombstones.contains(&envelope_tombstone_key(folder, &m.id)))
                .collect()
        };
        self.envelopes = envelopes;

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
        self.contacts
            .iter()
            .filter(|c| {
                crate::libraries::util::contains_ignore_case(c, &self.compose_to)
                    && !crate::libraries::util::eq_ignore_case(c, &self.compose_to)
            })
            .take(5)
            .cloned()
            .collect()
    }

    fn select_folder(&mut self, f: String) -> EmailEffect {
        self.mail_load_gen
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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
        let gen = self
            .mail_load_gen
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        if let Some(cached) = self.cached_parsed(&self.active_folder, &id).cloned() {
            self.parsed_email = Some(cached);
            return EmailEffect::None;
        }
        EmailEffect::LoadMail {
            folder: self.active_folder.clone(),
            id,
            gen,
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

    fn cancel_compose(&mut self) -> bool {
        // Save the new contents before removing the old draft, so a failed
        // save cannot lose the only copy.
        let old_draft = self.editing_draft_id.take();
        match self.save_current_draft() {
            Ok(_) => {
                if let Some(draft_id) = old_draft {
                    if let Err(e) =
                        crate::libraries::backend::email::client::delete_draft(&draft_id)
                    {
                        eprintln!("[draft] delete failed for {}: {e}", draft_id);
                        self.imap_error = Some(format!(
                            "Saved draft, but could not remove the old copy: {e}"
                        ));
                    }
                }
            }
            Err(e) => {
                self.editing_draft_id = old_draft;
                eprintln!("[draft] save failed: {e}");
                self.imap_error = Some(format!("Draft save failed: {e}"));
                return false;
            }
        }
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
        true
    }

    fn edit_draft(&mut self, id: String) -> EmailEffect {
        if let Some(mail) = self.envelopes.iter().find(|e| e.id == id).cloned() {
            let (disk_body, attachments) =
                crate::libraries::backend::email::client::read_draft_with_attachments(&id)
                    .map(|(parsed, files)| (Some(parsed.text), files))
                    .unwrap_or((None, Vec::new()));
            let body = if self.active_mail_id.as_deref() == Some(id.as_str()) {
                self.parsed_email.as_ref().map(|p| p.text.clone())
            } else {
                None
            }
            .or(disk_body)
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
            self.compose_attachments = attachments;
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
            let subj = if crate::libraries::util::starts_with_ignore_case(
                mail.subject.trim_start(),
                "re:",
            ) {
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
}

impl EmailOverlay {
    fn save_current_draft(&self) -> Result<bool, String> {
        let to = &self.compose_to;
        let sub = &self.compose_subject;
        let body = self.compose_body.text();
        if to.is_empty()
            && sub.is_empty()
            && body.trim().is_empty()
            && self.compose_attachments.is_empty()
        {
            crate::dbg_log!("[draft] compose is empty, skipping save");
            return Ok(false);
        }
        crate::dbg_log!(
            "[draft] saving from overlay: to={:?}, subj={:?}, body_len={} attachments={}",
            to,
            sub,
            body.len(),
            self.compose_attachments.len()
        );
        crate::libraries::backend::email::client::save_draft_sync(
            to,
            sub,
            &body,
            &self.compose_attachments,
        )?;
        Ok(true)
    }
}

#[cfg(test)]
mod test_support {
    use crate::libraries::backend::email::client::NativeEnvelope;

    pub(super) fn env(id: &str, subject: &str) -> NativeEnvelope {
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
}

#[cfg(test)]
mod search_delete_tests {
    use super::test_support::env;
    use super::{EmailMessage, EmailOverlay};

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
            restore: Some((0, env("7", "back"))),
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
    use super::test_support::env;
    use super::{EmailEffect, EmailMessage, EmailOverlay};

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
