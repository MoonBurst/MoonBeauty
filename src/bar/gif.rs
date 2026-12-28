//! Shared GIF helpers for bar images.
//!
//! Custom module icons and the bar background both decode animated GIFs one
//! frame at a time and play them on the wall clock. The frame delays and the
//! tolerant decode that keeps frames before a bad frame live here.

use std::path::Path;
use std::time::UNIX_EPOCH;

/// Largest GIF file either bar image will decode.
pub const MAX_GIF_BYTES: u64 = 16 * 1024 * 1024;

/// True when `path` names a GIF file (extension check, any case).
pub fn is_gif_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
}

/// Modification time and length of a file. `None` when it cannot be read.
pub fn file_stamp(path: &Path) -> Option<(u128, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((modified, meta.len()))
}

/// Decode each GIF frame and pass its RGBA buffer through `map`. A frame that
/// fails to decode ends the stream, so a GIF that stops early or misses its
/// trailer still plays the frames before the error. At most `max_frames`
/// frames are kept.
pub fn decode_frames(
    path: &Path,
    file_len: u64,
    max_frames: usize,
    mut map: impl FnMut(image::RgbaImage) -> Option<image::RgbaImage>,
) -> Option<Vec<(u64, image::RgbaImage)>> {
    if file_len > MAX_GIF_BYTES || max_frames == 0 {
        return None;
    }
    use image::AnimationDecoder as _;
    let bytes = std::fs::read(path).ok()?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        let Ok(frame) = frame else { break };
        if frames.len() >= max_frames {
            break;
        }
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay_ms = if denom == 0 {
            100
        } else {
            (u64::from(numer) / u64::from(denom)).clamp(20, 5000)
        };
        let buffer = frame.into_buffer();
        let (w, h) = buffer.dimensions();
        if w == 0 || h == 0 {
            continue;
        }
        if let Some(mapped) = map(buffer) {
            frames.push((delay_ms, mapped));
        }
    }
    (!frames.is_empty()).then_some(frames)
}

/// Frame visible at `now_ms` in a loop of `count` frames lasting `total_ms`:
/// its index and the milliseconds left before the next frame.
pub fn loop_frame(
    count: usize,
    total_ms: u64,
    delay_at: impl Fn(usize) -> u64,
    now_ms: u128,
) -> Option<(usize, u64)> {
    if count == 0 || total_ms == 0 {
        return None;
    }
    let mut pos = (now_ms % u128::from(total_ms)) as u64;
    for i in 0..count {
        let delay = delay_at(i).max(1);
        if pos < delay {
            return Some((i, (delay - pos).max(1)));
        }
        pos -= delay;
    }
    let last = count - 1;
    Some((last, delay_at(last).max(1)))
}

#[cfg(test)]
mod tests {
    use super::loop_frame;

    #[test]
    fn loop_frame_follows_each_delay_and_wraps() {
        let delays = [20u64, 80];
        assert_eq!(loop_frame(2, 100, |i| delays[i], 0), Some((0, 20)));
        assert_eq!(loop_frame(2, 100, |i| delays[i], 19), Some((0, 1)));
        assert_eq!(loop_frame(2, 100, |i| delays[i], 20), Some((1, 80)));
        assert_eq!(loop_frame(2, 100, |i| delays[i], 99), Some((1, 1)));
        assert_eq!(loop_frame(2, 100, |i| delays[i], 100), Some((0, 20)));
        assert_eq!(loop_frame(2, 100, |i| delays[i], 615), Some((0, 5)));
        assert_eq!(loop_frame(0, 0, |_| 20, 0), None);
    }
}
