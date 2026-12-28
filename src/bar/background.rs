//! Optional still image or animated GIF behind the bar.
//!
//! The bar shape clips the picture: every frame is center-cropped to fill the
//! bar, scaled to its pixel size, masked to the bar outline and cached. GIF
//! frames play on the wall clock, like custom module icons.

use crate::bar::gif;
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{point_in_shape, ShapeType, SlantSide};
use crate::libraries::util::{expand_tilde, now_epoch_ms};
use iced::widget::image::Handle;
use iced::Color;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Most bytes the decoded background frames may take together. A long GIF is
/// cut at this many frames so the bar cannot fill memory with images.
const MAX_BACKGROUND_BYTES: u64 = 64 * 1024 * 1024;
/// Most frames kept from one background GIF.
const MAX_BACKGROUND_FRAMES: usize = 400;
/// Largest still image file decoded as a bar background.
const MAX_STILL_BYTES: u64 = 32 * 1024 * 1024;
/// Largest side of a still background image, checked before decoding.
const MAX_STILL_SIDE: u32 = 8192;
/// Supersampling grid used to smooth the edges of the shape mask.
const MASK_SAMPLES: u32 = 4;

#[derive(Clone, PartialEq)]
struct BackgroundKey {
    path: String,
    stamp: (u128, u64),
    width: u32,
    height: u32,
    shape: ShapeType,
    border_width: f32,
    slant_width: f32,
}

struct BackgroundEntry {
    key: BackgroundKey,
    total_ms: u64,
    /// `(delay_ms, frame)`; a still image has one frame with delay 0.
    frames: Vec<(u64, Handle)>,
}

type BackgroundCache = Mutex<Option<BackgroundEntry>>;

fn cache() -> &'static BackgroundCache {
    static CACHE: OnceLock<BackgroundCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Raw background setting expanded to a path, even when it does not exist.
fn configured_path(settings: &ShellSettings) -> Option<PathBuf> {
    let raw = settings.bar.bar_background.trim();
    (!raw.is_empty()).then(|| expand_tilde(raw))
}

/// True when a bar background image is set. Capsules use a see-through fill
/// while this is true so the bar background shows through them.
pub fn enabled(settings: &ShellSettings) -> bool {
    !settings.bar.bar_background.trim().is_empty()
}

/// Fill for bar capsules over a background image: the palette background made
/// see-through so the picture shows, dark enough for the text to stay legible.
pub fn capsule_fill(theme: &ShellTheme) -> Color {
    Color {
        a: theme.background.a * 0.55,
        ..theme.background
    }
}

/// Path of the background GIF to animate, when the setting names a GIF.
pub fn timer_path(settings: &ShellSettings) -> Option<String> {
    let path = configured_path(settings)?;
    if !gif::is_gif_path(&path) || gif::file_stamp(&path).is_none() {
        return None;
    }
    Some(path.to_string_lossy().into_owned())
}

/// Shape of the bar background for the configured bar style.
pub fn bar_shape(settings: &ShellSettings, theme: &ShellTheme) -> ShapeType {
    match settings.bar.bar_shape.as_str() {
        "hexagon" => ShapeType::Hexagon {
            cut: (theme.slant_width * 1.5) as u16,
        },
        "rounded" => ShapeType::Rounded(((theme.slant_width * 1.5) as u16).max(4)),
        "flat" => ShapeType::Flat,
        _ => ShapeType::Slant {
            left: SlantSide::Left,
            right: SlantSide::Right,
        },
    }
}

/// Current background frame for a bar `height` px tall. `None` while the
/// setting is empty, the file is missing or it cannot be decoded.
pub fn frame_handle(
    settings: &ShellSettings,
    theme: &ShellTheme,
    shape: ShapeType,
    height: f32,
    now_ms: u128,
) -> Option<Handle> {
    let path = configured_path(settings)?;
    let width = crate::bar::tooltip_spawn::bar_screen_width(settings).max(1);
    let height = height.round().max(1.0) as u32;
    let bar_h = settings.bar.bar_height.max(1) as f32;
    let slant_width = theme.slant_width * 1.5 * (height as f32 / bar_h);
    let stamp = gif::file_stamp(&path).unwrap_or((0, 0));
    let key = BackgroundKey {
        path: path.to_string_lossy().into_owned(),
        stamp,
        width,
        height,
        shape,
        border_width: theme.border_width,
        slant_width,
    };
    let mut guard = cache().lock().ok()?;
    if guard.as_ref().is_none_or(|entry| entry.key != key) {
        // A missing file is cached as empty too, so a missing path does not
        // trigger a decode attempt on every redraw.
        let loaded = if stamp == (0, 0) {
            None
        } else {
            load_background_frames(
                &path,
                stamp,
                width,
                height,
                shape,
                theme.border_width,
                slant_width,
            )
        };
        let (total_ms, frames) = loaded.unwrap_or((0, Vec::new()));
        *guard = Some(BackgroundEntry {
            key: key.clone(),
            total_ms,
            frames,
        });
    }
    let entry = guard.as_ref()?;
    if entry.frames.len() <= 1 || entry.total_ms == 0 {
        return entry.frames.first().map(|(_, handle)| handle.clone());
    }
    let (idx, _) = gif::loop_frame(
        entry.frames.len(),
        entry.total_ms,
        |i| entry.frames[i].0,
        now_ms,
    )?;
    entry.frames.get(idx).map(|(_, handle)| handle.clone())
}

/// Milliseconds until the background GIF changes to its next frame. Retries
/// at a slower rate when the frames are not loaded yet or the GIF is broken,
/// so a replaced file is picked up without a restart.
pub fn wait_ms(path: &str) -> u64 {
    let Ok(guard) = cache().lock() else {
        return 1000;
    };
    let Some(entry) = guard.as_ref() else {
        return 100;
    };
    if entry.key.path != path || entry.frames.len() <= 1 || entry.total_ms == 0 {
        return 1000;
    }
    gif::loop_frame(
        entry.frames.len(),
        entry.total_ms,
        |i| entry.frames[i].0,
        now_epoch_ms(),
    )
    .map(|(_, remaining)| remaining.max(1))
    .unwrap_or(1000)
}

/// Supersampled alpha mask (0..=255) of the bar shape at `w`×`h`.
fn build_mask(shape: ShapeType, w: u32, h: u32, slant_width: f32, border_width: f32) -> Vec<u8> {
    let wf = w as f32;
    let hf = h as f32;
    let samples = MASK_SAMPLES * MASK_SAMPLES;
    let step = 1.0 / MASK_SAMPLES as f32;
    let mut mask = vec![0u8; (w as usize).saturating_mul(h as usize)];
    for y in 0..h {
        for x in 0..w {
            let mut hits = 0u32;
            for sy in 0..MASK_SAMPLES {
                let py = y as f32 + (sy as f32 + 0.5) * step;
                for sx in 0..MASK_SAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) * step;
                    if point_in_shape(&shape, px, py, wf, hf, slant_width, border_width) {
                        hits += 1;
                    }
                }
            }
            mask[y as usize * w as usize + x as usize] =
                ((hits * 255 + samples / 2) / samples) as u8;
        }
    }
    mask
}

/// Scale `frame` to cover `tw`×`th`, center-cropping the overflow.
fn fit_cover(frame: &image::RgbaImage, tw: u32, th: u32) -> image::RgbaImage {
    let (fw, fh) = frame.dimensions();
    if fw == 0 || fh == 0 || tw == 0 || th == 0 {
        return image::RgbaImage::new(tw.max(1), th.max(1));
    }
    let target_ratio = tw as f32 / th as f32;
    let src_ratio = fw as f32 / fh as f32;
    let (cw, ch) = if src_ratio > target_ratio {
        (
            ((fh as f32) * target_ratio)
                .round()
                .clamp(1.0, fw as f32) as u32,
            fh,
        )
    } else {
        (
            fw,
            ((fw as f32) / target_ratio)
                .round()
                .clamp(1.0, fh as f32) as u32,
        )
    };
    if cw == fw && ch == fh && fw == tw && fh == th {
        return frame.clone();
    }
    let x = (fw - cw) / 2;
    let y = (fh - ch) / 2;
    let cropped = image::imageops::crop_imm(frame, x, y, cw, ch).to_image();
    if cw == tw && ch == th {
        return cropped;
    }
    image::imageops::resize(
        &cropped,
        tw.max(1),
        th.max(1),
        image::imageops::FilterType::Triangle,
    )
}

/// Fit a frame to the bar and apply the bar shape's alpha mask.
fn mask_and_fit(frame: image::RgbaImage, tw: u32, th: u32, mask: &[u8]) -> image::RgbaImage {
    let mut out = fit_cover(&frame, tw, th);
    for (pixel, &coverage) in out.pixels_mut().zip(mask.iter()) {
        if coverage < 255 {
            pixel[3] = ((u16::from(pixel[3]) * u16::from(coverage) + 127) / 255) as u8;
        }
    }
    out
}

fn handle_from_image(image: image::RgbaImage) -> Handle {
    let (w, h) = image.dimensions();
    Handle::from_rgba(w, h, image.into_raw())
}

fn max_background_frames(w: u32, h: u32) -> usize {
    let bytes_per_frame = u64::from(w)
        .saturating_mul(u64::from(h))
        .saturating_mul(4)
        .max(1);
    ((MAX_BACKGROUND_BYTES / bytes_per_frame) as usize).clamp(1, MAX_BACKGROUND_FRAMES)
}

/// Decode the background file into ready-to-draw frames: `(total_ms, frames)`.
/// A still image, or a one-frame GIF, has `total_ms == 0`.
fn load_background_frames(
    path: &Path,
    stamp: (u128, u64),
    width: u32,
    height: u32,
    shape: ShapeType,
    border_width: f32,
    slant_width: f32,
) -> Option<(u64, Vec<(u64, Handle)>)> {
    if width == 0 || height == 0 {
        return None;
    }
    let mask = build_mask(shape, width, height, slant_width, border_width);
    if gif::is_gif_path(path) {
        let max_frames = max_background_frames(width, height);
        let decoded = gif::decode_frames(path, stamp.1, max_frames, |buffer| {
            Some(mask_and_fit(buffer, width, height, &mask))
        })?;
        let mut total_ms = 0u64;
        let mut frames = Vec::with_capacity(decoded.len());
        for (delay_ms, image) in decoded {
            total_ms += delay_ms;
            frames.push((delay_ms, handle_from_image(image)));
        }
        if frames.len() <= 1 {
            total_ms = 0;
        }
        Some((total_ms, frames))
    } else {
        if stamp.1 > MAX_STILL_BYTES {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        let dims = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok());
        match dims {
            Some((w, h)) if w > 0 && h > 0 && w <= MAX_STILL_SIDE && h <= MAX_STILL_SIDE => {}
            _ => return None,
        }
        let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let masked = mask_and_fit(image, width, height, &mask);
        Some((0, vec![(0, handle_from_image(masked))]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::path::PathBuf;

    fn write_temp_gif(tag: &str, width: u32, height: u32, frames: &[(u8, u32)]) -> PathBuf {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame};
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
            "moonbeauty-bar-bg-test-{}-{tag}.gif",
            std::process::id()
        ));
        std::fs::write(&path, &bytes).expect("write temp gif");
        path
    }

    #[test]
    fn mask_clears_pixels_outside_the_bar_outline() {
        let slant = ShapeType::Slant {
            left: SlantSide::Left,
            right: SlantSide::Right,
        };
        let mask = build_mask(slant, 60, 30, 10.0, 2.0);
        let alpha = |x: usize, y: usize| mask[y * 60 + x];
        assert_eq!(alpha(30, 15), 255);
        assert_eq!(alpha(1, 28), 0);
        assert!(alpha(5, 2) > 0);
        let flat = build_mask(ShapeType::Flat, 60, 30, 0.0, 2.0);
        assert_eq!(flat[0], 0);
        assert_eq!(flat[15 * 60 + 30], 255);
    }

    #[test]
    fn background_image_crops_to_fill_the_bar() {
        let source = RgbaImage::from_fn(200, 200, |x, _| {
            if x < 100 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 0, 255, 255])
            }
        });
        let fitted = fit_cover(&source, 100, 20);
        assert_eq!(fitted.dimensions(), (100, 20));
        assert!(fitted.get_pixel(10, 10)[0] > 200);
        assert!(fitted.get_pixel(90, 10)[2] > 200);
    }

    #[test]
    fn animated_gif_background_keeps_frame_delays() {
        let path = write_temp_gif("animated", 8, 8, &[(30, 20), (220, 80)]);
        let stamp = gif::file_stamp(&path).expect("stamp");
        let (total_ms, frames) =
            load_background_frames(&path, stamp, 32, 8, ShapeType::Flat, 0.0, 0.0)
                .expect("load frames");
        assert_eq!(frames.len(), 2);
        assert_eq!(total_ms, 100);
        assert_eq!((frames[0].0, frames[1].0), (20, 80));
        match &frames[0].1 {
            Handle::Rgba { width, height, .. } => assert_eq!((*width, *height), (32, 8)),
            _ => panic!("background frames must be RGBA handles"),
        }
        assert_eq!(
            gif::loop_frame(frames.len(), total_ms, |i| frames[i].0, 0),
            Some((0, 20))
        );
        assert_eq!(
            gif::loop_frame(frames.len(), total_ms, |i| frames[i].0, 20),
            Some((1, 80))
        );
        let _ = std::fs::remove_file(&path);
    }
}
