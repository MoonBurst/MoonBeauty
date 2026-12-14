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

pub fn run_orchestrator(args: &[String]) {
    // Orchestrator: capture focused output → spawn child → report crop
    if args.iter().any(|a| a == "--screenshot") {
        // Multi-monitor: capture the entire desktop once, then spawn one fragment
        // per monitor with a local crop. Fragments coordinate drags via a shared state file.
        let outputs = output::list_all_outputs();
        if outputs.is_empty() {
            eprintln!("[screenshot] no outputs found");
            std::process::exit(1);
        }

        let full_img = match capture::capture_rgba(None) {
            Ok(img) => img,
            Err(e) => {
                eprintln!("[screenshot] capture failed: {e}");
                std::process::exit(1);
            }
        };

        // The full image's origin corresponds to (min_x, min_y) in global space.
        let min_x = outputs.iter().map(|(_, x, _, _, _)| *x).min().unwrap_or(0);
        let min_y = outputs.iter().map(|(_, _, y, _, _)| *y).min().unwrap_or(0);

        let state_file = crate::libraries::process::mbs_unique_tmp("mbs-freeze-state", "txt");
        fragment::write_state_file(&state_file, "idle", 0, 0, 0, 0);

        let exe = resolve_exe();
        let mut children: Vec<(String, std::process::Child)> = Vec::new();
        let mut local_png_paths: Vec<std::path::PathBuf> = Vec::new();

        // Crop and encode every monitor at once. One encode is ~9 ms, and the
        // three used to run back to back before the first window could start.
        let full = &full_img;
        let mut prepared: Vec<(String, i32, i32, std::path::PathBuf, Vec<u8>)> = Vec::new();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (name, x, y, w, h) in &outputs {
                let lx = (*x - min_x) as u32;
                let ly = (*y - min_y) as u32;
                if lx + *w > full.width() || ly + *h > full.height() {
                    continue;
                }
                let local_png = crate::libraries::process::mbs_unique_tmp(
                    &format!("mbs-freeze-{}", name),
                    "png",
                );
                handles.push(scope.spawn(move || {
                    let crop = image::imageops::crop_imm(full, lx, ly, *w, *h).to_image();
                    (name.clone(), *x, *y, local_png, encode_png(&crop))
                }));
            }
            for handle in handles {
                match handle.join() {
                    Ok((name, x, y, path, Some(png))) => prepared.push((name, x, y, path, png)),
                    Ok((name, _, _, _, None)) => {
                        eprintln!("[screenshot] crop encode failed: {name}")
                    }
                    Err(_) => eprintln!("[screenshot] crop thread panicked"),
                }
            }
        });

        for (name, x, y, local_png, png) in prepared {
            if !write_new(&local_png, &png) {
                eprintln!("[screenshot] crop write failed: {}", local_png.display());
                continue;
            }
            local_png_paths.push(local_png.clone());

            match std::process::Command::new(&exe)
                .args([
                    "--freeze-fragment",
                    &name,
                    &x.to_string(),
                    &y.to_string(),
                    local_png.to_str().unwrap_or(""),
                    state_file.to_str().unwrap_or(""),
                ])
                .spawn()
            {
                Ok(child) => children.push((name, child)),
                Err(e) => eprintln!("[screenshot] spawn {} failed: {e}", name),
            }
        }

        if children.is_empty() {
            eprintln!("[screenshot] no fragments spawned");
            std::process::exit(1);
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
        for p in &local_png_paths {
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
