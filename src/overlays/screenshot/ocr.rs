//! Text extraction for a dragged region of the annotator image.
//!
//! The crop is decoded from the source image, upscaled, turned into a
//! dark-on-light grayscale image, and passed to tesseract. Tesseract is
//! already a runtime dependency (see `flake.nix`), so this adds no new
//! tool or model to the package.

use iced::Point;
use std::path::Path;

/// Read the text inside the `start`..`end` box (image pixels) of `source`.
pub fn ocr_region(source: &Path, start: Point, end: Point) -> Result<String, String> {
    crate::overlays::screenshot::annotator::register_jxl_decoder();
    let img = image::open(source).map_err(|e| format!("decode image: {e}"))?;

    let max_w = img.width();
    let max_h = img.height();
    let x0 = start.x.min(end.x).floor().clamp(0.0, max_w as f32) as u32;
    let y0 = start.y.min(end.y).floor().clamp(0.0, max_h as f32) as u32;
    let x1 = start.x.max(end.x).ceil().clamp(0.0, max_w as f32) as u32;
    let y1 = start.y.max(end.y).ceil().clamp(0.0, max_h as f32) as u32;
    let rw = x1.saturating_sub(x0);
    let rh = y1.saturating_sub(y0);
    if rw < 4 || rh < 4 {
        return Err("Selection is too small".into());
    }

    let crop = image::imageops::crop_imm(&img, x0, y0, rw, rh).to_image();

    // Small UI text reads better at 2x. Skip huge crops to bound memory.
    let crop = if (rw as u64 * rh as u64) <= 4_000_000 {
        image::imageops::resize(&crop, rw * 2, rh * 2, image::imageops::FilterType::Lanczos3)
    } else {
        crop
    };

    // Tesseract expects dark text on a light background. Invert dark themes.
    let mut gray = image::DynamicImage::ImageRgba8(crop).to_luma8();
    let total = gray.len().max(1) as u64;
    let sum: u64 = gray.pixels().map(|p| p[0] as u64).sum();
    if sum / total < 128 {
        for p in gray.pixels_mut() {
            p[0] = 255 - p[0];
        }
    }

    let tesseract =
        crate::libraries::process::find_bin("tesseract", &["/run/current-system/sw/bin/tesseract"])
            .ok_or("tesseract not found")?;

    let dir = crate::libraries::process::mbs_subdir("mbs-annotator");
    let tmp = dir.join(format!(
        "mbs-ocr-{}.png",
        crate::libraries::process::random_token()
    ));
    gray.save(&tmp).map_err(|e| format!("write crop: {e}"))?;

    let out = std::process::Command::new(tesseract)
        .arg(&tmp)
        .args(["stdout", "--psm", "6", "-c", "preserve_interword_spaces=1"])
        .env_remove("LD_LIBRARY_PATH")
        .output();
    let _ = std::fs::remove_file(&tmp);

    let out = out.map_err(|e| format!("run tesseract: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "tesseract failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout)
        .replace('\u{000c}', "")
        .trim()
        .to_string();
    if text.is_empty() {
        return Err("No text found".into());
    }
    Ok(text)
}
