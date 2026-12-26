//! Screenshot capture + annotator.
//!
//! Contents:
//! - `capture`   : grim wrappers (fullscreen / per-output PNG capture)
//! - `output`    : swaymsg output listing
//! - `fragment`  : per-monitor freeze-frame selector (cross-monitor drag state)
//! - `annotator` : annotation UI (rect/ellipse/arrow/pen/text/counter/redact)
//! - `ipc`       : Unix socket listener for --annotator-surface commands

pub(crate) const MAGICK_LIMITS: [&str; 15] = [
    "-limit", "memory", "512MiB", "-limit", "map", "1GiB", "-limit", "disk", "2GiB", "-limit",
    "width", "16384", "-limit", "height", "16384",
];

/// Memoized: each probe spawns a subprocess, and the clipboard ingest path
/// asks for this per item. As with `find_bin`, the answer is fixed for the
/// life of the process, so ImageMagick added mid-session is picked up on the
/// next start rather than on the next call.
pub(crate) fn magick_or_convert() -> Option<&'static str> {
    static RESOLVED: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    *RESOLVED.get_or_init(probe_magick)
}

fn probe_magick() -> Option<&'static str> {
    if std::process::Command::new("magick")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        Some("magick")
    } else if std::process::Command::new("convert")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        Some("convert")
    } else {
        None
    }
}

pub mod annotator;
pub mod capture;
pub mod fragment;
pub mod ocr;
pub mod output;

pub use annotator::{save_annotated_image, AnnotatorMessage, AnnotatorOverlay};

pub mod watermark;

pub use watermark::{add_plate_watermark, reveal};

pub mod cli;
