use super::*;
use moonbeauty::libraries::backend::*;

impl MoonBeautyApp {
    pub(crate) fn handle_metrics_collected(&mut self, m: CollectedMetrics) -> Command<Message> {
        self.telemetry.cpu = m.cpu;
        self.telemetry.ram = m.ram;
        self.telemetry.gpu = m.gpu;
        self.telemetry.mpris = m.mpris;
        self.telemetry.net = m.net;
        self.telemetry.borg = m.borg;
        if let Some(items) = m.unified_items {
            self.telemetry.unified_items = items;
        }
        let active_ids: std::collections::HashSet<&str> = self
            .settings
            .modules
            .custom_modules
            .iter()
            .map(|cm| cm.id.as_str())
            .collect();
        self.telemetry
            .custom_modules
            .retain(|id, _| active_ids.contains(id.as_str()));
        for (id, st) in m.custom_modules {
            self.telemetry.custom_modules.insert(id, st);
        }
        Command::none()
    }

    pub(crate) fn handle_audio_updated(
        &mut self,
        mic: bool,
        status: AudioStatus,
    ) -> Command<Message> {
        let current = if mic {
            &mut self.telemetry.mic
        } else {
            &mut self.telemetry.audio
        };
        if *current != status {
            *current = status;
        }
        Command::none()
    }

    pub(crate) fn handle_custom_stream_frame(
        &mut self,
        id: String,
        status: moonbeauty::libraries::backend::custom::CustomModuleStatus,
    ) -> Command<Message> {
        self.telemetry.custom_modules.insert(id, status);
        Command::none()
    }

    pub(crate) fn handle_tick_hardware(&mut self) -> Command<Message> {
        self.telemetry.gpu_selected_idx = self
            .detected_gpus
            .iter()
            .position(|g| g.card_id == self.settings.hardware.gpu_selected_id)
            .unwrap_or(0);
        let is_cap_visible = |target: &str| -> bool {
            self.settings.capsule_enabled(target)
                && (self.settings.modules.bar_left.iter().any(|x| x == target)
                    || self.settings.modules.bar_center.iter().any(|x| x == target)
                    || self.settings.modules.bar_right.iter().any(|x| x == target)
                    || self.settings.modules.bar_bottom.iter().any(|x| x == target))
        };
        let need_cpu_ram = is_cap_visible("cpu") || is_cap_visible("ram");
        let need_gpu = is_cap_visible("gpu");
        let need_audio = is_cap_visible("audio");
        let need_mic = is_cap_visible("mic");
        let need_music = is_cap_visible("music");
        let need_net = is_cap_visible("net");
        let need_bat = is_cap_visible("battery");
        let need_unified = is_cap_visible("unified");

        self.telemetry.battery = if need_bat {
            SystemCollector::collect_battery()
        } else {
            Default::default()
        };

        let gpu_id = self.settings.hardware.gpu_selected_id.clone();
        let unified_cfg = if need_unified {
            self.settings.modules.unified_items.clone()
        } else {
            Vec::new()
        };
        let custom_poll_defs: Vec<moonbeauty::libraries::config::settings::CustomModuleDef> = self
            .settings
            .modules
            .custom_modules
            .iter()
            .filter(|m| {
                m.exec_mode == moonbeauty::libraries::config::settings::CustomExecMode::Poll
                    && self.settings.is_capsule_active(&m.id)
            })
            .cloned()
            .collect();
        let net_collector = self.system_collector.clone();

        // The per-process scan is expensive (walks every /proc entry) and is
        // only needed to size the CPU/RAM tooltips, which read the process
        // lists from telemetry. Refresh it once every N polls instead of on
        // every tick; the capsules themselves only need the totals.
        const PROCS_EVERY_N_TICKS: u64 = 10;
        static TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let want_procs = TICK
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .is_multiple_of(PROCS_EVERY_N_TICKS);

        // The unified capsule's checks are the user's own shell pipelines (one
        // of them pipes `journalctl -n 50` through grep); running them with
        // every hardware poll cost about 8% of a core. Service status does not
        // need sub-second resolution, so refresh it on its own slower cadence
        // and leave the last statuses on screen in between.
        const UNIFIED_POLL_SECS: u64 = 15;
        static LAST_UNIFIED: std::sync::OnceLock<std::sync::Mutex<Option<std::time::Instant>>> =
            std::sync::OnceLock::new();
        let poll_unified = need_unified && !unified_cfg.is_empty() && {
            let mut last = LAST_UNIFIED
                .get_or_init(|| std::sync::Mutex::new(None))
                .lock()
                .unwrap();
            let due = last.is_none_or(|t| t.elapsed().as_secs() >= UNIFIED_POLL_SECS);
            if due {
                *last = Some(std::time::Instant::now());
            }
            due
        };

        // Audio and mic run as their own commands so a slow collector below
        // (music, unified checks, custom modules) cannot hold the readout back.
        let audio_cmd = if need_audio {
            Command::perform(AudioBackend::get_sink(), |status| Message::AudioUpdated {
                mic: false,
                status,
            })
        } else {
            Command::none()
        };
        let mic_cmd = if need_mic {
            Command::perform(AudioBackend::get_source(), |status| Message::AudioUpdated {
                mic: true,
                status,
            })
        } else {
            Command::none()
        };

        let metrics_cmd = Command::perform(
            async move {
                let (cpu, ram) = if need_cpu_ram {
                    if want_procs {
                        SystemCollector::collect_all().await
                    } else {
                        SystemCollector::collect_totals().await
                    }
                } else {
                    Default::default()
                };
                let gpu = if need_gpu {
                    SystemCollector::collect_gpu_by_card_id(&gpu_id).await
                } else {
                    Default::default()
                };
                let (mpris, _source) = if need_music {
                    moonbeauty::libraries::backend::poll_track().await
                } else {
                    (None, moonbeauty::libraries::backend::TrackSource::None)
                };
                let borg = if need_unified {
                    moonbeauty::libraries::backend::unified::borg::BorgBackend::poll().await
                } else {
                    Default::default()
                };
                let unified_items = if poll_unified {
                    Some(
                        moonbeauty::libraries::backend::unified::checks::check_unified_items(
                            &unified_cfg,
                        )
                        .await,
                    )
                } else {
                    None
                };
                let net = if need_net {
                    tokio::task::spawn_blocking(move || {
                        net_collector.lock().unwrap().update_net_totals()
                    })
                    .await
                    .unwrap_or_default()
                } else {
                    Default::default()
                };
                let custom_modules = if !custom_poll_defs.is_empty() {
                    moonbeauty::libraries::backend::custom::poll_due_modules(custom_poll_defs).await
                } else {
                    std::collections::HashMap::new()
                };
                (
                    cpu,
                    ram,
                    gpu,
                    mpris,
                    net,
                    borg,
                    unified_items,
                    custom_modules,
                )
            },
            |(cpu, ram, gpu, mpris, net, borg, unified_items, custom_modules)| {
                Message::MetricsCollected(Box::new(CollectedMetrics {
                    cpu,
                    ram,
                    gpu,
                    mpris,
                    net,
                    borg,
                    unified_items,
                    custom_modules,
                }))
            },
        );
        Command::batch(vec![metrics_cmd, audio_cmd, mic_cmd])
    }

    pub(crate) fn handle_weather_loaded(
        &mut self,
        w: Result<moonbeauty::bar::weather::WeatherData, String>,
    ) -> Command<Message> {
        match w {
            Ok(data) => {
                self.telemetry.weather = Some(data);
                self.telemetry.weather_failed = false;
            }
            Err(e) => {
                // No guessed values: clear the data and let the capsule show
                // that the fetch is failing.
                crate::dbg_log!("[weather] fetch failed: {}", e);
                self.telemetry.weather = None;
                self.telemetry.weather_failed = true;
            }
        }
        Command::none()
    }

    pub(crate) fn handle_tick_weather(&mut self) -> Command<Message> {
        Command::perform(
            moonbeauty::bar::weather::WeatherBackend::fetch(),
            Message::WeatherLoaded,
        )
    }

    pub(crate) fn handle_tick_clock(&mut self) -> Command<Message> {
        let now_time = ClockBackend::get_bar_time();
        self.telemetry.bar_time = now_time;
        if !self.is_standalone && !self.is_notif_surface {
            if self.notif_window_id.is_some() {
                let state = self.notifs.state_reader.read();
                let active_pending =
                    self.notifs.active_toasts.len() + self.notifs.pending_toasts.len();
                self.telemetry.notify_paused = state.dnd_active;
                self.telemetry.notify_count = state.held_notifs.len() + active_pending;
            } else {
                // mtime-cached read: no JSON parse unless the state file changed.
                let state = self.notifs.state_reader.read();
                let (paused, count) = moonbeauty::overlays::notifications::bar_status_of(state);
                self.telemetry.notify_paused = paused;
                self.telemetry.notify_count = count;
            }
        }
        self.check_reminder_alerts()
    }

    pub(crate) fn handle_idle_tick(&mut self) -> Command<Message> {
        // Reap zombie standalone overlays so self-exiting children don't
        // stay defunct until the next spawn of the same target.
        if let Some((_, c)) = self.standalone_child.as_mut() {
            if matches!(c.try_wait(), Ok(Some(_))) {
                self.standalone_child = None;
            }
        }
        let mtime = std::fs::metadata(ShellSettings::config_path())
            .ok()
            .and_then(|m| m.modified().ok());
        let mut notif_cmd = Command::none();
        if mtime != self.settings_json_mtime {
            let prev_bar_h = self.settings.bar_total_height();
            self.settings_json_mtime = mtime;
            let prev_screen = self.settings.notifications.notif_screen_name.clone();
            let prev_corner = self.settings.notifications.notif_corner.clone();
            self.settings = ShellSettings::load();
            self.reload_theme();
            self.sync_active_custom_streams();
            if self.settings.notifications.notif_screen_name != prev_screen
                || self.settings.notifications.notif_corner != prev_corner
            {
                notif_cmd = self.recreate_notif_layer();
            }
            notif_cmd = Command::batch(vec![notif_cmd, self.bar_height_resize_cmd(prev_bar_h)]);
            if self.burn_in_out_of_range() {
                notif_cmd = Command::batch(vec![notif_cmd, self.reset_burn_in_shift()]);
            }
        }
        let c1 = self.update(Message::TickClock);
        let c2 = self.update(Message::TickHardware);
        Command::batch(vec![c1, c2, notif_cmd])
    }
}
