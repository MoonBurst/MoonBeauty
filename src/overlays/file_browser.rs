//! Shared in-app file browser for pickers in the Settings and Custom Editor
//! overlays. It lists the current folder and can search below it for a name.

use iced::widget::{column, container, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding};

use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{box_cut, hex_button};
use crate::libraries::style::{overlay_input_style, overlay_scroll_style, shell_font, TextExt};

const RASTER_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];
const CUSTOM_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "svg"];
const AUDIO_EXTS: &[&str] = &["wav", "mp3", "ogg", "flac", "opus", "m4a", "aac"];

const SEARCH_MAX_DEPTH: usize = 5;
const SEARCH_MAX_VISITED: usize = 20_000;
const SEARCH_MAX_RESULTS: usize = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileBrowserKind {
    /// Raster images (bar background, avatar).
    Image,
    /// Icons for custom modules: raster images and SVG.
    CustomImage,
    Audio,
    MusicDir,
}

impl FileBrowserKind {
    fn extensions(self) -> Option<&'static [&'static str]> {
        match self {
            Self::Image => Some(RASTER_IMAGE_EXTS),
            Self::CustomImage => Some(CUSTOM_IMAGE_EXTS),
            Self::Audio => Some(AUDIO_EXTS),
            Self::MusicDir => None,
        }
    }

    fn image_icon(self) -> &'static str {
        match self {
            Self::Audio => "🔊",
            _ => "🖼",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: std::path::PathBuf,
    /// Path shown to the user, relative to the folder where the search began.
    pub label: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FileBrowser {
    pub dir: Option<std::path::PathBuf>,
    pub dirs: Vec<std::path::PathBuf>,
    pub files: Vec<std::path::PathBuf>,
    pub query: String,
    pub results: Vec<SearchHit>,
}

/// Folder to start browsing from for an existing file or folder path.
pub fn start_dir_for_path(raw: &str) -> Option<std::path::PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let expanded = crate::libraries::util::expand_tilde(trimmed);
    if expanded.is_dir() {
        return Some(expanded);
    }
    expanded
        .parent()
        .filter(|p| p.is_dir())
        .map(std::path::Path::to_path_buf)
}

fn has_wanted_ext(path: &std::path::Path, exts: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| exts.iter().any(|k| ext.eq_ignore_ascii_case(k)))
}

fn sort_by_name(v: &mut [std::path::PathBuf]) {
    v.sort_by_cached_key(|p| {
        p.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase()
    });
}

impl FileBrowser {
    pub fn is_open(&self) -> bool {
        self.dir.is_some()
    }

    pub fn open(&mut self, kind: FileBrowserKind, start: std::path::PathBuf) {
        self.close();
        self.dir = Some(start);
        self.refresh(kind);
    }

    pub fn navigate(&mut self, kind: FileBrowserKind, dir: std::path::PathBuf) {
        self.query.clear();
        self.results.clear();
        self.dir = Some(dir);
        self.refresh(kind);
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    pub fn refresh(&mut self, kind: FileBrowserKind) {
        self.dirs.clear();
        self.files.clear();
        let Some(dir) = &self.dir else {
            return;
        };
        let wanted = kind.extensions();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let hidden = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.'));
                if hidden {
                    continue;
                }
                if p.is_dir() {
                    self.dirs.push(p);
                } else if let Some(exts) = wanted {
                    if p.is_file() && has_wanted_ext(&p, exts) {
                        self.files.push(p);
                    }
                }
            }
        }
        sort_by_name(&mut self.dirs);
        sort_by_name(&mut self.files);
    }

    /// Update the search text and rebuild the results below the current folder.
    pub fn set_query(&mut self, kind: FileBrowserKind, query: String) {
        self.query = query;
        self.results.clear();
        let needle = self.query.trim().to_lowercase();
        if needle.is_empty() {
            return;
        }
        let Some(root) = self.dir.clone() else {
            return;
        };
        self.results = search_below(&root, kind, &needle);
    }
}

fn search_below(root: &std::path::Path, kind: FileBrowserKind, needle: &str) -> Vec<SearchHit> {
    let wanted = kind.extensions();
    let mut hits = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut visited = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        if visited >= SEARCH_MAX_VISITED || hits.len() >= SEARCH_MAX_RESULTS {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut child_dirs = Vec::new();
        for entry in entries.flatten() {
            visited += 1;
            if visited >= SEARCH_MAX_VISITED || hits.len() >= SEARCH_MAX_RESULTS {
                break;
            }
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let label = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            let matched = label.to_lowercase().contains(needle);
            if ft.is_dir() {
                if matched {
                    hits.push(SearchHit {
                        path: path.clone(),
                        label,
                        is_dir: true,
                    });
                }
                if depth + 1 < SEARCH_MAX_DEPTH {
                    child_dirs.push((path, depth + 1));
                }
            } else if ft.is_file()
                && wanted.is_some_and(|exts| has_wanted_ext(&path, exts))
                && matched
            {
                hits.push(SearchHit {
                    path,
                    label,
                    is_dir: false,
                });
            }
        }
        // Keep a stable, shallow-first walk so the cap keeps useful nearby hits.
        for child in child_dirs.into_iter().rev() {
            stack.push(child);
        }
    }
    hits.sort_by_cached_key(|h| h.label.to_lowercase());
    hits
}

/// Render the open browser. Returns `None` when no folder is open.
#[allow(clippy::too_many_arguments)]
pub fn view<'a, M, FNav, FPick, FQuery>(
    browser: &'a FileBrowser,
    kind: FileBrowserKind,
    title: &'a str,
    file_action: &'a str,
    theme: &'a ShellTheme,
    overlay_cut: u32,
    on_nav: FNav,
    on_pick: FPick,
    on_query: FQuery,
    on_cancel: M,
    on_select_current: Option<M>,
) -> Option<Element<'a, M>>
where
    M: Clone + 'a + 'static,
    FNav: Fn(std::path::PathBuf) -> M + 'a,
    FPick: Fn(std::path::PathBuf) -> M + 'a,
    FQuery: Fn(String) -> M + 'a,
{
    let current_dir = browser.dir.as_ref()?;
    let fs_lbl = ((theme.font_size_overlay as f32) * 0.85).round().max(9.0);
    let scale = theme.scale;
    let text_col = theme.text;
    let bg_col = theme.background;
    let surf_col = theme.surface_alt;
    let border_col = theme.border;
    let success_col = theme.success;
    let danger_col = theme.danger;
    let cut = box_cut(scale);

    let nav_btn = |label: String, target: std::path::PathBuf| {
        hex_button(
            text(label).size(fs_lbl).bold().color(text_col),
            Some(on_nav(target)),
            surf_col,
            border_col,
            1.0,
            cut,
            Padding::from([4.0 * scale, 10.0 * scale]),
            Length::Shrink,
        )
    };

    let mut nav_row = row![].spacing(8.0 * scale).align_y(Alignment::Center);
    if let Some(parent) = current_dir.parent() {
        nav_row = nav_row.push(nav_btn("⬆ Up".to_string(), parent.to_path_buf()));
    }
    nav_row = nav_row.push(nav_btn(
        "🏠 Home".to_string(),
        crate::libraries::process::home_dir(),
    ));

    if matches!(kind, FileBrowserKind::Image | FileBrowserKind::CustomImage) {
        if let Some(pics) = dirs::picture_dir().filter(|p| p.exists()) {
            nav_row = nav_row.push(nav_btn("🖼 Pictures".to_string(), pics));
        }
    }
    if kind == FileBrowserKind::Audio {
        if let Some(audio) = dirs::audio_dir().filter(|p| p.exists()) {
            nav_row = nav_row.push(nav_btn("🎵 Music".to_string(), audio));
        }
        let sounds = crate::overlays::settings::alarm_sounds_dir();
        if sounds.is_dir() {
            nav_row = nav_row.push(nav_btn("📂 Sounds".to_string(), sounds));
        }
    }
    if matches!(
        kind,
        FileBrowserKind::Image | FileBrowserKind::CustomImage | FileBrowserKind::Audio
    ) {
        if let Some(dl) = dirs::download_dir().filter(|p| p.exists()) {
            nav_row = nav_row.push(nav_btn("📥 Downloads".to_string(), dl));
        }
    }
    for quick in ["/", "/mnt", "/run/media"] {
        let qp = std::path::PathBuf::from(quick);
        if qp.exists() {
            nav_row = nav_row.push(nav_btn(quick.to_string(), qp));
        }
    }
    nav_row = nav_row.push(row![].width(Length::Fill));
    if let Some(msg) = on_select_current {
        nav_row = nav_row.push(hex_button(
            text("✓ Add This Folder").size(fs_lbl).bold().color(bg_col),
            Some(msg),
            success_col,
            success_col,
            1.0,
            cut,
            Padding::from([5.0 * scale, 12.0 * scale]),
            Length::Shrink,
        ));
    }
    nav_row = nav_row.push(hex_button(
        text("✕ Cancel").size(fs_lbl).bold().color(danger_col),
        Some(on_cancel),
        surf_col,
        danger_col,
        1.0,
        cut,
        Padding::from([5.0 * scale, 12.0 * scale]),
        Length::Shrink,
    ));

    let clear_query_msg = on_query(String::new());
    let mut search_row = row![
        text("Search:")
            .size(fs_lbl)
            .bold()
            .color(text_col)
            .wrapping(iced::widget::text::Wrapping::None),
        text_input("Type part of a file or folder name...", &browser.query,)
            .font(shell_font(iced::font::Weight::Normal))
            .on_input(on_query)
            .padding(6.0 * scale)
            .size(fs_lbl)
            .width(Length::Fill)
            .style(overlay_input_style(theme)),
    ]
    .spacing(8.0 * scale)
    .align_y(Alignment::Center)
    .width(Length::Fill);
    if !browser.query.is_empty() {
        search_row = search_row.push(hex_button(
            text("Clear").size(fs_lbl).bold().color(text_col),
            Some(clear_query_msg),
            surf_col,
            border_col,
            1.0,
            cut,
            Padding::from([4.0 * scale, 10.0 * scale]),
            Length::Shrink,
        ));
    }

    let mut list_col = column![].spacing(6.0 * scale);
    let searching = !browser.query.trim().is_empty();
    let row_bg = Color::from_rgb8(18, 20, 26);

    if searching {
        for hit in &browser.results {
            if hit.is_dir {
                let mut row_item = row![hex_button(
                    text(format!("📁 {}", hit.label))
                        .size(fs_lbl)
                        .color(text_col),
                    Some(on_nav(hit.path.clone())),
                    row_bg,
                    border_col,
                    1.0,
                    cut,
                    Padding::from([6.0 * scale, 10.0 * scale]),
                    Length::Fill,
                )]
                .spacing(8.0 * scale)
                .align_y(Alignment::Center);
                if kind == FileBrowserKind::MusicDir {
                    row_item = row_item.push(hex_button(
                        text("+ Add").size(fs_lbl).bold().color(success_col),
                        Some(on_pick(hit.path.clone())),
                        surf_col,
                        success_col,
                        1.0,
                        cut,
                        Padding::from([6.0 * scale, 10.0 * scale]),
                        Length::Shrink,
                    ));
                }
                list_col = list_col.push(row_item);
            } else {
                list_col = list_col.push(hex_button(
                    row![
                        text(format!("{} {}", kind.image_icon(), hit.label))
                            .size(fs_lbl)
                            .color(success_col),
                        row![].width(Length::Fill),
                        text(file_action).size(fs_lbl).color(text_col),
                    ]
                    .align_y(Alignment::Center),
                    Some(on_pick(hit.path.clone())),
                    row_bg,
                    success_col,
                    1.0,
                    cut,
                    Padding::from([6.0 * scale, 10.0 * scale]),
                    Length::Fill,
                ));
            }
        }
        if browser.results.is_empty() {
            list_col = list_col.push(
                text(format!(
                    "(No matches for \"{}\" in this folder or below)",
                    browser.query.trim()
                ))
                .size(fs_lbl)
                .color(text_col),
            );
        }
    } else {
        for entry in &browser.dirs {
            let name = entry
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let mut row_item = row![hex_button(
                text(format!("📁 {}", name)).size(fs_lbl).color(text_col),
                Some(on_nav(entry.clone())),
                row_bg,
                border_col,
                1.0,
                cut,
                Padding::from([6.0 * scale, 10.0 * scale]),
                Length::Fill,
            )]
            .spacing(8.0 * scale)
            .align_y(Alignment::Center);
            if kind == FileBrowserKind::MusicDir {
                row_item = row_item.push(hex_button(
                    text("+ Add").size(fs_lbl).bold().color(success_col),
                    Some(on_pick(entry.clone())),
                    surf_col,
                    success_col,
                    1.0,
                    cut,
                    Padding::from([6.0 * scale, 10.0 * scale]),
                    Length::Shrink,
                ));
            }
            list_col = list_col.push(row_item);
        }
        for file in &browser.files {
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            list_col = list_col.push(hex_button(
                row![
                    text(format!("{} {}", kind.image_icon(), name))
                        .size(fs_lbl)
                        .color(success_col),
                    row![].width(Length::Fill),
                    text(file_action).size(fs_lbl).color(text_col),
                ]
                .align_y(Alignment::Center),
                Some(on_pick(file.clone())),
                row_bg,
                success_col,
                1.0,
                cut,
                Padding::from([6.0 * scale, 10.0 * scale]),
                Length::Fill,
            ));
        }
        if browser.dirs.is_empty() && browser.files.is_empty() {
            let empty = match kind {
                FileBrowserKind::Image => {
                    "(No folders or PNG/JPG/WEBP/GIF images in this directory)"
                }
                FileBrowserKind::CustomImage => {
                    "(No folders or PNG/JPG/WEBP/GIF/SVG images in this directory)"
                }
                FileBrowserKind::Audio => "(No folders or audio files in this directory)",
                FileBrowserKind::MusicDir => {
                    "(No subdirectories — click 'Add This Folder' to add this directory)"
                }
            };
            list_col = list_col.push(text(empty).size(fs_lbl).color(text_col));
        }
    }

    Some(
        container(
            column![
                text(title)
                    .size(theme.font_size_overlay as f32)
                    .bold()
                    .color(success_col),
                text(current_dir.to_string_lossy().into_owned())
                    .size(fs_lbl)
                    .bold()
                    .color(text_col),
                nav_row.wrap(),
                search_row,
                scrollable(list_col)
                    .style(overlay_scroll_style(theme))
                    .height(Length::Fill)
                    .width(Length::Fill),
            ]
            .spacing(10.0 * scale)
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .padding(Padding {
            top: 0.0,
            right: (overlay_cut as f32) + 16.0,
            bottom: (overlay_cut as f32) + 16.0,
            left: (overlay_cut as f32) + 16.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::{start_dir_for_path, FileBrowser, FileBrowserKind};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mbs-browser-{tag}-{}",
            crate::libraries::process::random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn image_picker_lists_only_images_and_folders() {
        let dir = temp_dir("list");
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        std::fs::write(dir.join("flame.gif"), b"GIF").unwrap();
        std::fs::write(dir.join("photo.JPG"), b"JPG").unwrap();
        std::fs::write(dir.join("icon.svg"), b"SVG").unwrap();
        std::fs::write(dir.join("notes.txt"), b"txt").unwrap();

        let mut b = FileBrowser::default();
        b.open(FileBrowserKind::Image, dir.clone());
        assert_eq!(b.files.len(), 2);
        let names: Vec<String> = b
            .files
            .iter()
            .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_string))
            .collect();
        assert_eq!(names, vec!["flame.gif", "photo.JPG"]);

        b.open(FileBrowserKind::CustomImage, dir.clone());
        let names: Vec<String> = b
            .files
            .iter()
            .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_string))
            .collect();
        assert_eq!(names, vec!["flame.gif", "icon.svg", "photo.JPG"]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_finds_nested_files_and_folders() {
        let dir = temp_dir("search");
        let nested = dir.join("eicons").join("Pony_Wiggle");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("output.gif"), b"GIF").unwrap();
        std::fs::write(dir.join("flame.gif"), b"GIF").unwrap();
        std::fs::write(dir.join("readme.txt"), b"txt").unwrap();

        let mut b = FileBrowser::default();
        b.open(FileBrowserKind::Image, dir.clone());

        b.set_query(FileBrowserKind::Image, "flame".into());
        assert_eq!(b.results.len(), 1);
        assert_eq!(b.results[0].label, "flame.gif");
        assert!(!b.results[0].is_dir);

        b.set_query(FileBrowserKind::Image, "pony".into());
        assert!(b
            .results
            .iter()
            .any(|h| h.is_dir && h.label.contains("Pony_Wiggle")));

        b.set_query(FileBrowserKind::Image, "output".into());
        assert_eq!(b.results.len(), 1);
        assert_eq!(b.results[0].label, "eicons/Pony_Wiggle/output.gif");

        b.set_query(FileBrowserKind::Image, "readme".into());
        assert!(b.results.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_dir_uses_existing_file_parent() {
        let dir = temp_dir("start");
        let file = dir.join("flame.gif");
        std::fs::write(&file, b"GIF").unwrap();
        assert_eq!(
            start_dir_for_path(&file.to_string_lossy()),
            Some(dir.clone())
        );
        assert_eq!(
            start_dir_for_path(&dir.to_string_lossy()),
            Some(dir.clone())
        );
        assert_eq!(start_dir_for_path(""), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
