use chrono::Local;
use iced::Element;
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use super::icon_resolve::{avatar_path_for, resolve_app_icon};
use super::view::{history_row_height, HISTORY_ROW_GAP};
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::AngledHexGeometry;
use crate::libraries::util::contains_ignore_case;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationToast {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub timestamp: String,
    pub is_read: bool,
    pub is_urgent: bool,
    #[serde(default)]
    pub is_resident: bool,
    pub border_color: String,
    #[serde(default = "default_toast_text_color")]
    pub text_color: String,
    #[serde(default)]
    pub avatar_path: Option<String>,
    #[serde(default)]
    pub desktop_entry: Option<String>,
    #[serde(default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub event_id: Option<String>,
    #[serde(skip, default = "Instant::now")]
    pub created_at: Instant,
    #[serde(skip)]
    pub exit_started_at: Option<Instant>,
    /// Start time of the dismiss countdown, or None while the toast waits for
    /// older cards to leave. Only the front toast runs its timer.
    #[serde(skip)]
    pub hold_reset_at: Option<Instant>,
    #[serde(skip)]
    pub slot_shift_start: Option<Instant>,
    /// Slot index the toast was displayed at when the last stack reflow
    /// started. The view interpolates from this slot to the current index so
    /// cards never jump when one or more cards leave the deck.
    #[serde(skip)]
    pub slot_shift_from: Option<f32>,
    #[serde(default)]
    pub tts_summary: String,
    #[serde(default)]
    pub tts_body: String,
    #[serde(default)]
    pub tts_readout: Option<String>,
    /// Name from the friend profile that matched, said instead of a guess.
    #[serde(default)]
    pub tts_sender: Option<String>,
    #[serde(default)]
    pub tts_command: Option<String>,
    #[serde(default)]
    pub tts_pending: bool,
    #[serde(default)]
    pub tts_spoken: bool,
    #[serde(default)]
    pub tts_read_body: bool,
    #[serde(default)]
    pub daemon_pid: u32,
    #[serde(default)]
    pub closed: bool,
}

fn default_toast_text_color() -> String {
    "#f7f700".to_string()
}

#[derive(Debug, Clone)]
pub enum NotifMessage {
    DismissToast(u32),
    ActivateToast(u32),
    InvokeToastAction(u32, String),
    FinishToastActivation {
        id: u32,
        dismiss: bool,
    },
    HistoryActivateSelected,
    FinishHistoryActivation,
    ClearHistory,
    HistorySelect(usize),
    HistorySelectNext,
    HistorySelectPrev,
    HistoryDeleteSelected,
    /// Viewport metrics reported by the history list's scrollable.
    HistoryScrolled {
        offset_from_bottom: f32,
        viewport_height: f32,
        content_height: f32,
    },
}

/// Viewport metrics of the history list, measured from its anchored bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryViewport {
    /// Scroll offset from the bottom of the list (0 = newest row).
    pub offset_from_bottom: f32,
    /// Height of the visible part of the list.
    pub viewport_height: f32,
    /// Total height of the list content.
    pub content_height: f32,
}

/// Position and height of the selected history row inside the list content.
struct HistoryRowGeometry {
    /// Distance from the end of the list to the row's bottom edge.
    bottom_from_end: f32,
    /// Height of the row.
    height: f32,
}

pub struct NotificationOverlay {
    /// Icon resolution cache. Keys are "app_name|desktop_entry" (empty
    /// when desktop_entry is None). First toast per app pays the
    /// stat() lookup cost; subsequent toasts reuse the cached result.
    /// Bounded at 200 entries.
    pub icon_cache: std::collections::HashMap<String, Option<String>>,
    pub active_toasts: Vec<NotificationToast>,
    /// Overflow queue. When `active_toasts` hits the visible limit (4),
    /// new toasts land here instead of evicting the oldest. `tick_toasts`
    /// pulls from the front of this queue whenever an active toast
    /// expires or is dismissed.
    pub pending_toasts: VecDeque<NotificationToast>,
    pub history: Vec<NotificationToast>,
    /// Index into `history` of the selected row (0 = newest).
    pub selected_history_index: Option<usize>,
    /// Latest viewport metrics of the history list. Used to scroll by the
    /// smallest amount that keeps the selected row visible.
    pub history_viewport: Option<HistoryViewport>,
    pub state_reader: super::state::NotifStateReader,
    history_file_sig: Option<(Option<std::time::SystemTime>, u64, u64)>,
    logged_icons: Mutex<HashSet<u32>>,
}

/// Slot reflow animation length, shared by the timer and the view.
pub(super) const TOAST_SLOT_SHIFT_MS: f32 = 200.0;
/// How many toasts can wait for a free slot. 100 lets a 100-notification
/// burst wait its turn instead of dropping the oldest queued toast.
pub const MAX_PENDING_TOASTS: usize = 100;
/// How many toasts can be held while DND is on. Beyond this, the oldest held
/// toast is dropped so the runtime state file cannot grow without a limit.
pub const MAX_HELD_NOTIFS: usize = MAX_PENDING_TOASTS;

/// Append a held toast and return IDs dropped from the front when `held` is
/// already at `cap`.
fn hold_toast_capped(
    held: &mut Vec<NotificationToast>,
    item: NotificationToast,
    cap: usize,
) -> Vec<u32> {
    let cap = cap.max(1);
    let mut dropped = Vec::new();
    while held.len() >= cap {
        dropped.push(held.remove(0).id);
    }
    held.push(item);
    dropped
}

impl Default for NotificationOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationOverlay {
    pub(super) fn should_log_icon(&self, id: u32) -> bool {
        if !crate::debug_enabled() {
            return false;
        }
        let mut guard = match self.logged_icons.lock() {
            Ok(g) => g,
            Err(_) => return true,
        };
        if guard.len() >= 200 {
            guard.clear();
        }
        guard.insert(id)
    }

    fn history_file_sig() -> Option<(Option<std::time::SystemTime>, u64, u64)> {
        crate::libraries::process::file_sig(&Self::history_path())
    }

    pub fn sync_history_from_disk_if_changed(&mut self) {
        if cfg!(test) {
            return;
        }
        let sig = Self::history_file_sig();
        if sig != self.history_file_sig {
            // Keep the selection on the same row when new notifications are
            // prepended or the file is trimmed. Rows can share an id (the
            // daemon reuses ids across restarts), so match on the full entry.
            let previous = self.selected_history_index.and_then(|i| {
                self.history.get(i).map(|t| {
                    (
                        t.id,
                        t.daemon_pid,
                        t.timestamp.clone(),
                        t.summary.clone(),
                        t.body.clone(),
                    )
                })
            });
            let old_index = self.selected_history_index;
            let history = Self::load_history();
            self.selected_history_index = match previous {
                Some((id, pid, timestamp, summary, body)) => history
                    .iter()
                    .position(|t| {
                        t.id == id
                            && t.daemon_pid == pid
                            && t.timestamp == timestamp
                            && t.summary == summary
                            && t.body == body
                    })
                    .or_else(|| {
                        if history.is_empty() {
                            None
                        } else {
                            Some(old_index.unwrap_or(0).min(history.len() - 1))
                        }
                    }),
                None => None,
            };
            self.history = history;
            self.history_file_sig = sig;
        }
    }

    pub fn new() -> Self {
        let history = Self::load_history();
        let history_file_sig = Self::history_file_sig();
        let selected_history_index = (!history.is_empty()).then_some(0);
        Self {
            icon_cache: std::collections::HashMap::new(),
            active_toasts: Vec::new(),
            pending_toasts: VecDeque::new(),
            history,
            selected_history_index,
            history_viewport: None,
            state_reader: super::state::NotifStateReader::new(),
            history_file_sig,
            logged_icons: Mutex::new(HashSet::new()),
        }
    }

    pub fn empty() -> Self {
        Self {
            icon_cache: std::collections::HashMap::new(),
            active_toasts: Vec::new(),
            pending_toasts: VecDeque::new(),
            history: Vec::new(),
            selected_history_index: None,
            history_viewport: None,
            state_reader: super::state::NotifStateReader::new(),
            history_file_sig: None,
            logged_icons: Mutex::new(HashSet::new()),
        }
    }

    fn history_path() -> PathBuf {
        // Keep notification history out of world-readable /tmp (may contain OTPs/URLs).
        crate::libraries::process::cache_path("notification_history.json")
    }

    /// Start a history session on the newest entry, at the bottom.
    pub fn reset_history_session(&mut self) {
        self.selected_history_index = (!self.history.is_empty()).then_some(0);
        self.history_viewport = None;
    }

    /// Geometry of the selected history row inside the list content.
    ///
    /// render_history uses the same row geometry, so the two always agree.
    fn history_row_geometry(
        &self,
        theme: &ShellTheme,
        settings: &ShellSettings,
    ) -> Option<HistoryRowGeometry> {
        let selected = self.selected_history_index?;
        if selected >= self.history.len() {
            return None;
        }

        let (win_w, win_h) = settings.get_window_size("history", 960, 720);
        let hex = AngledHexGeometry::new(win_w, win_h, theme.overlay_cut, theme.overlay_angle);
        let header_inset = hex.inset_at(20.0, 16.0);
        let body_inset = header_inset + 4.0;
        let row_w = win_w - body_inset * 2.0;
        let fs = theme.font_size_overlay as f32;
        let fs_sm = fs * 0.85;
        let icon_size = settings.bar.launcher_icon_size as f32;

        // History is newest-first and renders oldest-first with the newest
        // row at the bottom, so accumulate from the end of the list.
        let mut bottom = 0.0;
        for (i, toast) in self.history.iter().enumerate() {
            let height = history_row_height(toast, row_w, fs, fs_sm, icon_size);
            if i == selected {
                return Some(HistoryRowGeometry {
                    bottom_from_end: bottom,
                    height,
                });
            }
            bottom += height + HISTORY_ROW_GAP;
        }
        None
    }

    /// Scroll offset that keeps the selected history row visible, or None
    /// when the row is already fully visible.
    ///
    /// `step` is the direction the selection moved in history order: positive
    /// is visually up (older rows), negative is visually down (newer rows),
    /// and zero only reveals the row if it is out of view. `render_history`
    /// anchors the list to its bottom, so 0 is the newest row and larger
    /// offsets reach back into older rows. The list scrolls only when the
    /// selected row leaves the viewport, and never moves it to an edge that
    /// is already visible.
    pub fn scroll_offset_to_reveal_selected(
        &mut self,
        step: i32,
        theme: &ShellTheme,
        settings: &ShellSettings,
    ) -> Option<f32> {
        let view = self.history_viewport?;
        let geo = self.history_row_geometry(theme, settings)?;
        let viewport_height = view.viewport_height;
        if viewport_height <= 0.0 {
            return None;
        }
        let max_offset = (view.content_height - viewport_height).max(0.0);
        if max_offset <= 0.0 {
            return None;
        }

        let offset = view.offset_from_bottom.clamp(0.0, max_offset);
        // Row edges measured from the bottom of the content, where the
        // viewport shows [offset, offset + viewport_height].
        let row_bottom = geo.bottom_from_end.max(0.0);
        let row_top = row_bottom + geo.height;
        let visible_top = offset + viewport_height;
        let extends_above = row_top > visible_top + 0.5;
        let extends_below = row_bottom < offset - 0.5;

        let target = if extends_above && (step >= 0 || !extends_below) {
            row_top - viewport_height
        } else if extends_below {
            row_bottom
        } else {
            return None;
        };
        let target = target.clamp(0.0, max_offset);
        if (target - offset).abs() <= 0.5 {
            return None;
        }
        if let Some(v) = self.history_viewport.as_mut() {
            v.offset_from_bottom = target;
        }
        Some(target)
    }

    pub fn load_history() -> Vec<NotificationToast> {
        crate::libraries::process::migrate_cache_file(
            &crate::libraries::process::cache_dir().join("moonbeauty_notification_history.json"),
            &Self::history_path(),
        );
        let path = Self::history_path();
        // Pre-check file size to avoid OOM on oversized history files.
        const MAX_HISTORY_BYTES: u64 = 8 * 1024 * 1024;
        match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_HISTORY_BYTES => {
                eprintln!(
                    "[notif] history file {} bytes exceeds {} cap, resetting",
                    m.len(),
                    MAX_HISTORY_BYTES
                );
                let _ = std::fs::remove_file(&path);
                return Vec::new();
            }
            Ok(_) => {}
            Err(_) => return Vec::new(),
        }
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(mut items) = serde_json::from_str::<Vec<NotificationToast>>(&raw) {
                    // Backfill missing avatar_path entries on load.
                    let mut migrated = false;
                    let mut still_missing = 0;
                    for item in items.iter_mut() {
                        if item.avatar_path.is_some() {
                            continue;
                        }
                        let resolved =
                            resolve_app_icon(&item.app_name, item.desktop_entry.as_deref());

                        if let Some(p) = resolved {
                            crate::dbg_log!(
                                "[notif-migrate] id={} {} → {}",
                                item.id,
                                item.app_name,
                                p
                            );
                            item.avatar_path = Some(p);
                            migrated = true;
                        } else {
                            still_missing += 1;
                        }
                    }
                    if still_missing > 0 && std::env::var_os("MBS_DEBUG").is_some() {
                        eprintln!(
                            "[notif-migrate] {} entries still have no resolvable icon",
                            still_missing
                        );
                    }
                    if migrated {
                        crate::libraries::process::write_json_private(&path, &items);
                    }
                    return items;
                }
            }
        }
        Vec::new()
    }

    fn save_history_immediate(&mut self) {
        if cfg!(test) {
            return;
        }
        let path = Self::history_path();
        crate::libraries::process::write_json_private(&path, &self.history);
        self.history_file_sig = Self::history_file_sig();
    }

    pub fn push_to_history(&mut self, item: NotificationToast) {
        self.sync_history_from_disk_if_changed();
        self.history.insert(0, item);
        if self.history.len() > 80 {
            self.history.truncate(80);
        }
        self.save_history_immediate();
    }

    pub fn oldest_active_toast(&self) -> Option<NotificationToast> {
        self.active_toasts
            .iter()
            .find(|t| t.exit_started_at.is_none())
            .cloned()
    }

    /// Dismiss the front active toast, or the oldest queued toast when every
    /// visible toast is already exiting.
    pub fn dismiss_one(&mut self) -> Option<u32> {
        if let Some(id) = self
            .active_toasts
            .iter()
            .find(|t| t.exit_started_at.is_none())
            .map(|t| t.id)
        {
            self.dismiss_toast_ui(id);
            Some(id)
        } else {
            self.pending_toasts.pop_front().map(|t| t.id)
        }
    }

    /// Remove a notification closed by its client. Returns true when it was
    /// active or queued.
    pub fn close_from_client(&mut self, id: u32) -> bool {
        let was_open_active = self
            .active_toasts
            .iter()
            .any(|t| t.id == id && t.exit_started_at.is_none());
        let before = self.pending_toasts.len();
        self.pending_toasts.retain(|t| t.id != id);
        let was_pending = self.pending_toasts.len() != before;
        if was_open_active {
            self.dismiss_toast_ui(id);
        }
        was_open_active || was_pending
    }

    pub fn push_notification_with_meta(
        &mut self,
        id: u32,
        app_name: &str,
        summary: &str,
        body: &str,
        is_urgent: bool,
        is_resident: bool,
        is_test: bool,
        desktop_entry: Option<&str>,
        actions: Vec<String>,
        room_id: Option<String>,
        event_id: Option<String>,
        settings: &ShellSettings,
    ) -> Vec<u32> {
        // Payloads are pre-capped at NotifServer::notify ingress.
        let dnd = super::state::dnd_active();
        self.active_toasts.retain(|t| t.id != id);
        self.pending_toasts.retain(|t| t.id != id);

        // An empty pattern matches every notification, so a profile with no
        // summary would take every toast (its name, colour, sound and TTS).
        // Skip empty patterns instead. ASCII text is compared in place, so no
        // profile pattern needs a lowercased copy per notification.
        let matched_profile = settings.friend_profiles.iter().find(|p| {
            let prof_summary = p.summary.trim();
            let prof_name = p.name.trim();
            (!prof_summary.is_empty() && contains_ignore_case(summary, prof_summary))
                || (!prof_name.is_empty() && contains_ignore_case(app_name, prof_name))
        });

        if let Some(p) = matched_profile {
            if p.sound && !is_test && !dnd {
                if let Some(path) = &p.sound_path {
                    Self::play_sound(path.clone(), settings.notifications.notif_volume);
                }
            }
        }

        let border_color = if is_urgent {
            "#ff0000".to_string()
        } else if let Some(p) = matched_profile {
            p.color.clone()
        } else {
            settings.overlay.palette.base05.clone()
        };

        let text_color = if is_urgent {
            settings.overlay.palette.base05.clone()
        } else if let Some(p) = matched_profile {
            p.color.clone()
        } else {
            settings.overlay.palette.base05.clone()
        };
        // Icon resolution cache: first toast per (app_name, desktop_entry)
        // pays the stat() cost on NixOS; subsequent toasts are instant.
        let avatar_path: Option<String> = if let Some(p) = matched_profile {
            // Profile matches are highly specific. Resolve them every time.
            // If we cache them under "app_name", Bob will inherit Alice's avatar!
            avatar_path_for(&p.name).or_else(|| resolve_app_icon(app_name, desktop_entry))
        } else {
            let cache_key = format!("{}|{}", app_name, desktop_entry.unwrap_or(""));
            if let Some(cached) = self.icon_cache.get(&cache_key) {
                cached.clone()
            } else {
                let resolved = resolve_app_icon(app_name, desktop_entry);
                // Bounded cache: drop one entry when full. The map keeps no
                // order, so the entry that goes is not the oldest one.
                if self.icon_cache.len() >= 200 {
                    // check-ok: any entry will do, this only bounds the map.
                    if let Some(victim) = self.icon_cache.keys().next().cloned() {
                        self.icon_cache.remove(&victim);
                    }
                }
                self.icon_cache.insert(cache_key, resolved.clone());
                resolved
            }
        };

        let tts_pending = !is_test && matched_profile.map(|p| p.tts).unwrap_or(false);
        let tts_read_body = matched_profile.map(|p| p.read_body).unwrap_or(false);
        let tts_sender = matched_profile
            .map(|p| p.name.trim().to_string())
            .filter(|n| !n.is_empty());
        let mut tts_readout = matched_profile.and_then(|p| p.default_readout.clone());

        // Apply custom content rules if they match the summary or body
        if let Some(p) = matched_profile {
            for rule in &p.content_rules {
                if contains_ignore_case(summary, &rule.pattern)
                    || contains_ignore_case(body, &rule.pattern)
                {
                    tts_readout = Some(rule.readout.clone());
                    break;
                }
            }
        }
        let tts_command = settings.notifications.tts_command.clone();
        crate::dbg_log!(
            "[tts-defer] app={:?} pending={} summary={:?}",
            app_name,
            tts_pending,
            summary,
        );

        let item = NotificationToast {
            id,
            app_name: app_name.to_string(),
            summary: summary.to_string(),
            body: body.to_string(),
            timestamp: Local::now().format("%I:%M %p").to_string(),
            is_read: false,
            is_urgent,
            is_resident,
            border_color,
            text_color,
            avatar_path,
            desktop_entry: desktop_entry.map(|s| s.to_string()),
            actions,
            room_id,
            event_id,
            created_at: Instant::now(),
            exit_started_at: None,
            hold_reset_at: None,
            slot_shift_start: None,
            slot_shift_from: None,
            tts_summary: summary.to_string(),
            tts_body: body.to_string(),
            tts_readout,
            tts_sender,
            tts_command,
            tts_pending,
            tts_spoken: false,
            tts_read_body,
            daemon_pid: std::process::id(),
            closed: false,
        };

        if dnd {
            crate::dbg_log!(
                "[dnd] holding notification back while paused: {:?}",
                summary
            );
            self.push_to_history(item.clone());
            let mut held = super::state::load_held_notifs();
            let dropped = hold_toast_capped(&mut held, item, MAX_HELD_NOTIFS);
            super::state::save_held_notifs(&held);
            crate::dbg_log!("[dnd] total notifications held: {}", held.len());
            return dropped;
        }

        // Route to active if there's room, else to the pending queue.
        // 4 concurrent toasts is the visible limit; the 5th+ wait their
        // turn and are pulled in by `tick_toasts` when a slot frees.
        let mut evicted = Vec::new();
        // A new toast must queue behind older pending ones, even when a slot
        // is free, so old and new notifications never arrive out of order.
        if self.active_toasts.len() < 4 && self.pending_toasts.is_empty() {
            self.active_toasts.push(item.clone());
        } else {
            if self.pending_toasts.len() >= MAX_PENDING_TOASTS {
                if let Some(old) = self.pending_toasts.pop_front() {
                    evicted.push(old.id);
                }
            }
            self.pending_toasts.push_back(item.clone());
            eprintln!(
                "[queue] overflow: {:?} queued (pending={})",
                summary,
                self.pending_toasts.len()
            );
        }

        self.push_to_history(item);
        evicted
    }

    /// Insert held toasts released from DND into the active and pending
    /// queues. Returns the IDs dropped because the pending queue was full.
    pub fn release_held_toasts(&mut self, held: Vec<NotificationToast>) -> Vec<u32> {
        let now = Instant::now();
        let mut dropped = Vec::new();
        for mut item in held {
            item.created_at = now;
            item.hold_reset_at = None;
            item.exit_started_at = None;
            item.slot_shift_start = None;
            item.slot_shift_from = None;
            if self.active_toasts.len() < 4 && self.pending_toasts.is_empty() {
                self.active_toasts.push(item);
            } else {
                if self.pending_toasts.len() >= MAX_PENDING_TOASTS {
                    if let Some(old) = self.pending_toasts.pop_front() {
                        dropped.push(old.id);
                    }
                }
                self.pending_toasts.push_back(item);
            }
        }
        dropped
    }

    pub fn play_sound(path: String, volume: u32) {
        std::thread::spawn(move || {
            if let Ok((mut child, _tool)) =
                crate::libraries::backend::audio::spawn_audio_player(&path, volume)
            {
                let _ = child.wait();
            }
        });
    }

    /// Advance toast timers. Returns the IDs of toasts that just timed out
    /// so the caller can emit `NotificationClosed`.
    pub fn tick_toasts(&mut self, hold_duration_sec: u64, volume: u32) -> Vec<u32> {
        let hold_limit = std::time::Duration::from_secs(hold_duration_sec.max(1));
        let exit_duration = std::time::Duration::from_millis(300);
        let now = Instant::now();

        // Remember where each card sits right now (mid-shift included) so
        // survivors can animate from their real position after a removal.
        let old_slots: Vec<(u32, f32)> = self
            .active_toasts
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let current = i as f32;
                let from = t.slot_shift_from.unwrap_or(current);
                let progress = t
                    .slot_shift_start
                    .map(|s| (s.elapsed().as_millis() as f32 / TOAST_SLOT_SHIFT_MS).min(1.0))
                    .unwrap_or(1.0);
                let ease = 1.0 - (1.0 - progress).powi(3);
                (t.id, current + (from - current) * (1.0 - ease))
            })
            .collect();

        let mut removed_count = 0usize;
        self.active_toasts.retain(|t| {
            // Do not skip is_urgent here so explicitly dismissed urgent toasts
            // finish their exit animation and get removed.
            match t.exit_started_at {
                Some(start) => {
                    if start.elapsed() < exit_duration {
                        true
                    } else {
                        removed_count += 1;
                        false
                    }
                }
                None => true,
            }
        });

        if removed_count > 0 {
            let now = Instant::now();
            for (i, t) in self.active_toasts.iter_mut().enumerate() {
                let Some(&(_, old_slot)) = old_slots.iter().find(|(id, _)| *id == t.id) else {
                    continue;
                };
                let new_slot = i as f32;
                // Survivors keep their own hold timers; only the new front
                // toast starts a fresh timer (below). Animate each survivor
                // from the slot it was showing; a card whose index did not
                // change must stay still (dismissing a newer toast used to
                // jump the older ones up by one peek).
                if (old_slot - new_slot).abs() > 0.001 {
                    t.slot_shift_from = Some(old_slot);
                    t.slot_shift_start = Some(now);
                }
            }

            // One queued toast replaces each toast that left, at the top slot.
            // This keeps the stack full and moves it in one smooth cycle
            // instead of refilling four at once when the stack drains.
            // Reset created_at so the promoted toast's slide-in animation
            // starts now; leave hold_reset_at empty so its dismiss timer waits
            // until it reaches the front.
            for _ in 0..removed_count {
                let Some(mut next) = self.pending_toasts.pop_front() else {
                    break;
                };
                next.created_at = now;
                next.hold_reset_at = None;
                next.exit_started_at = None;
                next.slot_shift_start = None;
                next.slot_shift_from = None;
                eprintln!(
                    "[queue] promoting queued toast to active: {:?}",
                    next.summary
                );
                self.active_toasts.push(next);
            }
        }

        // Only the oldest, topmost card runs a dismiss timer. Newer cards wait
        // until every older card is removed; their timer starts fresh on the
        // tick that removes the front card. An urgent or resident front card
        // never auto-dismisses, so it holds the cards behind it until it is
        // dismissed.
        let mut expired = Vec::new();
        if let Some(front) = self.active_toasts.first_mut() {
            if front.exit_started_at.is_none() && !front.is_urgent && !front.is_resident {
                if front.hold_reset_at.is_none() {
                    front.hold_reset_at = Some(now);
                }
                if front
                    .hold_reset_at
                    .is_some_and(|start| start.elapsed() >= hold_limit)
                {
                    front.exit_started_at = Some(now);
                    expired.push(front.id);
                }
            }
        }

        let front_id = self
            .active_toasts
            .iter()
            .filter(|t| t.exit_started_at.is_none() && t.tts_pending && !t.tts_spoken)
            .min_by_key(|t| t.created_at)
            .map(|t| t.id);
        if let Some(fid) = front_id {
            let payload = if let Some(t) = self.active_toasts.iter_mut().find(|t| t.id == fid) {
                if t.tts_pending && !t.tts_spoken {
                    t.tts_spoken = true;
                    Some((
                        t.app_name.clone(),
                        t.tts_summary.clone(),
                        t.tts_body.clone(),
                        t.tts_readout.clone(),
                        t.tts_sender.clone(),
                        t.tts_command.clone(),
                        t.tts_read_body,
                    ))
                } else {
                    None
                }
            } else {
                None
            };
            if let Some((a, s, b, r, name, c, read_body)) = payload {
                crate::dbg_log!("[tts-fire] id={} app={:?}", fid, a);
                super::tts::speak_tts(
                    &a,
                    &s,
                    &b,
                    r.as_deref(),
                    name.as_deref(),
                    c,
                    volume,
                    read_body,
                );
            }
        }
        expired
    }

    pub fn has_animating_toasts(&self, settings: &ShellSettings) -> bool {
        let slide_ms = if settings.notifications.notif_slide_in_ms == 0 {
            250_u128
        } else {
            settings.notifications.notif_slide_in_ms.max(50) as u128
        };
        let enter_ms = slide_ms + settings.notifications.notif_drop_pause_ms as u128 + 260;
        self.active_toasts.iter().any(|t| {
            t.exit_started_at.is_some()
                || t.created_at.elapsed().as_millis() < enter_ms
                || t.slot_shift_start
                    .is_some_and(|s| s.elapsed().as_millis() < TOAST_SLOT_SHIFT_MS as u128 + 20)
        })
    }

    pub fn dismiss_toast_ui(&mut self, id: u32) {
        let now = Instant::now();
        for t in self.active_toasts.iter_mut() {
            if t.id == id && t.exit_started_at.is_none() {
                t.exit_started_at = Some(now);
            }
        }
    }

    pub fn mark_history_closed(&mut self, id: u32) {
        self.sync_history_from_disk_if_changed();
        let pid = std::process::id();
        let mut changed = false;
        for h in self.history.iter_mut() {
            if h.id == id && h.daemon_pid == pid && !h.closed {
                h.closed = true;
                changed = true;
            }
        }
        if changed {
            self.save_history_immediate();
        }
    }

    /// Move the history selection by `step` places in array order.
    /// History is stored newest-first, so -1 is visually down (newer)
    /// and +1 is visually up (older). A missing selection starts at the
    /// end the step moves away from.
    fn step_selection(&mut self, step: i32) {
        let Some(last) = self.history.len().checked_sub(1) else {
            self.selected_history_index = None;
            return;
        };
        let pos = match self.selected_history_index {
            Some(i) => (i as i32 + step).clamp(0, last as i32) as usize,
            None if step < 0 => 0,
            None => last,
        };
        self.selected_history_index = Some(pos);
    }

    pub fn update(&mut self, message: NotifMessage) {
        match message {
            NotifMessage::DismissToast(id) => {
                self.dismiss_toast_ui(id);
            }
            NotifMessage::ActivateToast(id) | NotifMessage::InvokeToastAction(id, _) => {
                self.dismiss_toast_ui(id);
            }
            NotifMessage::FinishToastActivation { id, dismiss } => {
                if dismiss {
                    self.dismiss_toast_ui(id);
                }
            }
            NotifMessage::ClearHistory => {
                self.history.clear();
                self.pending_toasts.clear();
                self.selected_history_index = None;
                self.save_history_immediate();
                if let Ok(mut g) = self.logged_icons.lock() {
                    g.clear();
                }
            }
            NotifMessage::HistorySelect(index) => {
                if index < self.history.len() {
                    self.selected_history_index = Some(index);
                }
            }
            NotifMessage::HistorySelectNext => self.step_selection(-1),
            NotifMessage::HistorySelectPrev => self.step_selection(1),
            NotifMessage::HistoryDeleteSelected => {
                if let Some(index) = self
                    .selected_history_index
                    .filter(|&index| index < self.history.len())
                {
                    self.history.remove(index);
                    self.save_history_immediate();
                    self.selected_history_index = if self.history.is_empty() {
                        None
                    } else {
                        Some(index.min(self.history.len() - 1))
                    };
                }
            }
            NotifMessage::HistoryScrolled {
                offset_from_bottom,
                viewport_height,
                content_height,
            } => {
                self.history_viewport = Some(HistoryViewport {
                    offset_from_bottom,
                    viewport_height,
                    content_height,
                });
            }
            NotifMessage::HistoryActivateSelected | NotifMessage::FinishHistoryActivation => {}
        }
    }

    pub fn view_toasts<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &'a ShellSettings,
    ) -> Element<'a, NotifMessage> {
        super::view::render_toasts(self, theme, settings)
    }

    pub fn view_history<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &ShellSettings,
    ) -> Element<'a, NotifMessage> {
        super::view::render_history(self, theme, settings)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        hold_toast_capped, HistoryViewport, NotifMessage, NotificationOverlay, NotificationToast,
        MAX_HELD_NOTIFS, MAX_PENDING_TOASTS,
    };
    use crate::libraries::config::{ShellSettings, ShellTheme};
    use std::time::Instant;

    fn toast(id: u32) -> NotificationToast {
        NotificationToast {
            id,
            app_name: "TestApp".into(),
            summary: format!("Summary {}", id),
            body: "Body".into(),
            timestamp: "12:00 PM".into(),
            is_read: false,
            is_urgent: false,
            is_resident: false,
            border_color: "#f7f700".into(),
            text_color: "#f7f700".into(),
            avatar_path: None,
            desktop_entry: None,
            actions: Vec::new(),
            room_id: None,
            event_id: None,
            created_at: Instant::now(),
            exit_started_at: None,
            hold_reset_at: None,
            slot_shift_start: None,
            slot_shift_from: None,
            tts_summary: String::new(),
            tts_body: String::new(),
            tts_readout: None,
            tts_sender: None,
            tts_command: None,
            tts_pending: false,
            tts_spoken: false,
            tts_read_body: false,
            daemon_pid: 0,
            closed: false,
        }
    }

    #[test]
    fn push_to_history_truncates_at_80() {
        let mut ov = NotificationOverlay::empty();
        for id in 1..=85 {
            ov.push_to_history(toast(id));
        }
        assert_eq!(ov.history.len(), 80);
        assert_eq!(ov.history.first().unwrap().id, 85);
        assert_eq!(ov.history.last().unwrap().id, 6);
    }

    #[test]
    fn oldest_active_toast_returns_front_non_exiting_toast() {
        let mut ov = NotificationOverlay::empty();
        ov.active_toasts.push(toast(10));
        ov.active_toasts.push(toast(20));
        ov.active_toasts.push(toast(30));
        assert_eq!(ov.oldest_active_toast().unwrap().id, 10);

        ov.active_toasts[0].exit_started_at = Some(Instant::now());
        assert_eq!(ov.oldest_active_toast().unwrap().id, 20);
    }

    #[test]
    fn tick_expires_one_due_toast_at_a_time() {
        let mut ov = NotificationOverlay::empty();
        let old = Instant::now() - std::time::Duration::from_secs(10);
        for id in [1, 2, 3] {
            let mut t = toast(id);
            t.created_at = old;
            ov.active_toasts.push(t);
        }
        // First tick starts only the front timer, even with old created_at.
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert!(ov.active_toasts[0].hold_reset_at.is_some());
        assert!(ov.active_toasts[1].hold_reset_at.is_none());
        assert!(ov.active_toasts[2].hold_reset_at.is_none());

        ov.active_toasts[0].hold_reset_at = Some(old);
        assert_eq!(ov.tick_toasts(5, 0), vec![1]);
        assert!(ov.active_toasts[0].exit_started_at.is_some());
        assert!(ov.active_toasts[1].hold_reset_at.is_none());

        ov.active_toasts[0].exit_started_at =
            Some(Instant::now() - std::time::Duration::from_millis(400));
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert_eq!(ov.active_toasts.len(), 2);
        assert!(ov.active_toasts[0].hold_reset_at.is_some());
        assert!(ov.active_toasts[1].hold_reset_at.is_none());

        ov.active_toasts[0].hold_reset_at = Some(old);
        assert_eq!(ov.tick_toasts(5, 0), vec![2]);
        assert!(ov.active_toasts[1].hold_reset_at.is_none());
    }

    #[test]
    fn newer_toasts_wait_for_the_front_toast_before_their_timer_starts() {
        let mut ov = NotificationOverlay::empty();
        let old = Instant::now() - std::time::Duration::from_secs(10);
        for id in [1, 2] {
            ov.active_toasts.push(toast(id));
        }
        ov.active_toasts[0].created_at = old;
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert!(ov.active_toasts[0].hold_reset_at.is_some());
        assert!(ov.active_toasts[1].hold_reset_at.is_none());

        // While the front card exits, the next timer stays stopped.
        ov.active_toasts[0].hold_reset_at = Some(old);
        assert_eq!(ov.tick_toasts(5, 0), vec![1]);
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert!(ov.active_toasts[1].hold_reset_at.is_none());

        // It starts fresh only on the tick that removes the front card.
        ov.active_toasts[0].exit_started_at =
            Some(Instant::now() - std::time::Duration::from_millis(400));
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert_eq!(ov.active_toasts.len(), 1);
        let started = ov.active_toasts[0].hold_reset_at.unwrap();
        assert!(started.elapsed().as_millis() < 50);
        assert!(ov.tick_toasts(5, 0).is_empty());
    }

    #[test]
    fn urgent_front_toast_holds_the_timers_behind_it() {
        let mut ov = NotificationOverlay::empty();
        let old = Instant::now() - std::time::Duration::from_secs(10);
        let mut urgent = toast(1);
        urgent.is_urgent = true;
        urgent.created_at = old;
        let mut normal = toast(2);
        normal.created_at = old;
        ov.active_toasts.push(urgent);
        ov.active_toasts.push(normal);

        // The urgent card stays, and the normal card behind it waits.
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert!(ov.active_toasts[0].exit_started_at.is_none());
        assert!(ov.active_toasts[1].exit_started_at.is_none());
        assert!(ov.active_toasts[1].hold_reset_at.is_none());

        // While the urgent card slides out, the next timer stays stopped.
        ov.active_toasts[0].exit_started_at = Some(Instant::now());
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert!(ov.active_toasts[1].hold_reset_at.is_none());

        // Once the urgent card is removed, the normal timer starts fresh.
        ov.active_toasts[0].exit_started_at =
            Some(Instant::now() - std::time::Duration::from_millis(400));
        let before = Instant::now();
        assert!(ov.tick_toasts(5, 0).is_empty());
        assert_eq!(ov.active_toasts.len(), 1);
        assert!(ov.active_toasts[0].exit_started_at.is_none());
        let started = ov.active_toasts[0].hold_reset_at.unwrap();
        assert!(started >= before);
        // The old created_at does not shorten the fresh timer.
        assert!(ov.tick_toasts(5, 0).is_empty());
    }

    #[test]
    fn removing_a_toast_starts_the_next_timer_without_resetting_created_at() {
        let mut ov = NotificationOverlay::empty();
        let mut exiting = toast(1);
        exiting.exit_started_at = Some(Instant::now() - std::time::Duration::from_millis(400));
        let mut other = toast(2);
        other.created_at = Instant::now() - std::time::Duration::from_secs(4);
        other.hold_reset_at = None;
        ov.active_toasts.push(exiting);
        ov.active_toasts.push(other);
        let before = ov.active_toasts[1].created_at;

        ov.tick_toasts(5, 0);
        assert_eq!(ov.active_toasts.len(), 1);
        assert_eq!(ov.active_toasts[0].id, 2);
        assert_eq!(ov.active_toasts[0].created_at, before);
        let started = ov.active_toasts[0].hold_reset_at.unwrap();
        assert!(started.elapsed().as_millis() < 50);
        // The old created_at does not shorten the fresh hold timer.
        assert!(ov.tick_toasts(5, 0).is_empty());
    }

    #[test]
    fn dismiss_one_falls_back_to_the_pending_queue() {
        let mut ov = NotificationOverlay::empty();
        let mut exiting = toast(1);
        exiting.exit_started_at = Some(Instant::now());
        ov.active_toasts.push(exiting);
        ov.pending_toasts.push_back(toast(2));
        ov.pending_toasts.push_back(toast(3));

        assert_eq!(ov.dismiss_one(), Some(2));
        assert_eq!(ov.pending_toasts.len(), 1);

        ov.active_toasts.clear();
        assert_eq!(ov.dismiss_one(), Some(3));
        assert!(ov.pending_toasts.is_empty());
    }

    #[test]
    fn removing_several_toasts_animates_survivors_from_their_old_slots() {
        let mut ov = NotificationOverlay::empty();
        let old = Instant::now() - std::time::Duration::from_secs(10);
        for id in [1, 2] {
            let mut t = toast(id);
            t.created_at = old;
            ov.active_toasts.push(t);
        }
        ov.active_toasts.push(toast(3));
        ov.active_toasts.push(toast(4));
        let done_exit = Instant::now() - std::time::Duration::from_millis(400);
        ov.active_toasts[0].exit_started_at = Some(done_exit);
        ov.active_toasts[1].exit_started_at = Some(done_exit);

        ov.tick_toasts(5, 0);

        assert_eq!(ov.active_toasts.len(), 2);
        assert_eq!(ov.active_toasts[0].id, 3);
        assert_eq!(ov.active_toasts[1].id, 4);
        assert_eq!(ov.active_toasts[0].slot_shift_from, Some(2.0));
        assert_eq!(ov.active_toasts[1].slot_shift_from, Some(3.0));
        assert!(ov.active_toasts[0].slot_shift_start.is_some());
        assert!(ov.active_toasts[1].slot_shift_start.is_some());
    }

    #[test]
    fn removing_a_newer_toast_keeps_older_cards_still() {
        let mut ov = NotificationOverlay::empty();
        for id in 1..=3 {
            ov.active_toasts.push(toast(id));
        }
        ov.active_toasts[2].exit_started_at =
            Some(Instant::now() - std::time::Duration::from_millis(400));

        ov.tick_toasts(5, 0);

        assert_eq!(ov.active_toasts.len(), 2);
        assert!(ov.active_toasts.iter().all(|t| t.slot_shift_from.is_none()));
        assert!(ov
            .active_toasts
            .iter()
            .all(|t| t.slot_shift_start.is_none()));
    }

    #[test]
    fn removing_one_toast_promotes_one_from_pending() {
        let mut ov = NotificationOverlay::empty();
        for id in 1..=4 {
            ov.active_toasts.push(toast(id));
        }
        for id in 5..=8 {
            ov.pending_toasts.push_back(toast(id));
        }
        ov.active_toasts[0].exit_started_at =
            Some(Instant::now() - std::time::Duration::from_millis(400));

        ov.tick_toasts(5, 0);

        let ids: Vec<u32> = ov.active_toasts.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![2, 3, 4, 5]);
        assert_eq!(ov.pending_toasts.len(), 3);
        assert_eq!(ov.pending_toasts[0].id, 6);
        let promoted = ov.active_toasts.last().unwrap();
        assert!(promoted.created_at.elapsed().as_millis() < 50);
        assert!(promoted.hold_reset_at.is_none());
        assert!(promoted.slot_shift_from.is_none());
    }

    #[test]
    fn removing_a_toast_promotes_while_another_is_still_exiting() {
        let mut ov = NotificationOverlay::empty();
        for id in 1..=4 {
            ov.active_toasts.push(toast(id));
        }
        for id in 5..=6 {
            ov.pending_toasts.push_back(toast(id));
        }
        let done_exit = Instant::now() - std::time::Duration::from_millis(400);
        ov.active_toasts[0].exit_started_at = Some(done_exit);
        ov.active_toasts[1].exit_started_at = Some(Instant::now());

        ov.tick_toasts(5, 0);

        let ids: Vec<u32> = ov.active_toasts.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![2, 3, 4, 5]);
        assert!(ov.active_toasts[0].exit_started_at.is_some());
        assert_eq!(ov.pending_toasts.len(), 1);
        assert_eq!(ov.pending_toasts[0].id, 6);
    }

    #[test]
    fn closing_an_open_notification_reports_it_once() {
        let mut ov = NotificationOverlay::empty();
        ov.active_toasts.push(toast(1));
        ov.pending_toasts.push_back(toast(2));

        assert!(ov.close_from_client(1));
        assert!(!ov.close_from_client(1));
        assert!(ov.close_from_client(2));
        assert!(!ov.close_from_client(2));
    }

    #[test]
    fn held_toasts_are_capped_and_keep_the_newest() {
        let mut held = Vec::new();
        for id in 1..=(MAX_HELD_NOTIFS as u32 + 2) {
            let dropped = hold_toast_capped(&mut held, toast(id), MAX_HELD_NOTIFS);
            if id <= MAX_HELD_NOTIFS as u32 {
                assert!(dropped.is_empty());
            } else {
                assert_eq!(dropped, vec![id - MAX_HELD_NOTIFS as u32]);
            }
        }
        assert_eq!(held.len(), MAX_HELD_NOTIFS);
        assert_eq!(held.first().unwrap().id, 3);
        assert_eq!(held.last().unwrap().id, MAX_HELD_NOTIFS as u32 + 2);
    }

    #[test]
    fn releasing_held_toasts_fills_active_then_pending_and_drops_oldest_pending() {
        let mut ov = NotificationOverlay::empty();
        let mut held: Vec<_> = (1..=3).map(toast).collect();
        for item in &mut held {
            item.hold_reset_at = Some(Instant::now());
            item.exit_started_at = Some(Instant::now());
            item.slot_shift_start = Some(Instant::now());
            item.slot_shift_from = Some(1.0);
        }
        assert!(ov.release_held_toasts(held).is_empty());
        let active_ids: Vec<u32> = ov.active_toasts.iter().map(|t| t.id).collect();
        assert_eq!(active_ids, vec![1, 2, 3]);
        assert!(ov.active_toasts.iter().all(|t| t.exit_started_at.is_none()
            && t.hold_reset_at.is_none()
            && t.slot_shift_start.is_none()
            && t.slot_shift_from.is_none()));

        let mut full = NotificationOverlay::empty();
        for id in 10..=13 {
            full.active_toasts.push(toast(id));
        }
        for id in 20..(20 + MAX_PENDING_TOASTS as u32) {
            full.pending_toasts.push_back(toast(id));
        }
        let dropped = full.release_held_toasts(vec![toast(100), toast(101)]);
        assert_eq!(dropped, vec![20, 21]);
        assert_eq!(full.pending_toasts.len(), MAX_PENDING_TOASTS);
        assert_eq!(full.pending_toasts.front().unwrap().id, 22);
        assert_eq!(full.pending_toasts.back().unwrap().id, 101);
        assert_eq!(full.active_toasts.len(), 4);
    }

    fn history_overlay(count: u32) -> NotificationOverlay {
        let mut ov = NotificationOverlay::empty();
        // History is newest-first; the last row renders at the bottom.
        for id in (1..=count).rev() {
            ov.history.push(toast(id));
        }
        ov
    }

    #[test]
    fn reset_history_session_selects_newest_entry() {
        let mut ov = history_overlay(10);
        ov.selected_history_index = Some(4);
        ov.history_viewport = Some(HistoryViewport {
            offset_from_bottom: 120.0,
            viewport_height: 400.0,
            content_height: 900.0,
        });

        ov.reset_history_session();

        assert_eq!(ov.selected_history_index, Some(0));
        assert!(ov.history_viewport.is_none());
    }

    #[test]
    fn history_arrow_steps_scroll_only_when_selection_leaves_viewport() {
        let settings = ShellSettings::default();
        let theme = ShellTheme::from_settings(&settings);
        let mut ov = history_overlay(20);
        ov.selected_history_index = Some(0);
        let geo = ov.history_row_geometry(&theme, &settings).unwrap();
        let row_height = geo.height;
        let content_height = 20.0 * row_height + 19.0 * super::HISTORY_ROW_GAP;
        let viewport_height = row_height * 3.0;
        ov.history_viewport = Some(HistoryViewport {
            offset_from_bottom: 0.0,
            viewport_height,
            content_height,
        });

        // The row above the newest one is already visible: moving to it
        // must leave the list where it is.
        ov.update(NotifMessage::HistorySelectPrev);
        assert_eq!(ov.selected_history_index, Some(1));
        assert!(ov
            .scroll_offset_to_reveal_selected(1, &theme, &settings)
            .is_none());

        // Keep moving up until the selected row's top would leave the top
        // edge of the viewport. Only then must the list scroll.
        let mut scrolled = None;
        for _ in 0..10 {
            ov.update(NotifMessage::HistorySelectPrev);
            if let Some(y) = ov.scroll_offset_to_reveal_selected(1, &theme, &settings) {
                scrolled = Some(y);
                break;
            }
        }
        let y = scrolled.expect("list should scroll once the row leaves the top");
        let geo = ov.history_row_geometry(&theme, &settings).unwrap();
        let row_top_from_bottom = geo.bottom_from_end + geo.height;
        assert!((y + viewport_height - row_top_from_bottom).abs() < 0.01);
        assert_eq!(ov.history_viewport.unwrap().offset_from_bottom, y);

        // Stepping back down through rows that are still visible does not
        // scroll the list again.
        ov.update(NotifMessage::HistorySelectNext);
        assert!(ov
            .scroll_offset_to_reveal_selected(-1, &theme, &settings)
            .is_none());
    }

    #[test]
    fn history_navigation_steps_through_rows_with_duplicate_ids() {
        let mut ov = NotificationOverlay::empty();
        // The same id on several rows, as after a daemon restart.
        for _ in 0..5 {
            ov.history.push(toast(7));
        }
        ov.selected_history_index = Some(0);
        for expected in 1..=4 {
            ov.update(NotifMessage::HistorySelectPrev);
            assert_eq!(ov.selected_history_index, Some(expected));
        }
        // Clamps at the oldest row instead of bouncing back to the first id.
        ov.update(NotifMessage::HistorySelectPrev);
        assert_eq!(ov.selected_history_index, Some(4));

        // Deleting removes only the selected row.
        ov.update(NotifMessage::HistoryDeleteSelected);
        assert_eq!(ov.history.len(), 4);
        assert_eq!(ov.selected_history_index, Some(3));
    }

    #[test]
    fn history_scroll_message_updates_viewport_metrics() {
        let mut ov = history_overlay(5);
        ov.update(NotifMessage::HistoryScrolled {
            offset_from_bottom: 45.0,
            viewport_height: 300.0,
            content_height: 800.0,
        });
        assert_eq!(
            ov.history_viewport,
            Some(HistoryViewport {
                offset_from_bottom: 45.0,
                viewport_height: 300.0,
                content_height: 800.0,
            })
        );
    }
}
