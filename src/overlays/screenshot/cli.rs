use super::capture;
use super::fragment;
use super::output;
use crate::libraries::ipc::{IpcCommand, OverlayTarget};
use crate::libraries::process::resolve_exe;

use crate::libraries::ipc::send_ipc_sync;

pub fn run_fragment(args: &[String]) {
    // Temporary: verify freeze-frame capture works before UI build
    // Child: render freeze-frame selector, write crop to disk
    if args.iter().any(|a| a == "--freeze-fragment") {
        let idx = args.iter().position(|a| a == "--freeze-fragment").unwrap();
        let monitor = args.get(idx + 1).cloned().unwrap_or_default();
        let gx: i32 = args.get(idx + 2).and_then(|s| s.parse().ok()).unwrap_or(0);
        let gy: i32 = args.get(idx + 3).and_then(|s| s.parse().ok()).unwrap_or(0);
        let local_png = args.get(idx + 4).cloned().unwrap_or_default();
        let state_file = args.get(idx + 5).cloned().unwrap_or_default();
        if monitor.is_empty() || local_png.is_empty() || state_file.is_empty() {
            eprintln!("usage: --freeze-fragment <name> <gx> <gy> <local.png> <state_file>");
            std::process::exit(2);
        }
        // The selector draws with the same renderer settings as the bar. This
        // is a GUI command dispatched before the normal start-up path, so it
        // has to apply the renderer env itself. Without it the selector falls
        // back to the default adapter and can come up black next to a bar that
        // is pinned to another GPU.
        let settings = crate::libraries::config::ShellSettings::load();
        crate::app::render_env::apply_renderer_env(&settings);
        match fragment::run(
            monitor,
            gx,
            gy,
            std::path::PathBuf::from(local_png),
            std::path::PathBuf::from(state_file),
        ) {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                eprintln!("[freeze-fragment] {e}");
                std::process::exit(1);
            }
        }
    }
}

fn encode_png(img: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut buf),
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )
    .ok()?;
    Some(buf)
}

fn write_new(path: &std::path::Path, bytes: &[u8]) -> bool {
    use std::io::Write as _;
    match crate::libraries::process::private_create_new(path) {
        Ok(mut f) => {
            if f.write_all(bytes).is_ok() {
                return true;
            }
            let _ = std::fs::remove_file(path);
            false
        }
        Err(_) => false,
    }
}

fn save_rgba_png(path: &std::path::Path, img: image::RgbaImage) -> bool {
    encode_png(&img).is_some_and(|bytes| write_new(path, &bytes))
}

/// One monitor's captured image and crop file.
type Shot = (String, i32, i32, std::path::PathBuf, image::RgbaImage);

/// Capture one output and write its crop file.
fn capture_one(name: &str, x: i32, y: i32) -> Result<Shot, String> {
    let img = capture::capture_rgba(Some(name))?;
    let png = encode_png(&img).ok_or_else(|| format!("crop encode failed: {name}"))?;
    let path = crate::libraries::process::mbs_unique_tmp(&format!("mbs-freeze-{name}"), "png");
    if !write_new(&path, &png) {
        return Err(format!("crop write failed: {}", path.display()));
    }
    Ok((name.to_string(), x, y, path, img))
}

/// Start the selector window for one captured output.
fn spawn_fragment(
    exe: &std::path::Path,
    name: &str,
    x: i32,
    y: i32,
    path: &std::path::Path,
    state_file: &std::path::Path,
) -> Result<std::process::Child, String> {
    std::process::Command::new(exe)
        .args([
            "--freeze-fragment",
            name,
            &x.to_string(),
            &y.to_string(),
            path.to_str().unwrap_or(""),
            state_file.to_str().unwrap_or(""),
        ])
        .spawn()
        .map_err(|e| format!("spawn {name} failed: {e}"))
}

/// True when every pixel is pure black. Sway can return all-black frames from
/// screen capture after a GPU reset; showing one fullscreen would black out all
/// monitors and save a black screenshot.
fn is_all_black(img: &image::RgbaImage) -> bool {
    img.as_raw()
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0)
}

pub fn run_orchestrator(args: &[String]) {
    // Orchestrator: capture every output → spawn one selector per output → report crop
    if args.iter().any(|a| a == "--screenshot") {
        let outputs = output::list_all_outputs();
        if outputs.is_empty() {
            eprintln!("[screenshot] no outputs found");
            std::process::exit(1);
        }

        // The full image's origin corresponds to (min_x, min_y) in global space.
        let min_x = outputs.iter().map(|(_, x, _, _, _)| *x).min().unwrap_or(0);
        let min_y = outputs.iter().map(|(_, _, y, _, _)| *y).min().unwrap_or(0);
        let max_x = outputs
            .iter()
            .map(|(_, x, _, w, _)| *x + *w as i32)
            .max()
            .unwrap_or(0);
        let max_y = outputs
            .iter()
            .map(|(_, _, y, _, h)| *y + *h as i32)
            .max()
            .unwrap_or(0);

        let state_file = crate::libraries::process::mbs_unique_tmp("mbs-freeze-state", "txt");
        fragment::write_state_file(&state_file, "idle", 0, 0, 0, 0);

        // One grim per output, all at the same time. A single whole-desktop
        // capture reads every pixel back in one process (0.27 s on these three
        // outputs); three parallel per-output captures take 0.12 s. All crops
        // are checked before any selector window opens.
        let exe = resolve_exe();
        let mut crop_paths: Vec<std::path::PathBuf> = Vec::new();
        let mut shots: Vec<Shot> = Vec::new();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (name, x, y, _, _) in &outputs {
                handles.push(scope.spawn(move || capture_one(name, *x, *y)));
            }
            for handle in handles {
                match handle.join() {
                    Ok(Ok(shot)) => {
                        crop_paths.push(shot.3.clone());
                        shots.push(shot);
                    }
                    Ok(Err(e)) => eprintln!("[screenshot] {e}"),
                    Err(_) => eprintln!("[screenshot] capture thread panicked"),
                }
            }
        });

        if shots.is_empty() {
            eprintln!("[screenshot] no fragments spawned");
            std::process::exit(1);
        }

        if shots.iter().all(|(_, _, _, _, img)| is_all_black(img)) {
            for p in &crop_paths {
                let _ = std::fs::remove_file(p);
            }
            let _ = std::fs::remove_file(&state_file);
            crate::libraries::util::notify(
                "moonbeauty",
                "Screenshot failed",
                "The screen capture came back black. Restart Sway or the computer to fix capture.",
            );
            eprintln!("[screenshot] every capture is black; not opening the selector");
            std::process::exit(1);
        }

        let mut children: Vec<(String, std::process::Child)> = Vec::new();
        for (name, x, y, path, _) in &shots {
            match spawn_fragment(&exe, name, *x, *y, path, &state_file) {
                Ok(child) => children.push((name.clone(), child)),
                Err(e) => eprintln!("[screenshot] {e}"),
            }
        }
        if children.is_empty() {
            eprintln!("[screenshot] no fragments spawned");
            std::process::exit(1);
        }

        // Stitch the pieces into one image for the final crop, which may span
        // monitors. The selector windows are already up by now.
        let mut full_img = image::RgbaImage::from_pixel(
            (max_x - min_x).max(1) as u32,
            (max_y - min_y).max(1) as u32,
            image::Rgba([0, 0, 0, 255]),
        );
        for (_, x, y, _, img) in shots {
            image::imageops::replace(&mut full_img, &img, (x - min_x) as i64, (y - min_y) as i64);
        }

        // Poll state file
        let mut rect: Option<(i32, i32, i32, i32)> = None;
        loop {
            let (state, sx, sy, cx, cy) = fragment::read_state_file(&state_file);
            if state == "done" {
                rect = Some((sx, sy, cx, cy));
                break;
            }
            if state == "cancelled" {
                break;
            }
            let mut any_alive = false;
            for (_, child) in children.iter_mut() {
                match child.try_wait() {
                    Ok(Some(_)) => {}
                    Ok(None) => any_alive = true,
                    Err(_) => {}
                }
            }
            if !any_alive {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }

        for (_, mut child) in children.drain(..) {
            let _ = child.kill();
            let _ = child.wait();
        }

        // Clean up per-monitor crops
        for p in &crop_paths {
            let _ = std::fs::remove_file(p);
        }
        let _ = std::fs::remove_file(&state_file);

        let Some((sx, sy, cx, cy)) = rect else {
            eprintln!("[screenshot] cancelled");
            std::process::exit(130);
        };

        let rx = (sx.min(cx) - min_x).max(0) as u32;
        let ry = (sy.min(cy) - min_y).max(0) as u32;
        let rw = (sx - cx).unsigned_abs();
        let rh = (sy - cy).unsigned_abs();

        if rw < 4 || rh < 4 || rx + rw > full_img.width() || ry + rh > full_img.height() {
            eprintln!("[screenshot] invalid selection");
            std::process::exit(130);
        }

        let cropped = image::imageops::crop_imm(&full_img, rx, ry, rw, rh).to_image();
        let out_path = crate::libraries::process::mbs_unique_tmp("mbs-freeze-out", "png");
        let save_ok = save_rgba_png(&out_path, cropped);
        if !save_ok {
            eprintln!("[screenshot] save crop failed");
            std::process::exit(1);
        }
        eprintln!("[screenshot] cropped → {}", out_path.display());

        let cmd = IpcCommand::Open(
            OverlayTarget::Annotator,
            Some(out_path.to_string_lossy().into_owned()),
        );
        match send_ipc_sync(&cmd) {
            Ok(_) => {}
            Err(e) => {
                eprintln!("[screenshot] annotator IPC failed: {e}");
                std::process::exit(1);
            }
        }
        std::process::exit(0);
    }
}
