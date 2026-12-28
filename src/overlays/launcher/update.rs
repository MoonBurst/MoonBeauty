//! The launcher's message handler: what each key and click does.

use super::*;

impl AppLauncher {
    pub fn update(&mut self, message: LauncherMessage) -> iced::Task<LauncherMessage> {
        match message {
            LauncherMessage::Refocus => return iced::widget::operation::focus(LAUNCHER_SEARCH_ID),
            LauncherMessage::EnterPressed => {
                if self.is_music_query() {
                    if self.music_focus_idx == 0 {
                        return self.update(LauncherMessage::MusicPlaySelected);
                    } else {
                        return self.update(LauncherMessage::MusicTriggerAction);
                    }
                } else if let Some(selected) = self.filtered_apps.get(self.selected_index) {
                    return self.update(LauncherMessage::ExecuteApp(selected.exec.clone()));
                }
                return iced::Task::none();
            }
            LauncherMessage::MusicTriggerAction => {
                match self.music_focus_idx {
                    3 => return self.update(LauncherMessage::MusicPrev),
                    4 => return self.update(LauncherMessage::MusicPlayPause),
                    5 => return self.update(LauncherMessage::MusicNext),
                    6 => return self.update(LauncherMessage::MusicCycle),
                    7 => {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicOpenFolder(m.url.clone()));
                        }
                    }
                    8 => {
                        if self.trash_confirm {
                            if let Some(m) = &self.music_state {
                                return self
                                    .update(LauncherMessage::MusicTrashExecute(m.url.clone()));
                            }
                        } else {
                            return self.update(LauncherMessage::MusicTrashConfirm);
                        }
                    }
                    9 => return self.update(LauncherMessage::MusicToggleSource(0)),
                    10 => return self.update(LauncherMessage::MusicToggleSource(1)),
                    11 => return self.update(LauncherMessage::MusicToggleSource(2)),
                    12 => return self.update(LauncherMessage::MusicPlaySelected),
                    _ => {}
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectNext => {
                if self.is_music_query() {
                    if self.music_focus_idx == 0 {
                        return iced::Task::none(); // Let text_input handle Right arrow
                    } else if self.music_focus_idx == 1 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSeek(
                                (m.position_sec + 5.0).min(m.length_sec),
                            ));
                        }
                    } else if self.music_focus_idx == 2 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSetVolume(
                                (m.volume_pct + 5).min(100),
                            ));
                        }
                    } else {
                        self.music_focus_idx = match self.music_focus_idx {
                            3..=6 => (self.music_focus_idx + 1).min(6),
                            7 | 8 => (self.music_focus_idx + 1).min(8),
                            9..=11 => (self.music_focus_idx + 1).min(11),
                            _ => self.music_focus_idx,
                        };
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                } else if !self.filtered_apps.is_empty() {
                    self.selected_index = (self.selected_index + 1) % self.filtered_apps.len();
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectPrev => {
                if self.is_music_query() {
                    if self.music_focus_idx == 0 {
                        return iced::Task::none(); // Let text_input handle Left arrow
                    } else if self.music_focus_idx == 1 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSeek(
                                (m.position_sec - 5.0).max(0.0),
                            ));
                        }
                    } else if self.music_focus_idx == 2 {
                        if let Some(m) = &self.music_state {
                            return self.update(LauncherMessage::MusicSetVolume(
                                m.volume_pct.saturating_sub(5),
                            ));
                        }
                    } else {
                        self.music_focus_idx = match self.music_focus_idx {
                            3..=6 => (self.music_focus_idx - 1).max(3),
                            7 | 8 => (self.music_focus_idx - 1).max(7),
                            9..=11 => (self.music_focus_idx - 1).max(9),
                            _ => self.music_focus_idx,
                        };
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                } else if !self.filtered_apps.is_empty() {
                    self.selected_index = (self.selected_index + self.filtered_apps.len() - 1)
                        % self.filtered_apps.len();
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectDown => {
                if self.is_music_query() {
                    if self.music_focus_idx == 12
                        && self.music_selected_idx
                            < self.music_search_results.len().saturating_sub(1)
                    {
                        self.music_selected_idx += 1;
                        return iced::widget::operation::scroll_to(
                            iced::widget::Id::new("music_scroll"),
                            iced::widget::scrollable::AbsoluteOffset {
                                x: 0.0,
                                y: Self::music_result_scroll_y(self.music_selected_idx),
                            },
                        );
                    } else if self.music_focus_idx < 12 {
                        self.music_focus_idx = match self.music_focus_idx {
                            0 => 1,
                            1 => 2,
                            2 => 4,       // Volume -> Play
                            3..=6 => 7,   // Controls -> Folder
                            7 | 8 => 9,   // Act -> Local
                            9..=11 => 12, // Sources -> Results
                            _ => 12,
                        };
                        if self.music_focus_idx == 0 {
                            return iced::widget::operation::focus(MUSIC_SEARCH_ID);
                        }
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                    return iced::Task::none();
                } else if !self.filtered_apps.is_empty() {
                    let math_count = self
                        .filtered_apps
                        .iter()
                        .filter(|a| a.exec.starts_with("math:"))
                        .count();
                    let step = if math_count > 0 && self.selected_index < math_count {
                        3
                    } else {
                        1
                    };
                    self.selected_index =
                        (self.selected_index + step).min(self.filtered_apps.len() - 1);
                }
                return iced::Task::none();
            }
            LauncherMessage::SelectUp => {
                if self.is_music_query() {
                    if self.music_focus_idx == 12 && self.music_selected_idx > 0 {
                        self.music_selected_idx -= 1;
                        return iced::widget::operation::scroll_to(
                            iced::widget::Id::new("music_scroll"),
                            iced::widget::scrollable::AbsoluteOffset {
                                x: 0.0,
                                y: Self::music_result_scroll_y(self.music_selected_idx),
                            },
                        );
                    } else if self.music_focus_idx > 0 {
                        self.music_focus_idx = match self.music_focus_idx {
                            0 => 0,
                            1 => 0,
                            2 => 1,
                            3..=6 => 2,  // Controls -> Volume
                            7 | 8 => 4,  // Act -> Play
                            9..=11 => 7, // Sources -> Folder
                            12 => 11,    // Results -> Browser
                            _ => 0,
                        };
                        if self.music_focus_idx == 0 {
                            return iced::widget::operation::focus(MUSIC_SEARCH_ID);
                        }
                        return iced::widget::operation::focus(FOCUS_DUMMY_ID);
                    }
                    return iced::Task::none();
                } else if !self.filtered_apps.is_empty() {
                    let math_count = self
                        .filtered_apps
                        .iter()
                        .filter(|a| a.exec.starts_with("math:"))
                        .count();
                    let step = if math_count > 0 && self.selected_index < math_count {
                        3
                    } else {
                        1
                    };
                    self.selected_index = self.selected_index.saturating_sub(step);
                }
                return iced::Task::none();
            }
            LauncherMessage::DictLookupReady(word, defs) => {
                self.dict_cache.insert(word.clone(), defs);
                if self.dict_pending.as_deref() == Some(&word) {
                    self.dict_pending = None;
                }
                let q = self.search_query.clone();
                return self.update(LauncherMessage::SearchChanged(q));
            }
            LauncherMessage::SearchChanged(q) => {
                self.search_query = q.clone();
                self.selected_index = 0;
                let lower = q.trim().to_lowercase();

                if lower == "music" {
                    self.music_focus_idx = 0;
                    let mut tasks = vec![iced::widget::operation::focus(MUSIC_SEARCH_ID)];
                    if self.music_state.is_none() {
                        tasks.push(iced::Task::perform(
                            async { poll_track().await.0 },
                            LauncherMessage::MusicLoaded,
                        ));
                    }
                    return iced::Task::batch(tasks);
                }

                let mut routed = false;
                let mut filtered: Vec<AppEntry> = if lower.is_empty() {
                    self.all_apps.clone()
                } else {
                    let mut f: Vec<AppEntry> = self
                        .all_apps
                        .iter()
                        .filter(|a| {
                            crate::libraries::util::contains_ignore_case(&a.name, &lower)
                                || crate::libraries::util::contains_ignore_case(&a.exec, &lower)
                        })
                        .cloned()
                        .collect();
                    if let Some(alias) = Self::routing_alias(&lower) {
                        routed = true;
                        if !f.iter().any(|a| a.exec == alias.exec) {
                            f.insert(0, alias);
                        }
                    }
                    f
                };

                if let Some(dict_entries) = self.compute_dict_entries(&q) {
                    let mut dict_items = dict_entries;
                    dict_items.append(&mut filtered);
                    filtered = dict_items;
                    if let Some(word) = self.dict_word_to_lookup(&q) {
                        self.dict_pending = Some(word.clone());
                        self.filtered_apps = filtered;
                        let w1 = word.clone();
                        return iced::Task::perform(
                            async move { DictionaryOverlay::lookup_word(&w1).await },
                            move |defs| LauncherMessage::DictLookupReady(word.clone(), defs),
                        );
                    }
                }

                if let Some(pass_entries) = Self::compute_pass_entries(&q) {
                    let mut pass_items: Vec<AppEntry> = pass_entries
                        .into_iter()
                        .map(|(name, exec)| AppEntry {
                            name,
                            exec,
                            icon: ">".to_string(),
                            icon_path: None,
                        })
                        .collect();
                    pass_items.append(&mut filtered);
                    filtered = pass_items;
                }

                let conversions = Self::compute_multi_conversions(&q);
                if !conversions.is_empty() {
                    let mut math_entries: Vec<AppEntry> = conversions
                        .into_iter()
                        .map(|(label, exec)| AppEntry {
                            name: label,
                            exec,
                            icon: "=".to_string(),
                            icon_path: None,
                        })
                        .collect();
                    math_entries.append(&mut filtered);
                    filtered = math_entries;
                }

                // One surface for apps and the web. A typed URL and bookmark
                // hits sit above the app matches; the web search row rises
                // above them too when nothing close matched, and otherwise
                // falls below as a fallback.
                let typed_url = Self::url_candidate(&q);
                let browser_query =
                    matches!(lower.as_str(), "browser" | "browsers" | "web browser");
                let mut head: Vec<AppEntry> = Vec::new();
                if let Some(url) = &typed_url {
                    head.push(AppEntry {
                        name: format!("Open {}", url),
                        exec: format!("url:{}", url),
                        icon: ">".into(),
                        icon_path: None,
                    });
                } else if browser_query {
                    // The MIME default browser first, then every other installed one.
                    head.extend(Self::browser_entries());
                } else {
                    head.extend(Self::bookmark_matches(&q, 3));
                }
                if typed_url.is_none() {
                    if let Some(url) = Self::build_url(&q) {
                        let search = AppEntry {
                            name: format!(
                                "Search the web for \"{}\"",
                                crate::libraries::util::truncate_tail(q.trim(), 48, "...")
                            ),
                            exec: format!("search:{}", url),
                            icon: ">".into(),
                            icon_path: None,
                        };
                        let close = routed
                            || !head.is_empty()
                            || filtered.iter().any(|a| Self::is_close_match(a, &lower));
                        if close {
                            filtered.push(search);
                        } else {
                            head.push(search);
                        }
                    }
                }
                if !head.is_empty() {
                    // A browser listed on top must not repeat in the app
                    // matches below it.
                    let taken: Vec<String> = head.iter().map(|e| e.exec.clone()).collect();
                    filtered.retain(|a| !taken.contains(&a.exec));
                }
                filtered.splice(0..0, head);

                self.filtered_apps = filtered;
                return iced::Task::none();
            }
            LauncherMessage::MusicLoaded(state) => {
                self.music_state = state;
                return iced::Task::none();
            }
            LauncherMessage::MusicTick => {
                if self.is_music_query() {
                    return iced::Task::perform(
                        async { poll_track().await.0 },
                        LauncherMessage::MusicLoaded,
                    );
                }
                return iced::Task::none();
            }
            LauncherMessage::MusicPlayPause => {
                return iced::Task::perform(
                    async {
                        crate::libraries::backend::music::toggle_play_pause().await;
                        poll_track().await.0
                    },
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicNext => {
                return iced::Task::perform(
                    async {
                        crate::libraries::backend::music::next_track().await;
                        poll_track().await.0
                    },
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicPrev => {
                return iced::Task::perform(
                    async {
                        crate::libraries::backend::music::previous_track().await;
                        poll_track().await.0
                    },
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicCycle => {
                return iced::Task::perform(
                    crate::libraries::backend::music::cycle_and_poll(),
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicSeek(secs) => {
                if let Some(m) = &mut self.music_state {
                    m.position_sec = secs;
                }
                return iced::Task::perform(
                    crate::libraries::backend::music::seek_and_poll(secs),
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicSetVolume(vol) => {
                if let Some(m) = &mut self.music_state {
                    m.volume_pct = vol;
                }
                return iced::Task::perform(
                    crate::libraries::backend::music::set_volume_and_poll(vol),
                    LauncherMessage::MusicLoaded,
                );
            }
            LauncherMessage::MusicOpenFolder(url) => {
                return iced::Task::perform(
                    async move {
                        crate::libraries::backend::MprisBackend::open_track_folder(url.as_deref())
                            .await;
                    },
                    |_| LauncherMessage::MusicTick,
                )
            }
            LauncherMessage::MusicTrashConfirm => self.trash_confirm = true,
            LauncherMessage::MusicTrashExecute(url) => {
                eprintln!("[trash] launcher asked to trash {url:?}");
                self.trash_confirm = false;
                return iced::Task::perform(
                    async move {
                        crate::libraries::backend::MprisBackend::trash_current_track(
                            url.as_deref(),
                        )
                        .await;
                    },
                    |_| LauncherMessage::MusicTick,
                );
            }
            LauncherMessage::MusicToggleSource(idx) => {
                self.music_sources.toggle(idx);
                self.music_sources.save();
            }
            LauncherMessage::MusicSearchChanged(q) => {
                self.music_search_query = q.clone();
                self.music_selected_idx = 0;
                if q.trim().is_empty() {
                    self.music_search_results.clear();
                    return iced::Task::none();
                }
                let tag = q.clone();
                return iced::Task::perform(
                    async move { LocalMusicBackend::search_songs(&q).await },
                    move |res| LauncherMessage::MusicSearchResults(tag.clone(), res),
                );
            }
            LauncherMessage::MusicSearchSubmit => {
                return iced::Task::done(LauncherMessage::MusicPlaySelected)
            }
            LauncherMessage::MusicSearchResults(query, res) => {
                let _ = crate::libraries::backend::music::accept_search_results(
                    &self.music_search_query,
                    &mut self.music_search_results,
                    &mut self.music_selected_idx,
                    &query,
                    res,
                );
            }
            LauncherMessage::MusicPlaySelected => {
                if self
                    .music_search_results
                    .get(self.music_selected_idx)
                    .is_some()
                {
                    let urls: Vec<String> = self
                        .music_search_results
                        .iter()
                        .map(|(_, u)| u.clone())
                        .collect();
                    let idx = self.music_selected_idx;
                    return iced::Task::perform(
                        async move {
                            LocalMusicBackend::play_queue(&urls, idx).await;
                            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                            poll_track().await.0
                        },
                        LauncherMessage::MusicLoaded,
                    );
                }
            }
            LauncherMessage::MusicPlaySong(url) => {
                if let Some(idx) = self
                    .music_search_results
                    .iter()
                    .position(|(_, u)| u == &url)
                {
                    let urls: Vec<String> = self
                        .music_search_results
                        .iter()
                        .map(|(_, u)| u.clone())
                        .collect();
                    return iced::Task::perform(
                        async move {
                            LocalMusicBackend::play_queue(&urls, idx).await;
                            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                            poll_track().await.0
                        },
                        LauncherMessage::MusicLoaded,
                    );
                }
            }
            _ => {}
        }
        iced::Task::none()
    }
}
