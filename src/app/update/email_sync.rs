use super::*;

impl MoonBeautyApp {
    pub(crate) fn handle_tick_email_sync(&mut self) -> Command<Message> {
        // Only the primary bar and the standalone email overlay sync IMAP.
        // The notif-surface and the extra bars show no email and duplicating
        // the sync only multiplies IMAP traffic and log noise.
        if self.is_notif_surface || self.is_bar_sibling {
            return Command::none();
        }
        if moonbeauty::libraries::backend::email::client::config_exists() {
            moonbeauty::dbg_log!("[sync] Boot/Timer triggered email sync");
            let folder = "INBOX".to_string();
            return Command::perform(
                async move {
                    let old_envs =
                        moonbeauty::libraries::backend::email::client::load_index(&folder);
                    if let Ok(new_envs) =
                        moonbeauty::libraries::backend::email::client::fetch_from_network(&folder)
                            .await
                    {
                        let old_ids: std::collections::HashSet<&str> =
                            old_envs.iter().map(|e| e.id.as_str()).collect();
                        let has_new = new_envs.iter().any(|e| !old_ids.contains(e.id.as_str()));
                        if has_new || new_envs.len() != old_envs.len() {
                            // If a delete (or the overlay window) rewrote the
                            // index while this fetch was in flight, the result
                            // predates that change. Writing it would resurrect
                            // rows the user just deleted.
                            let current =
                                moonbeauty::libraries::backend::email::client::load_index(&folder);
                            let index_unchanged = current
                                .iter()
                                .map(|e| e.id.as_str())
                                .eq(old_envs.iter().map(|e| e.id.as_str()));
                            if index_unchanged {
                                moonbeauty::libraries::backend::email::client::save_index(
                                    &folder, &new_envs,
                                );
                                if has_new {
                                    moonbeauty::libraries::backend::email::client::sync_bodies_background(
                                        folder,
                                    )
                                    .await;
                                }
                                return Ok::<_, String>((old_envs, new_envs));
                            }
                            if std::env::var_os("MBS_DEBUG").is_some() {
                                eprintln!("[sync] index changed during fetch; keeping local list");
                            }
                            // Do not notify for rows that were not saved: the
                            // user changed the list while this fetch ran.
                            return Ok((old_envs.clone(), old_envs));
                        }
                        Ok::<_, String>((old_envs, new_envs))
                    } else {
                        Err("fetch failed".into())
                    }
                },
                |res| match res {
                    Ok((old, new)) => Message::EmailSyncedWithDiff(old, new),
                    Err(_) => Message::EmailSynced,
                },
            );
        }

        Command::none()
    }

    pub(crate) fn handle_email_synced_with_diff(
        &mut self,
        old: Vec<moonbeauty::libraries::backend::email::client::NativeEnvelope>,
        new: Vec<moonbeauty::libraries::backend::email::client::NativeEnvelope>,
    ) -> Command<Message> {
        moonbeauty::dbg_log!(
            "[sync] EmailSyncedWithDiff: old={} new={}",
            old.len(),
            new.len()
        );

        let old_ids: std::collections::HashSet<String> = old.iter().map(|e| e.id.clone()).collect();
        if !new.iter().any(|env| !old_ids.contains(&env.id)) {
            return Command::none();
        }

        // Cross-process dedup file: prevent two processes from notifying the
        // same email. Hold an advisory lock across the whole read-notify-write
        // so both processes cannot pass the check at once.
        let dedup_path = crate::libraries::process::runtime_dir().join("mbs-email-notified.txt");
        let lock_path = dedup_path.with_extension("lock");
        let _dedup_lock = match crate::libraries::process::lock_file_exclusive(&lock_path) {
            Ok(file) => Some(file),
            Err(e) => {
                crate::dbg_log!("[sync] dedup lock failed: {}", e);
                None
            }
        };
        let mut notified: std::collections::HashSet<String> = std::fs::read_to_string(&dedup_path)
            .ok()
            .map(|s| {
                s.lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        for env in new {
            if !old_ids.contains(&env.id) && !notified.contains(&env.id) {
                crate::dbg_log!("[sync] New email from {}: {}", env.sender, env.subject);

                // Visual notification
                moonbeauty::libraries::util::notify("Email", &env.sender, &env.subject);

                // Spoken announcement, unless Do Not Disturb is on.
                if !moonbeauty::overlays::notifications::state::dnd_active() {
                    moonbeauty::overlays::notifications::tts::speak_tts(
                        "Email",
                        &env.sender,
                        &env.subject,
                        Some("New email from {sender}: {body}"),
                        None,
                        self.settings.notifications.tts_command.clone(),
                        self.settings.notifications.notif_volume,
                        self.settings.notifications.notif_tts_read_body,
                    );
                }

                notified.insert(env.id.clone());
            }
        }

        // Persist dedup list (cap at 200 most recent). IMAP UIDs grow over
        // time, so keep the largest ids instead of the alphabetically first.
        let mut sorted: Vec<_> = notified.into_iter().collect();
        sorted.sort_by_key(|id| id.parse::<u64>().unwrap_or(0));
        let keep_from = sorted.len().saturating_sub(200);
        sorted.drain(..keep_from);
        let _ = moonbeauty::libraries::process::atomic_write_private(
            &dedup_path,
            sorted.join("\n").as_bytes(),
        );

        Command::none()
    }
}
