use super::*;

impl MoonBeautyApp {
    pub fn new_app() -> (Self, Command<Message>) {
        let args: Vec<String> = std::env::args().collect();
        let standalone_target = detect_standalone_overlay(&args);

        let is_notif_surface = detect_notif_surface(&args);
        let is_standalone = standalone_target.is_some();
        let is_bar = !is_standalone && !is_notif_surface;
        // A sibling bar paints the bar on one more output. The first bar keeps
        // the work that must happen once: the IPC socket, the tray name, the
        // clipboard watcher, the TTY watch and the toast surface.
        let is_bar_sibling = is_bar && detect_bar_sibling(&args);
        // The bar owns shared runtime state. Child surfaces (notif surface,
        // standalone overlays) are cold-started far more often and inherit
        // already-tightened state, so they skip this per-process I/O.
        if is_bar && !is_bar_sibling {
            moonbeauty::libraries::process::tighten_existing_runtime_state();
            moonbeauty::libraries::process::prune_mbs_tmp();
        }
        let mut settings = ShellSettings::load();
        if is_bar && !is_bar_sibling {
            let zoom = settings.overlay.magnifier_zoom;
            let radius = settings.overlay.magnifier_radius;
            std::thread::spawn(move || {
                moonbeauty::libraries::magnifier::apply_settings(zoom, radius);
            });
        }
        let tray_width_px = settings.bar.tray_width as f32;
        moonbeauty::dbg_log!(
            "[startup] tray_width={} tray_timeout={}s",
            settings.bar.tray_width,
            settings.bar.tray_timeout_sec
        );
        let theme = ShellTheme::from_settings(&settings);

        let (ipc_tx, ipc_rx) = tokio::sync::mpsc::unbounded_channel::<IpcCommand>();
        let _ = crate::app::subscription::IPC_RX
            .set(std::sync::Arc::new(tokio::sync::Mutex::new(ipc_rx)));
        if standalone_target.is_none() && !is_notif_surface && !is_bar_sibling {
            std::thread::spawn(move || {
                use std::io::Read;
                use std::os::unix::net::UnixListener;
                let path = moonbeauty::libraries::ipc::get_socket_path();
                let _ = std::fs::remove_file(&path);
                let listener = match UnixListener::bind(&path) {
                    Ok(l) => {
                        // The socket carries commands that change settings and
                        // open overlays. Keep it owner-only, like the music and
                        // lockscreen sockets.
                        {
                            use std::os::unix::fs::PermissionsExt as _;
                            let _ = std::fs::set_permissions(
                                &path,
                                std::fs::Permissions::from_mode(0o600),
                            );
                        }
                        moonbeauty::dbg_log!("[ipc] listener bound (sync thread)");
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
                                crate::dbg_log!("[ipc] read error: {e}");
                                continue;
                            }
                            match serde_json::from_slice::<IpcCommand>(&buf) {
                                Ok(cmd) => {
                                    moonbeauty::dbg_log!("[ipc] accepted: {:?}", cmd);
                                    if ipc_tx.send(cmd).is_err() {
                                        // Nothing will drain the channel again, so stop
                                        // advertising a socket nobody answers.
                                        crate::dbg_log!("[ipc] channel closed; removing socket");
                                        let _ = std::fs::remove_file(&path);
                                        break;
                                    }
                                }
                                Err(e) => crate::dbg_log!("[ipc] deserialize error: {e}"),
                            }
                        }
                        Err(e) => crate::dbg_log!("[ipc] accept error: {e}"),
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
        if !is_standalone && !is_notif_surface && !is_bar_sibling {
            std::thread::spawn(|| {
                let read_tty = || {
                    std::fs::read_to_string("/sys/class/tty/tty0/active")
                        .ok()
                        .map(|s| s.trim().to_string())
                };
                let desktop_tty = match read_tty() {
                    Some(v) => v,
                    None => {
                        crate::dbg_log!(
                            "[bar] TTY watcher disabled: \
                             /sys/class/tty/tty0/active unreadable"
                        );
                        return;
                    }
                };
                moonbeauty::dbg_log!("[bar] TTY watcher active (desktop_tty={:?})", desktop_tty);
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
                        crate::dbg_log!(
                            "[bar] TTY return to desktop (from {:?}), \
                             is_systemd={}",
                            last_tty,
                            is_systemd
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
        if standalone_target.is_none() && !is_notif_surface && !is_bar_sibling {
            let _ = std::process::Command::new("pkill")
                .args([
                    "-f",
                    "--",
                    moonbeauty::libraries::process::CLIPBOARD_WATCHER_PATTERN,
                ])
                .status();
            std::thread::sleep(std::time::Duration::from_millis(50));
            let exe = resolve_exe();
            let exe_str = exe.to_string_lossy().to_string();
            let mut paste_cmd = std::process::Command::new("wl-paste");
            paste_cmd.args(["--watch", &exe_str, "--clipboard-ingest"]);
            let _ = moonbeauty::libraries::process::spawn_and_reap(&mut paste_cmd);
        }

        if is_notif_surface || is_bar {
            // Bounded channel (256) so notification floods cannot OOM the shell.
            let (tx, rx) = tokio::sync::mpsc::channel(256);
            let _ = crate::app::subscription::NOTIF_RX
                .set(std::sync::Arc::new(tokio::sync::Mutex::new(rx)));
            // Only the first bar listens on the bus: a second owner would fail
            // and the toasts belong on its surface alone anyway.
            if !is_bar_sibling {
                moonbeauty::overlays::notifications::spawn_async(tx);
            }
        }
        if is_bar {
            if !is_bar_sibling {
                moonbeauty::bar::tray::watcher::spawn();
            }
            let stream_rx = moonbeauty::libraries::backend::custom::init_stream_channel();
            let _ = crate::app::subscription::CUSTOM_STREAM_RX
                .set(std::sync::Arc::new(tokio::sync::Mutex::new(stream_rx)));
            let active_streams: Vec<_> = settings
                .modules
                .custom_modules
                .iter()
                .filter(|m| settings.is_capsule_active(&m.id))
                .cloned()
                .collect();
            moonbeauty::libraries::backend::custom::sync_stream_workers(&active_streams);
            let audio_rx = moonbeauty::libraries::backend::audio::init_audio_channel();
            let _ = crate::app::subscription::AUDIO_RX
                .set(std::sync::Arc::new(tokio::sync::Mutex::new(audio_rx)));
            moonbeauty::libraries::backend::audio::start_watcher();
        }

        let (init_notify_paused, init_notify_count) = if is_bar {
            moonbeauty::overlays::notifications::read_bar_status()
        } else {
            (false, 0)
        };
        if is_bar {
            // The runtime DND state is the source of truth. Keep the persisted
            // Settings mirror in step with it, including after a reboot clears
            // the runtime state.
            let enabled = !init_notify_paused;
            if settings.notifications.notifications_enabled != enabled {
                settings.notifications.notifications_enabled = enabled;
                if !is_bar_sibling {
                    let _ = settings.save();
                }
            }
        }

        let mut app = Self {
            settings_ui: SettingsOverlay::empty(),
            unified_editor: UnifiedEditorOverlay::empty(),
            custom_editor: CustomEditorOverlay::empty(),
            custom_overlay: CustomModuleOverlay::empty(),
            overlay_theme: theme.scaled(settings.overlay_scale()),
            bar_theme: theme.clone(),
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
                weather_failed: false,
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
                custom_modules: std::collections::HashMap::new(),
            },
            overlays: standalone_target
                .clone()
                .map(OverlaySurface::standalone)
                .unwrap_or_default(),
            overlay_surface_px: None,
            in_bar_tooltip: None,
            tooltip_window_id: None,
            closing_tooltip_id: None,
            tooltip_placement: None,
            pending_tooltip: None,
            pending_calendar_date: None,
            main_window_id: None,
            bar_shift: (0, 0),
            burn_in_hue: 0.0,
            burn_in_rng: {
                use std::time::{SystemTime, UNIX_EPOCH};
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x9e37_79b9_7f4a_7c15)
                    | 1
            },
            notif_window_id: None,
            closing_notif_id: None,
            is_standalone,
            is_bar_sibling,
            system_collector: std::sync::Arc::new(std::sync::Mutex::new(SystemCollector::new())),
            standalone_child: None,
            is_notif_surface,
            settings_json_mtime: std::fs::metadata(ShellSettings::config_path())
                .ok()
                .and_then(|m| m.modified().ok()),
            notif_surface_size: if is_notif_surface || is_bar {
                (1, 1)
            } else {
                (0, 0)
            },
            tray_expanded: false,
            tray_items: Vec::new(),
            tray_anim_width: tray_width_px,
            tray_target_width: tray_width_px,
            tray_anim_start_width: tray_width_px,
            tray_anim_started_at: std::time::Instant::now(),
            tray_anim_duration_ms: 220,
            tray_opened_at: std::time::Instant::now(),
            detected_gpus: if is_notif_surface || is_standalone {
                Vec::new()
            } else {
                SystemCollector::list_gpus_sync()
            },

            launcher: AppLauncher::new_empty(),
            calc: CalculatorOverlay::new(),
            calendar: CalendarOverlay::empty(),
            clipboard: ClipboardOverlay::new(),
            notes: NotesOverlay::empty(),
            pass: PassOverlay::empty(),
            power: PowerOverlay::new(),
            todo: TodoOverlay::empty(),
            reminders: RemindersOverlay::empty(),
            dict: DictionaryOverlay::empty(),
            unicode: UnicodeOverlay::new(),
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
                                crate::dbg_log!("[annotator] loaded capture from {p}");
                            }
                            Err(e) => crate::dbg_log!("[annotator] failed to read {p}: {e}"),
                        }
                    }
                }
                a
            },
            rng: RngOverlay::new(),
            email: EmailOverlay::empty(),
            notifs: if is_notif_surface
                || is_bar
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

            last_toast_count: 0,
            last_active_pending_written: None,
            last_notif_file_poll: None,
        };

        // Bar-only init tasks. Overlays and the notif-surface don't render
        // weather/tray/email — the bar's TopBar::view is the only consumer.
        let mut init_tasks: Vec<Command<Message>> = Vec::new();
        if is_bar && !is_bar_sibling {
            let notif_wid = iced::window::Id::unique();
            app.notif_window_id = Some(notif_wid);
            init_tasks.push(Command::done(Message::OpenNotifLayer(
                notif_wid,
                app.build_notif_layer_settings(),
            )));
        }
        if is_bar {
            init_tasks.push(Command::done(Message::TickHardware));
            init_tasks.push(Command::perform(
                moonbeauty::bar::weather::WeatherBackend::fetch(),
                Message::WeatherLoaded,
            ));
        }

        if let Some(ref target) = standalone_target {
            if !matches!(target, OverlayTarget::Annotator | OverlayTarget::Lockscreen) {
                init_tasks.push(app.build_overlay_init_cmd(target));
            }
        }

        (app, Command::batch(init_tasks))
    }
}
