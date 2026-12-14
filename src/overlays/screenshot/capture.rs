//! Freeze-frame capture via grim.

/// Capture as raw pixels.
///
/// `grim -t ppm` skips PNG encoding. On three 2560x1440 outputs a PNG capture
/// took 0.67–0.81 s and the app then spent 68 ms decoding it; the raw PPM
/// capture takes 0.30 s and turning it into RGBA costs 24 ms.
pub fn capture_rgba(name: Option<&str>) -> Result<image::RgbaImage, String> {
    // Resolved the same way the bar cover and the amogus scan resolve it, so a
    // systemd unit with a thinner PATH still finds a system-profile grim.
    let grim = crate::libraries::process::find_bin("grim", &["/run/current-system/sw/bin/grim"])
        .ok_or("grim not found in PATH or /run/current-system/sw/bin")?;
    let mut cmd = std::process::Command::new(grim);
    if let Some(n) = name {
        cmd.args(["-o", n]);
    }
    cmd.args(["-t", "ppm", "-"]);
    let output = cmd.output().map_err(|e| format!("grim spawn: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("grim failed: {}", err.trim()));
    }
    ppm_to_rgba(&output.stdout)
}

/// Parse a binary (P6) PPM into RGBA.
fn ppm_to_rgba(buf: &[u8]) -> Result<image::RgbaImage, String> {
    if !buf.starts_with(b"P6") {
        return Err("grim did not emit a P6 PPM".into());
    }
    let mut pos = 2;
    let mut header = [0usize; 3];
    for value in &mut header {
        // Whitespace and `#` comments may separate the header fields.
        loop {
            while pos < buf.len() && buf[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < buf.len() && buf[pos] == b'#' {
                while pos < buf.len() && buf[pos] != b'\n' {
                    pos += 1;
                }
            } else {
                break;
            }
        }
        let start = pos;
        while pos < buf.len() && buf[pos].is_ascii_digit() {
            pos += 1;
        }
        *value = std::str::from_utf8(&buf[start..pos])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or("bad PPM header")?;
    }
    // The header ends with one whitespace byte; the pixel data follows it.
    pos += 1;
    let [w, h, maxval] = header;
    if maxval != 255 {
        return Err(format!("unsupported PPM maxval {maxval}"));
    }
    let need = w
        .checked_mul(h)
        .and_then(|v| v.checked_mul(3))
        .ok_or("PPM dimensions overflow")?;
    let body = buf.get(pos..pos + need).ok_or_else(|| {
        format!(
            "short PPM body: {} of {need} bytes",
            buf.len().saturating_sub(pos)
        )
    })?;
    let mut pixels = vec![0u8; w * h * 4];
    for (i, px) in body.as_chunks::<3>().0.iter().enumerate() {
        let o = i * 4;
        pixels[o..o + 3].copy_from_slice(px);
        pixels[o + 3] = 255;
    }
    image::RgbaImage::from_raw(w as u32, h as u32, pixels)
        .ok_or_else(|| "PPM dimensions overflow u32".to_string())
}

#[cfg(test)]
mod tests {
    use super::ppm_to_rgba;

    #[test]
    fn parses_comment_header_and_pixels() {
        let mut buf = b"P6\n# made by grim\n2 1\n255\n".to_vec();
        buf.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let img = ppm_to_rgba(&buf).expect("parse");
        assert_eq!((img.width(), img.height()), (2, 1));
        assert_eq!(img.get_pixel(0, 0).0, [1, 2, 3, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [4, 5, 6, 255]);
    }

    #[test]
    fn rejects_short_body_and_png() {
        assert!(ppm_to_rgba(b"P6\n2 1\n255\n\x01\x02\x03").is_err());
        assert!(ppm_to_rgba(b"\x89PNG").is_err());
    }
}
