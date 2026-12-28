use super::{label, set_label_width, CapsuleAction};
use crate::bar::gif;
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::settings::{
    CustomModuleDef, CustomTestItem, ReadoutSeverity, ShellSettings,
};
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::util::{expand_tilde, now_epoch_ms, truncate_chars};
use iced::{Color, Element};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

pub(super) fn render<'a, Message: 'a>(
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let col = theme.text;
    let elem = label::<Message>(vec![("Custom".to_string(), col)], theme.font_size_normal);
    (elem, CapsuleAction::OpenOverlay("custom".into()), col)
}

fn test_cycle_step(poll_ms: u64, now_ms: u128) -> u128 {
    now_ms / u128::from(poll_ms.max(250))
}

fn test_cycle_index(count: usize, poll_ms: u64, now_ms: u128) -> usize {
    if count == 0 {
        return 0;
    }
    (test_cycle_step(poll_ms, now_ms) as usize) % count
}

struct GifFrame {
    delay_ms: u64,
    handle: iced::widget::image::Handle,
}

struct GifFrames {
    /// Modification time and byte length of the file the frames came from.
    stamp: (u128, u64),
    total_ms: u64,
    frames: Vec<GifFrame>,
}

type GifCache = Mutex<HashMap<String, GifFrames>>;

fn gif_cache() -> &'static GifCache {
    static CACHE: OnceLock<GifCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Bar icons draw at a few dozen pixels. Full-size GIF frames would fill the
/// image atlas with megabytes per frame and can fail to show, so scale large
/// frames down once when they load.
const MAX_GIF_SIDE: u32 = 256;

fn fit_gif_frame(buffer: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = buffer.dimensions();
    let side = w.max(h);
    if side <= MAX_GIF_SIDE {
        return buffer;
    }
    let scale = MAX_GIF_SIDE as f32 / side as f32;
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    image::imageops::resize(&buffer, nw, nh, image::imageops::FilterType::Triangle)
}

/// Decode every frame of a GIF so the bar can play the loop itself. The iced
/// image widget only shows the first frame of an animated GIF.
fn load_gif_frames(path: &Path, stamp: (u128, u64)) -> Option<GifFrames> {
    // The shared decoder keeps the frames decoded before a bad frame, so some
    // web GIFs that stop early or miss their trailer still play.
    let decoded = gif::decode_frames(path, stamp.1, usize::MAX, |buffer| {
        Some(fit_gif_frame(buffer))
    })?;
    let mut frames = Vec::with_capacity(decoded.len());
    let mut total_ms = 0u64;
    for (delay_ms, buffer) in decoded {
        let (w, h) = buffer.dimensions();
        total_ms += delay_ms;
        frames.push(GifFrame {
            delay_ms,
            handle: iced::widget::image::Handle::from_rgba(w, h, buffer.into_raw()),
        });
    }
    Some(GifFrames {
        stamp,
        total_ms: total_ms.max(1),
        frames,
    })
}

/// Run `f` on a GIF's cached frames, decoding them first when the file is new
/// or has changed.
fn with_gif_frames<T>(path: &Path, f: impl FnOnce(&GifFrames) -> T) -> Option<T> {
    let key = path.to_string_lossy().into_owned();
    let stamp = gif::file_stamp(path)?;
    let mut cache = gif_cache().lock().ok()?;
    let stale = cache.get(&key).is_none_or(|gif| gif.stamp != stamp);
    if stale {
        let loaded = load_gif_frames(path, stamp)?;
        if cache.len() >= 32 && !cache.contains_key(&key) {
            cache.clear();
        }
        cache.insert(key.clone(), loaded);
    }
    cache.get(&key).map(f)
}

/// Current frame of a GIF at `now_ms`, decoding and caching it on first use or
/// when the file changes.
fn gif_frame_handle(path: &Path, now_ms: u128) -> Option<iced::widget::image::Handle> {
    with_gif_frames(path, |cached| {
        let (idx, _) = gif::loop_frame(
            cached.frames.len(),
            cached.total_ms,
            |i| cached.frames[i].delay_ms,
            now_ms,
        )?;
        cached.frames.get(idx).map(|frame| frame.handle.clone())
    })
    .flatten()
}

/// Milliseconds until the GIF changes from the frame visible at `now_ms`.
fn gif_remaining_ms(path: &Path, now_ms: u128) -> Option<u64> {
    with_gif_frames(path, |cached| {
        gif::loop_frame(
            cached.frames.len(),
            cached.total_ms,
            |i| cached.frames[i].delay_ms,
            now_ms,
        )
        .map(|(_, remaining)| remaining.max(1))
    })
    .flatten()
}

/// Timing of one active custom module test cycle for the bar's redraw stream.
/// It is the subscription key, so it changes only with the cycle's timing.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TestCycleTimer {
    poll_ms: u64,
    /// One entry per cycle item: the expanded path for a GIF, else None.
    gif_paths: Vec<Option<String>>,
}

/// Redraw timer inputs for active test cycles that need timed redraws: two or
/// more cycle items, or a GIF. None when no module needs a timer.
pub fn test_cycle_timers(settings: &ShellSettings) -> Option<Vec<TestCycleTimer>> {
    let mut timers = Vec::new();
    for def in &settings.modules.custom_modules {
        if !settings.is_capsule_active(&def.id) {
            continue;
        }
        let items = def.test_cycle_items();
        if items.is_empty() {
            continue;
        }
        let gif_paths: Vec<Option<String>> = items
            .iter()
            .map(|item| match item {
                CustomTestItem::Image(raw) => {
                    let path = expand_tilde(raw);
                    gif::is_gif_path(&path).then(|| path.to_string_lossy().into_owned())
                }
                CustomTestItem::Text(_) => None,
            })
            .collect();
        if items.len() < 2 && !gif_paths.iter().any(Option::is_some) {
            continue;
        }
        timers.push(TestCycleTimer {
            poll_ms: def.poll_ms,
            gif_paths,
        });
    }
    (!timers.is_empty()).then_some(timers)
}

/// Milliseconds until the next visible test-cycle change: a GIF frame, the
/// next cycle item, or a retry for a GIF that failed to decode.
pub fn test_cycle_wait_ms(timers: &[TestCycleTimer]) -> u64 {
    let now_ms = now_epoch_ms();
    let mut wait = u64::MAX;
    for timer in timers {
        let count = timer.gif_paths.len();
        if count == 0 {
            continue;
        }
        let step_ms = timer.poll_ms.max(250);
        let step = test_cycle_step(timer.poll_ms, now_ms);
        if count > 1 {
            let next_step = (step + 1) * u128::from(step_ms);
            wait = wait.min(next_step.saturating_sub(now_ms).max(1) as u64);
        }
        let idx = (step as usize) % count;
        if let Some(Some(path)) = timer.gif_paths.get(idx) {
            if let Some(remaining) = gif_remaining_ms(Path::new(path), now_ms) {
                wait = wait.min(remaining);
            } else if count == 1 {
                // Broken or too large: a still icon shows instead. Check
                // again later in case the file is fixed or replaced.
                wait = wait.min(1000);
            }
        }
    }
    if wait == u64::MAX {
        1000
    } else {
        wait.max(1)
    }
}

/// Show the current item of the bar test cycle, when the module has one.
/// The subscription wakes the view on GIF frame and cycle boundaries.
fn render_test_cycle<'a, Message: 'a>(
    def: &CustomModuleDef,
    settings: &ShellSettings,
    theme: &ShellTheme,
) -> Option<(Element<'a, Message>, CapsuleAction, Color)> {
    let items = def.test_cycle_items();
    if items.is_empty() {
        return None;
    }
    let now_ms = now_epoch_ms();
    let idx = test_cycle_index(items.len(), def.poll_ms, now_ms);
    let action = CapsuleAction::OpenOverlay(def.id.clone());
    let (elem, border) = match &items[idx] {
        CustomTestItem::Text(text) => (
            label::<Message>(
                vec![(truncate_chars(text, 128), theme.text)],
                theme.font_size_normal,
            ),
            theme.border,
        ),
        CustomTestItem::Image(raw_path) => {
            let path = expand_tilde(raw_path);
            if path.is_file() {
                let box_h = crate::bar::geometry::capsule_box_height_for(settings, &def.id);
                let icon = (box_h - 6.0).max(10.0);
                set_label_width(icon);
                let is_gif = gif::is_gif_path(&path);
                let path_text = path.to_string_lossy();
                let elem: Element<'a, Message> = if is_gif {
                    match gif_frame_handle(&path, now_ms) {
                        Some(handle) => iced::widget::image(handle)
                            .width(iced::Length::Fixed(icon))
                            .height(iced::Length::Fixed(icon))
                            .content_fit(iced::ContentFit::Contain)
                            .into(),
                        None => crate::libraries::ui::path_icon::<Message>(
                            &path_text,
                            icon,
                            iced::ContentFit::Contain,
                        ),
                    }
                } else {
                    crate::libraries::ui::path_icon::<Message>(
                        &path_text,
                        icon,
                        iced::ContentFit::Contain,
                    )
                };
                (elem, theme.border)
            } else {
                let msg = truncate_chars(&format!("missing image: {raw_path}"), 128);
                (
                    label::<Message>(vec![(msg, theme.danger)], theme.font_size_normal),
                    theme.danger,
                )
            }
        }
    };
    Some((elem, action, border))
}

pub(super) fn render_user<'a, Message: 'a>(
    def: &CustomModuleDef,
    telemetry: &'a UnifiedTelemetry,
    settings: &ShellSettings,
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    if let Some(out) = render_test_cycle::<Message>(def, settings, theme) {
        return out;
    }
    let status = telemetry.custom_modules.get(&def.id);
    let txt = status
        .map(|s| s.bar_text.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(def.name.as_str())
        .to_string();
    let (fg, border) = match status
        .map(|s| s.severity)
        .unwrap_or(ReadoutSeverity::Normal)
    {
        ReadoutSeverity::Danger => (theme.danger, theme.danger),
        ReadoutSeverity::Warning => (theme.warning, theme.warning),
        ReadoutSeverity::Success => (theme.success, theme.border),
        ReadoutSeverity::Normal => (theme.text, theme.border),
    };
    let elem = label::<Message>(vec![(txt, fg)], theme.font_size_normal);
    (elem, CapsuleAction::OpenOverlay(def.id.clone()), border)
}

pub(super) fn fallback<'a, Message: 'a>(
    id: &str,
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let elem = label::<Message>(
        vec![(id.to_uppercase(), theme.text)],
        theme.font_size_normal,
    );
    (
        elem,
        CapsuleAction::OpenOverlay(id.to_string()),
        theme.border,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        gif_remaining_ms, test_cycle_index, test_cycle_timers, test_cycle_wait_ms, with_gif_frames,
        TestCycleTimer,
    };
    use crate::libraries::config::settings::ShellSettings;
    use std::path::PathBuf;

    #[test]
    fn test_cycle_index_wraps_and_uses_the_poll_interval() {
        assert_eq!(test_cycle_index(3, 1000, 0), 0);
        assert_eq!(test_cycle_index(3, 1000, 999), 0);
        assert_eq!(test_cycle_index(3, 1000, 1000), 1);
        assert_eq!(test_cycle_index(3, 1000, 2000), 2);
        assert_eq!(test_cycle_index(3, 1000, 3000), 0);
        // Short intervals clamp to the same 250 ms floor as poll_ms.
        assert_eq!(test_cycle_index(2, 10, 249), 0);
        assert_eq!(test_cycle_index(2, 10, 250), 1);
    }

    fn timers(json: &str) -> Option<Vec<TestCycleTimer>> {
        let settings: ShellSettings = serde_json::from_str(json).expect("parse settings");
        test_cycle_timers(&settings)
    }

    #[test]
    fn test_cycle_timers_cover_steps_and_gifs_only() {
        let still = timers(
            r#"{"bar_center":["custom:a"],"custom_modules":[{"id":"custom:a","name":"A","test_cycle":"only text"}]}"#,
        );
        assert!(still.is_none());
        let steps = timers(
            r#"{"bar_center":["custom:a"],"custom_modules":[{"id":"custom:a","name":"A","poll_ms":1500,"test_cycle":"one | two"}]}"#,
        )
        .expect("step timer");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].poll_ms, 1500);
        assert_eq!(steps[0].gif_paths.len(), 2);
        assert!(steps[0].gif_paths.iter().all(Option::is_none));
        let gif = timers(
            r#"{"bar_center":["custom:a"],"custom_modules":[{"id":"custom:a","name":"A","test_cycle":"image:/tmp/pet.GIF"}]}"#,
        )
        .expect("gif timer");
        assert_eq!(gif[0].gif_paths, vec![Some("/tmp/pet.GIF".to_string())]);
        let inactive = timers(
            r#"{"bar_center":[],"bar_left":[],"bar_right":[],"bar_bottom":[],"custom_modules":[{"id":"custom:a","name":"A","test_cycle":"image:/tmp/pet.gif"}]}"#,
        );
        assert!(inactive.is_none());
    }

    #[test]
    fn test_cycle_wait_lands_on_the_next_step() {
        let timer = TestCycleTimer {
            poll_ms: 1000,
            gif_paths: vec![None, None],
        };
        let wait = test_cycle_wait_ms(&[timer]);
        assert!((1..=1000).contains(&wait), "wait {wait}");
        let fast = TestCycleTimer {
            poll_ms: 10,
            gif_paths: vec![None, None],
        };
        let wait = test_cycle_wait_ms(&[fast]);
        assert!((1..=250).contains(&wait), "wait {wait}");
    }

    fn write_temp_gif(tag: &str, frames: &[(u8, u32)]) -> PathBuf {
        write_temp_gif_sized(tag, 2, 2, frames)
    }

    fn write_temp_gif_sized(tag: &str, width: u32, height: u32, frames: &[(u8, u32)]) -> PathBuf {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame, Rgba, RgbaImage};
        let mut bytes = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut bytes);
            for (shade, delay_ms) in frames {
                let image =
                    RgbaImage::from_pixel(width, height, Rgba([*shade, *shade, *shade, 255]));
                let frame =
                    Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(*delay_ms, 1));
                encoder.encode_frame(frame).expect("encode gif frame");
            }
        }
        let path = std::env::temp_dir().join(format!(
            "moonbeauty-gif-test-{}-{tag}.gif",
            std::process::id()
        ));
        std::fs::write(&path, &bytes).expect("write temp gif");
        path
    }

    #[test]
    fn gif_remaining_ms_follows_each_frame_delay_and_loops() {
        let path = write_temp_gif("delays", &[(10, 20), (200, 80)]);
        assert_eq!(gif_remaining_ms(&path, 0), Some(20));
        assert_eq!(gif_remaining_ms(&path, 19), Some(1));
        assert_eq!(gif_remaining_ms(&path, 20), Some(80));
        assert_eq!(gif_remaining_ms(&path, 99), Some(1));
        assert_eq!(gif_remaining_ms(&path, 100), Some(20));
        assert_eq!(gif_remaining_ms(&path, 615), Some(5));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn large_gif_frames_scale_down_to_the_bar_cap() {
        let path = write_temp_gif_sized("large", 300, 150, &[(10, 20), (200, 20)]);
        let dims = with_gif_frames(&path, |gif| match &gif.frames[0].handle {
            iced::widget::image::Handle::Rgba { width, height, .. } => (*width, *height),
            _ => (0, 0),
        });
        assert_eq!(dims, Some((256, 128)));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_gif_missing_its_trailer_still_plays_its_frames() {
        let path = write_temp_gif("notrailer", &[(10, 20), (200, 80)]);
        let mut bytes = std::fs::read(&path).expect("read temp gif");
        bytes.pop();
        let cut = std::env::temp_dir().join(format!(
            "moonbeauty-gif-test-{}-cut.gif",
            std::process::id()
        ));
        std::fs::write(&cut, bytes).expect("write cut gif");
        assert_eq!(gif_remaining_ms(&cut, 0), Some(20));
        assert_eq!(gif_remaining_ms(&cut, 20), Some(80));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&cut);
    }
}
