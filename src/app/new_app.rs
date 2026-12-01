use super::*;

impl MoonBeautyShellApp {
    pub fn new_app() -> (Self, Command<Message>) {
        moonbeauty::libraries::process::tighten_existing_runtime_state();
        moonbeauty::libraries::process::prune_standalone_logs();
        let args: Vec<String> = std::env::args().collect();
        let standalone_target = detect_standalone_overlay(&args);

        let is_notif_surface = detect_notif_surface(&args);
        let is_standalone = standalone_target.is_some();
        let settings = ShellSettings::load();
        let tray_width_px = settings.tray_width as f32;
        eprintln!(
            "[startup] tray_width={} tray_timeout={}s",
            settings.tray_width, settings.tray_timeout_sec
        );
        let theme = ShellTheme::from_settings(&settings);

        let (ipc_tx, ipc_rx) = tokio::sync::mpsc::unbounded_channel::<IpcCommand>();
        let _ = crate::app::subscription::IPC_RX
            .set(std::sync::Arc::new(tokio::sync::Mutex::new(ipc_rx)));
        if standalone_target.is_none() && !is_notif_surface {
            std::thread::spawn(move || {
                use std::io::Read;
                use std::os::unix::net::UnixListener;
                let path = moonbeauty::libraries::ipc::get_socket_path();
                let _ = std::fs::remove_file(&path);
                let listener = match UnixListener::bind(&path) {
                    Ok(l) => {
                        eprintln!("[ipc] listener bound (sync thread)");
                        l
                    }
                    Err(e) => {
                        eprintln!("[ipc] bind failed: {e}");
                        return;
                    }
                };
                loop {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // 1s timeout bounds per-connection accept-loop blocking.
                            let _ =
                                stream.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                            // Cap IPC read at 4 MB.
                            let mut buf = Vec::new();
                            let mut limited = std::io::Read::take(&mut stream, 4 * 1024 * 1024);
                            if let Err(e) = limited.read_to_end(&mut buf) {
                                eprintln!("[ipc] read error: {e}");
                                continue;
                            }
                            match serde_json::from_slice::<IpcCommand>(&buf) {
                                Ok(cmd) => {
                                    eprintln!("[ipc] accepted: {:?}", cmd);
                                    if ipc_tx.send(cmd).is_err() {
                                        eprintln!("[ipc] channel closed");
                                        break;
                                    }
                                }
                                Err(e) => eprintln!("[ipc] deserialize error: {e}"),
                            }
                        }
                        Err(e) => eprintln!("[ipc] accept error: {e}"),
                    }
                }
            });
        }

        // ── TTY return watcher ──
        // Sway drops layer surfaces on TTY switch and does not recreate
        // them on return. The bar cannot recreate its own surface from
        // inside iced_layershell, so exit cleanly on return-to-desktop
        // and let systemd's Restart=always (or --restart-bar for
        // non-systemd launches) bring up a fresh bar with new surfaces.
        //
        // The lockscreen coordinator has its own TTY watcher and
        // respawns its children independently. When the bar exits and
        // systemd restarts it, the coordinator survives as an orphan
        // and keeps the lockscreen up.
        if !is_standalone && !is_notif_surface {
            std::thread::spawn(|| {
                let read_tty = || {
                    std::fs::read_to_string("/sys/class/tty/tty0/active")
                        .ok()
                        .map(|s| s.trim().to_string())
                };
                let desktop_tty = match read_tty() {
                    Some(v) => v,
                    None => {
                        eprintln!(
                            "[bar] TTY watcher disabled: \
                             /sys/class/tty/tty0/active unreadable"
                        );
                        return;
                    }
                };
                eprintln!("[bar] TTY watcher active (desktop_tty={:?})", desktop_tty);
                let mut last_tty = Some(desktop_tty.clone());
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    let now_tty = read_tty();
                    if now_tty == last_tty {
                        continue;
                    }
                    if now_tty.as_deref() == Some(desktop_tty.as_str())
                        && last_tty.as_deref() != Some(desktop_tty.as_str())
                    {
                        let is_systemd = std::env::var_os("INVOCATION_ID").is_some();
                        eprintln!(
                            "[bar] TTY return to desktop (from {:?}), \
                             is_systemd={}",
                            last_tty, is_systemd
                        );
                        if is_systemd {
                            std::process::exit(0);
                        } else {
                            let _ = std::process::Command::new(resolve_exe())
                                .arg("--restart-bar")
                                .spawn();
                            std::process::exit(0);
                        }
                    }
                    last_tty = now_tty;
                }
            });
        }

        // Spawn exactly one wl-paste watcher. Kill any orphaned watcher
        // from previous runs first — the shell pkill pattern anchors on
        // "moonbeauty$", but the watcher cmdline ends with
        // "--clipboard-ingest" and so escapes it, causing duplicate
        // clipboard entries after bar restarts.
        if standalone_target.is_none() && !is_notif_surface {
            let _ = std::process::Command::new("pkill")
                .args(["-f", "wl-paste --watch.*(moonbeauty|moon-beauty-shell)"])
                .status();
            std::thread::sleep(std::time::Duration::from_millis(50));
            let exe = resolve_exe();
            let exe_str = exe.to_string_lossy().to_string();
            let mut paste_cmd = std::process::Command::new("wl-paste");
            paste_cmd.args(["--watch", &exe_str, "--clipboard-ingest"]);
            let _ = moonbeauty::libraries::process::spawn_and_reap(&mut paste_cmd);
        }

        let is_bar = !is_standalone && !is_notif_surface;
        let notif_rx = if is_notif_surface {
            // Bounded channel (256) so notification floods cannot OOM the shell.
            let (tx, rx) = std::sync::mpsc::sync_channel(256);
            moonbeauty::overlays::notifications::spawn(tx);
            Some(rx)
        } else {
            None
        };
        if is_bar {
            moonbeauty::bar::tray::watcher::spawn();
        }
        let notif_surface_child = if is_bar {
            crate::app::helpers::spawn_notif_surface_child()
        } else {
            None
        };

        let (init_notify_paused, init_notify_count) = if is_bar {
            moonbeauty::overlays::notifications::read_bar_status()
        } else {
            (false, 0)
        };

        let notif_screen_at_startup = settings.notif_screen_name.clone();
        let app = Self {
            settings_ui: if matches!(standalone_target, Some(OverlayTarget::Settings)) {
                SettingsOverlay::new(&settings)
            } else {
                SettingsOverlay::empty()
            },
            unified_editor: if matches!(standalone_target, Some(OverlayTarget::Unified)) {
                UnifiedEditorOverlay::new(&settings)
            } else {
                UnifiedEditorOverlay::empty()
            },
            settings,
            theme,
            telemetry: UnifiedTelemetry {
                cpu: Default::default(),
                gpu: Default::default(),
                gpu_selected_idx: 0,
                ram: Default::default(),
                net: Default::default(),
                battery: Default::default(),
                audio: Default::default(),
                mic: Default::default(),
                mpris: None,
                weather: None,
                podman: Default::default(),
                borg: Default::default(),
                unified_items: Vec::new(),
                bar_time: ClockBackend::get_bar_time(),
                next_alarm_epoch: if is_bar {
                    let now = chrono::Local::now().timestamp();
                    RemindersOverlay::load()
                        .iter()
                        .filter(|e| e.target_epoch > now)
                        .map(|e| e.target_epoch)
                        .min()
                } else {
                    None
                },
                notify_paused: init_notify_paused,
                notify_count: init_notify_count,
            },
            active_overlay: standalone_target.clone(),
            in_bar_tooltip: None,
            tooltip_window_id: None,
            closing_tooltip_id: None,
            notif_surface_child,
            is_standalone,
            system_collector: std::sync::Arc::new(std::sync::Mutex::new(SystemCollector::new())),
            standalone_child: None,
            is_notif_surface,
            notif_rx,
            settings_json_mtime: std::fs::metadata(ShellSettings::config_path())
                .ok()
                .and_then(|m| m.modified().ok()),
            notif_screen_at_startup,
            notif_surface_size: if is_notif_surface { (1, 1) } else { (0, 0) },
            tray_expanded: false,
            tray_items: Vec::new(),
            tray_anim_width: tray_width_px,
            tray_target_width: tray_width_px,
            tray_anim_start_width: tray_width_px,
            tray_anim_started_at: std::time::Instant::now(),
            tray_anim_duration_ms: 220,
            tray_timeout_gen: 0,
            tray_opened_at: std::time::Instant::now(),
            detected_gpus: if is_notif_surface || is_standalone {
                Vec::new()
            } else {
                SystemCollector::list_gpus_sync()
            },

            launcher: if matches!(standalone_target, Some(OverlayTarget::Launcher)) {
                AppLauncher::new()
            } else {
                AppLauncher::new_empty()
            },
            calc: {
                if let Ok(expr) = std::env::var("MBS_CALC_EXPR") {
                    CalculatorOverlay::new_with_input(&expr)
                } else {
                    CalculatorOverlay::new()
                }
            },
            calendar: if matches!(standalone_target, Some(OverlayTarget::Calendar)) {
                CalendarOverlay::new()
            } else {
                CalendarOverlay::empty()
            },
            clipboard: ClipboardOverlay::new(),
            notes: if matches!(standalone_target, Some(OverlayTarget::Notes)) {
                NotesOverlay::new()
            } else {
                NotesOverlay::empty()
            },
            pass: if matches!(standalone_target, Some(OverlayTarget::Pass)) {
                PassOverlay::new()
            } else {
                PassOverlay::empty()
            },
            power: PowerOverlay::new(),
            todo: if matches!(standalone_target, Some(OverlayTarget::Todo)) {
                TodoOverlay::new()
            } else {
                TodoOverlay::empty()
            },
            reminders: if matches!(standalone_target, Some(OverlayTarget::Reminders)) {
                RemindersOverlay::new()
            } else {
                RemindersOverlay::empty()
            },
            dict: if matches!(standalone_target, Some(OverlayTarget::Dictionary)) {
                DictionaryOverlay::new()
            } else {
                DictionaryOverlay::empty()
            },
            unicode: UnicodeOverlay::new(),
            web: WebSearchOverlay::new(),
            amogus: AmogusOverlay::new(),
            annotator: {
                let mut a = AnnotatorOverlay::new();
                if let Ok(p) = std::env::var("MBS_ANNOTATOR_PATH") {
                    // Reject non-absolute / traversal paths and confine to mbs-tmp
                    // before reading to close IPC path-injection.
                    let pb = std::path::PathBuf::from(&p);
                    let safe = pb.is_absolute() && !p.contains("..");
                    let in_tmp = moonbeauty::libraries::process::path_is_under_mbs_tmp(&pb);
                    if !safe {
                        eprintln!("[annotator] rejecting unsafe MBS_ANNOTATOR_PATH: {:?}", p);
                    } else if !in_tmp {
                        eprintln!(
                            "[annotator] rejecting MBS_ANNOTATOR_PATH outside mbs-tmp: {:?}",
                            p
                        );
                    } else {
                        match std::fs::read(&pb) {
                            Ok(bytes) => {
                                a.load_image(pb, bytes);
                                eprintln!("[annotator] loaded capture from {p}");
                            }
                            Err(e) => eprintln!("[annotator] failed to read {p}: {e}"),
                        }
                    }
                }
                a
            },
            rng: RngOverlay::new(),
            email: if matches!(standalone_target, Some(OverlayTarget::Email)) {
                EmailOverlay::new()
            } else {
                EmailOverlay::empty()
            },
            notifs: if is_notif_surface
                || matches!(standalone_target, Some(OverlayTarget::NotificationsHistory))
            {
                NotificationOverlay::new()
            } else {
                NotificationOverlay::empty()
            },
            lockscreen: if matches!(standalone_target, Some(OverlayTarget::Lockscreen)) {
                LockscreenOverlay::new()
            } else {
                LockscreenOverlay::empty()
            },

            music_cycle_state: Default::default(),
            is_cycling: false,

            last_cursor_x: 0.0,
            last_cursor_time: std::time::Instant::now() - std::time::Duration::from_secs(30),
            last_toast_count: 0,
            last_active_pending_written: None,
        };

        // Bar-only init tasks. Overlays and the notif-surface don't render
        // weather/tray/email — the bar's TopBar::view is the only consumer.
        let is_bar = !is_standalone && !is_notif_surface;
        let mut init_tasks: Vec<Command<Message>> = Vec::new();
        if is_bar {
            init_tasks.push(Command::done(Message::FetchTrayItems));
            init_tasks.push(Command::done(Message::TickHardware));
            init_tasks.push(Command::perform(
                async { moonbeauty::bar::weather::WeatherBackend::fetch().await.ok() },
                Message::WeatherLoaded,
            ));
        }

        if matches!(app.active_overlay, Some(OverlayTarget::Launcher)) {
            // Immediate focus attempt
            init_tasks
                .push(iced::widget::operation::focus("launcher_search").map(Message::Launcher));
            // Delayed re-focus — catches compositor focus arriving after map
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Launcher(LauncherMessage::Refocus),
            ));
        } else if matches!(app.active_overlay, Some(OverlayTarget::Calc)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::calc::CALC_INPUT_ID)
                    .map(Message::Calc),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Calc(CalcMessage::Refocus),
            ));
        } else if matches!(app.active_overlay, Some(OverlayTarget::Calendar)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::calendar::CALENDAR_TITLE_ID)
                    .map(Message::Calendar),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Calendar(CalendarMessage::Refocus),
            ));
        } else if matches!(app.active_overlay, Some(OverlayTarget::Pass)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::pass::PASS_SEARCH_ID)
                    .map(Message::Pass),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Pass(PassMessage::Refocus),
            ));
        } else if matches!(app.active_overlay, Some(OverlayTarget::Dictionary)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::dictionary::DICT_SEARCH_ID)
                    .map(Message::Dict),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Dict(DictMessage::Refocus),
            ));
        } else if matches!(app.active_overlay, Some(OverlayTarget::Lockscreen)) {
            // No widget to focus — keyboard capture is via subscription
        } else if matches!(app.active_overlay, Some(OverlayTarget::Clipboard)) {
            init_tasks.push(Command::perform(ClipboardOverlay::reload(), |entries| {
                Message::Clipboard(ClipboardMessage::Reloaded(entries))
            }));
        } else if matches!(app.active_overlay, Some(OverlayTarget::Notes)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::notes::NOTES_INPUT_ID)
                    .map(Message::Notes),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Notes(NotesMessage::Refocus),
            ));
        }

        // Todo autofocus: schedule input focus, then retry after 100ms in case
        // the compositor delivers window focus late on standalone layer surfaces.
        if matches!(app.active_overlay, Some(OverlayTarget::Todo)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::todo::TODO_INPUT_ID)
                    .map(Message::Todo),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Todo(TodoMessage::Refocus),
            ));
        }

        if matches!(app.active_overlay, Some(OverlayTarget::Unicode)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::unicode::UNICODE_INPUT_ID)
                    .map(Message::Unicode),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Unicode(UnicodeMessage::Refocus),
            ));
        }

        if matches!(app.active_overlay, Some(OverlayTarget::Unified)) {
            init_tasks.push(
                iced::widget::operation::focus(
                    moonbeauty::overlays::unified_editor::UNIFIED_NAME_ID,
                )
                .map(Message::UnifiedEditor),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::UnifiedEditor(UnifiedEditorMessage::Refocus),
            ));
        }

        if matches!(app.active_overlay, Some(OverlayTarget::Email)) {
            init_tasks.push(Command::done(Message::Email(EmailMessage::SetLoading)));
            init_tasks.push(Command::perform(
                async { moonbeauty::libraries::backend::email::client::fetch_folder_list().await },
                |res| match res {
                    Ok(folders) => Message::Email(EmailMessage::FoldersLoaded(folders)),
                    Err(_) => Message::Email(EmailMessage::SyncDone),
                },
            ));
            init_tasks.push(Command::perform(
                async {
                    moonbeauty::libraries::backend::email::client::fetch_envelopes("INBOX").await
                },
                |res| match res {
                    Ok(envs) => {
                        Message::Email(EmailMessage::EnvelopesLoaded("INBOX".to_string(), envs))
                    }
                    Err(e) => Message::Email(EmailMessage::Error(e)),
                },
            ));
        }

        if matches!(app.active_overlay, Some(OverlayTarget::Reminders)) {
            init_tasks.push(
                iced::widget::operation::focus(moonbeauty::overlays::reminders::REMINDER_TASK_ID)
                    .map(Message::Reminders),
            );
            init_tasks.push(Command::perform(
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Reminders(ReminderMessage::InitialFocus),
            ));
        }

        // History: on open, scroll to the auto-selected newest (bottom) row.
        // The delayed retry catches the case where the scrollable hasn't been laid out yet.
        if matches!(
            app.active_overlay,
            Some(OverlayTarget::NotificationsHistory)
        ) {
            // Force scroll to the absolute bottom on mount.
            init_tasks.push(iced::widget::operation::scroll_to(
                iced::widget::Id::new("history_list"),
                iced::widget::scrollable::AbsoluteOffset {
                    x: 0.0,
                    y: f32::MAX,
                },
            ));

            init_tasks.push(Command::perform(
                async move {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                },
                |_| Message::Notif(NotifMessage::HistoryScrollTo(f32::MAX)),
            ));
        }

        (app, Command::batch(init_tasks))
    }
}
