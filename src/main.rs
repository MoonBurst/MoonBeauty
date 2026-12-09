use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings};
use moonbeauty::libraries::config::ShellSettings;
use moonbeauty::libraries::ipc::OverlayTarget;

mod app;
pub mod debug;

use app::MoonBeautyApp;

pub(crate) fn detect_notif_surface(args: &[String]) -> bool {
    args.iter().any(|a| a == "--notif-surface")
}

pub(crate) fn detect_standalone_overlay(args: &[String]) -> Option<OverlayTarget> {
    for (i, arg) in args.iter().enumerate() {
        if arg == "--lockscreen-instance" {
            return Some(OverlayTarget::Lockscreen);
        }
        if arg == "--annotator-session" {
            return Some(OverlayTarget::Annotator);
        }
        if arg == "--overlay" || arg == "--ipc" {
            if let Some(target_str) = args.get(i + 1) {
                return OverlayTarget::from_str(target_str);
            }
        }
    }
    None
}

/// Pick the renderer and its GPU from settings before iced creates its
/// compositor, because neither can change once a surface exists.
///
/// Both renderers are compiled in, so "auto" leaves `ICED_BACKEND` unset and
/// iced's fallback compositor tries wgpu, dropping to tiny-skia if the driver
/// cannot give it a surface. Explicit env vars from the service still win.
fn apply_renderer_env(settings: &ShellSettings) {
    // The shell only ever renders through Vulkan on Wayland. Letting wgpu
    // probe every backend pulls Mesa's GL/EGL stack (libgallium and the
    // llvmpipe driver, which JITs with libLLVM) into the process for a path
    // never drawn with: idle PSS 101 → 86 MB, RSS 109 → 89 MB. An explicit
    // WGPU_BACKEND from the service still wins; without Vulkan the fallback
    // compositor uses tiny-skia instead.
    if std::env::var_os("WGPU_BACKEND").is_none() {
        std::env::set_var("WGPU_BACKEND", "vulkan");
    }
    if std::env::var_os("ICED_BACKEND").is_none() {
        match settings.render_mode.as_str() {
            "cpu" => std::env::set_var("ICED_BACKEND", "tiny-skia"),
            "wgpu" => std::env::set_var("ICED_BACKEND", "wgpu"),
            _ => {}
        }
    }
    // Pin the wgpu adapter by PCI id. The patched compositor in
    // vendor/iced_wgpu matches it against the adapter's vendor/device ids;
    // the Vulkan loader's own selection does not reach wgpu's adapter choice.
    let already_pinned = std::env::var_os("MBS_RENDER_GPU").is_some();
    if !already_pinned && !settings.render_gpu.is_empty() {
        std::env::set_var("MBS_RENDER_GPU", &settings.render_gpu);
        eprintln!("[main] renderer pinned to GPU {}", settings.render_gpu);
    }
}

/// Bind a surface to a named output, or let the compositor pick the active one.
fn start_mode(output: Option<String>) -> iced_layershell::settings::StartMode {
    output
        .map(iced_layershell::settings::StartMode::TargetScreen)
        .unwrap_or(iced_layershell::settings::StartMode::Active)
}

fn app_theme(_state: &MoonBeautyApp) -> iced::Theme {
    iced::Theme::Dark
}

fn app_style(_state: &MoonBeautyApp, _theme: &iced::Theme) -> iced::theme::Style {
    iced::theme::Style {
        background_color: iced::Color::TRANSPARENT,
        text_color: iced::Color::WHITE,
    }
}

/// Keep large overlay allocations out of the brk heap.
///
/// glibc raises its mmap threshold dynamically (up to 32 MiB) as big blocks
/// are freed, so decoded mail, launcher icons and text conversions end up in
/// the main heap. Closing an overlay frees them, but the heap keeps the pages
/// mapped: with defaults the process sat ~14 MiB higher for its whole life
/// after a mail/launcher round (PSS 144 MB vs 130 MB). A fixed 128 KiB
/// threshold sends those blocks back to the kernel on free. Tunables already
/// in the environment win.
fn cap_malloc_thresholds() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    #[allow(unused_unsafe)]
    unsafe {
        if std::env::var_os("MALLOC_MMAP_THRESHOLD_").is_none() {
            libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        }
        if std::env::var_os("MALLOC_TRIM_THRESHOLD_").is_none() {
            libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
        }
    }
}

pub fn main() -> Result<(), iced_layershell::Error> {
    // The renderer (wgpu or tiny-skia) and its GPU are picked from settings
    // further down, before iced creates its compositor. Cap glibc malloc
    // arenas: the process is thread-heavy and each arena reserves its own VA
    // arena. Explicit user env vars win.
    #[allow(unused_unsafe)]
    unsafe {
        if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
            std::env::set_var("MALLOC_ARENA_MAX", "2");
        }
    }
    cap_malloc_thresholds();
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--debug") {
        std::env::set_var("MBS_DEBUG", "1");
        eprintln!("[main] MBS_DEBUG=1 enabled via --debug flag");
    }

    // Last frame of the bar strip, shown while the bar restarts for a
    // renderer change (Settings → Hardware). Runs its own surface and exits.
    if moonbeauty::bar::cover::run_cli(&args) {
        return Ok(());
    }

    moonbeauty::overlays::clipboard::cli::run(&args);

    // Install restrictive ImageMagick policy via MAGICK_CONFIGURE_PATH for child processes.
    if let Some(dir) = moonbeauty::libraries::process::ensure_imagemagick_policy() {
        std::env::set_var("MAGICK_CONFIGURE_PATH", &dir);
    }

    debug::lock_auth::run(&args);

    debug::email::run(&args);

    moonbeauty::overlays::lockscreen::cli::run(&args);

    moonbeauty::overlays::notifications::cli::run(&args);

    moonbeauty::libraries::backend::music::cli::run(&args);

    // Restart bar (used by Settings when changing monitor)
    app::restart::run(&args);
    moonbeauty::libraries::ipc::cli::run(&args);

    // ── Screenshot CLI ────────────────────────────────────────────────
    // --screenshot [--annotate] [--watermark "name"]
    // MUST be above the notif-surface spawn block, or the flag falls
    // through and boots the full bar.
    moonbeauty::overlays::screenshot::cli::run_fragment(&args);

    moonbeauty::overlays::screenshot::cli::run_orchestrator(&args);

    moonbeauty::bar::tray::cli::run(&args);

    moonbeauty::overlays::askpass::run_cli(&args);

    let is_notif_surface = detect_notif_surface(&args);

    // notif-surface reads its target monitor directly from settings.json,
    // ignoring inherited MBS_OUTPUT so bar-spawn and D-Bus activation agree.
    if is_notif_surface {
        let s = ShellSettings::load();
        let target = &s.notif_screen_name;
        if !target.is_empty() && target != "Auto" && target != "Auto (Primary)" {
            std::env::set_var("MBS_OUTPUT", target);
            eprintln!(
                "[notif-surface] MBS_OUTPUT={:?} (from settings.json, overrides env)",
                target
            );
        } else {
            std::env::remove_var("MBS_OUTPUT");
            eprintln!("[notif-surface] MBS_OUTPUT unset (settings=Auto; using sway primary)");
        }
    }

    let standalone_target = detect_standalone_overlay(&args);
    eprintln!(
        "[main] standalone_target={:?} is_notif={}",
        standalone_target, is_notif_surface
    );
    // Tighten user-content file permissions once per process (0600).
    // Only the bar owns these files; child surfaces just read/inherit them.
    if standalone_target.is_none() && !is_notif_surface {
        moonbeauty::libraries::process::tighten_user_state_files();
    }

    let settings = ShellSettings::load();
    apply_renderer_env(&settings);
    // Eager spawn: D-Bus cold-start takes ~800-1500ms, so keeping notif-surface
    // warm avoids late toast delivery while keeping D-Bus activation as fallback.
    if !is_notif_surface && standalone_target.is_none() {
        // SIGKILL, not SIGTERM: the previous notif-surface may never
        // poll was_sigterm_signaled(). SIGKILL is uncatchable.
        let _ = std::process::Command::new("pkill")
            .args([
                "-9",
                "-f",
                "--",
                "(^|/)(moonbeauty) --notif-surface$",
            ])
            .status();
    }

    // Fast path: bar already set MBS_OUTPUT — child inherits it.
    let resolved_output: Option<String> = if std::env::var("MBS_OUTPUT").is_ok() {
        None
    } else if settings.notif_screen_name != "Auto"
        && settings.notif_screen_name != "Auto (Primary)"
        && !settings.notif_screen_name.is_empty()
    {
        Some(settings.notif_screen_name.clone())
    } else {
        {
            let outs = moonbeauty::libraries::compositor::list_outputs();
            outs.iter()
                .find(|o| o.primary)
                .or_else(|| outs.iter().find(|o| o.focused))
                .map(|o| o.name.clone())
        }
    };
    // Only the top-level bar process resolves MBS_OUTPUT.
    // Child processes (notif-surface, standalone overlays) inherit
    // it via std::process env, guaranteeing they all agree on the target output.
    if std::env::var("MBS_OUTPUT").is_err() {
        if let Some(ref name) = resolved_output {
            std::env::set_var("MBS_OUTPUT", name);
            eprintln!("[bar] resolved binded_output_name → {} (parent)", name);
        }
    } else {
        eprintln!(
            "[child] MBS_OUTPUT inherited → {:?}",
            std::env::var("MBS_OUTPUT")
        );
    }
    let binded_output_name = std::env::var("MBS_OUTPUT").ok().filter(|s| !s.is_empty());

    if is_notif_surface {
        eprintln!(
            "[notif-surface] startup binded_output_name={:?}",
            binded_output_name
        );
    }
    let layer_settings = if is_notif_surface {
        let corner = &settings.notif_corner;
        let is_top = corner.contains("top");
        let is_right = corner.contains("right");
        let anchor = match (is_top, is_right) {
            (true, true) => Anchor::Top | Anchor::Right,
            (true, false) => Anchor::Top | Anchor::Left,
            (false, true) => Anchor::Bottom | Anchor::Right,
            (false, false) => Anchor::Bottom | Anchor::Left,
        };
        let _strip_w =
            (settings.notif_card_width as i32 + 2 * settings.notif_margin_x + 40).max(200) as u32;
        let _strip_h = (3 * settings.notif_card_height as i32 + 2 * settings.notif_margin_x + 100)
            .max(300) as u32;
        LayerShellSettings {
            size: Some((1, 1)),
            exclusive_zone: -1,
            anchor,
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::None,
            events_transparent: false,
            start_mode: start_mode(binded_output_name.clone()),
            ..Default::default()
        }
    } else if standalone_target.as_ref() == Some(&OverlayTarget::Lockscreen) {
        // Each lock child is bound to a specific output. Only the primary
        // child gets KeyboardInteractivity::Exclusive — Wayland allows
        // only one Exclusive layer surface per seat, and three competing
        // Exclusive surfaces let sway rotate focus mid-typing, dropping
        // characters from the coordinator's buffer.
        let lock_output = std::env::var("MBS_LOCK_OUTPUT")
            .ok()
            .filter(|s| !s.is_empty())
            .or(binded_output_name.clone());
        let is_primary = std::env::var("MBS_LOCK_PRIMARY")
            .map(|s| s == "1")
            .unwrap_or(false);
        LayerShellSettings {
            size: None,
            exclusive_zone: -1,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            keyboard_interactivity: if is_primary {
                KeyboardInteractivity::Exclusive
            } else {
                KeyboardInteractivity::None
            },
            events_transparent: false,
            start_mode: start_mode(lock_output),
            ..Default::default()
        }
    } else if standalone_target.as_ref() == Some(&OverlayTarget::Annotator) {
        // Floating annotator window. wlr-layer-shell centers when all four
        // sides are anchored with a fixed size. Overlay layer keeps it above
        // the bar.
        LayerShellSettings {
            size: Some((1600, 1000)),
            exclusive_zone: -1,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            events_transparent: false,
            start_mode: start_mode(binded_output_name.clone()),
            ..Default::default()
        }
    } else if let Some(target) = standalone_target.as_ref() {
        // Share the in-process sizing rules so a target keeps the same size
        // whichever path launched it (bar IPC vs standalone child).
        let (ov_w, ov_h) = app::helpers::overlay_surface_size_for(target, &settings);
        LayerShellSettings {
            size: Some((ov_w, ov_h)),
            exclusive_zone: -1,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            events_transparent: false,
            start_mode: start_mode(None),
            ..Default::default()
        }
    } else {
        LayerShellSettings {
            size: Some((0, settings.bar_height)),
            exclusive_zone: settings.bar_height as i32,
            anchor: Anchor::Top | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::None,
            events_transparent: false,
            start_mode: match settings.bar_monitor.as_str() {
                "All" | "" => iced_layershell::settings::StartMode::Active,
                n => iced_layershell::settings::StartMode::TargetScreen(n.to_string()),
            },
            ..Default::default()
        }
    };

    if !is_notif_surface && standalone_target.is_none() {
        iced_layershell::daemon(
            MoonBeautyApp::new_app,
            || "moonbeauty".to_string(),
            MoonBeautyApp::update,
            MoonBeautyApp::view_window,
        )
        .subscription(MoonBeautyApp::subscription)
        .theme(iced::Theme::Dark)
        .style(app_style)
        .settings(Settings {
            layer_settings,
            ..Default::default()
        })
        .run()
    } else {
        let _app = iced_layershell::application(
            MoonBeautyApp::new_app,
            || "moonbeauty".to_string(),
            MoonBeautyApp::update,
            MoonBeautyApp::view,
        )
        .subscription(MoonBeautyApp::subscription)
        .theme(app_theme)
        .style(app_style)
        .settings(Settings {
            layer_settings,
            ..Default::default()
        });
        _app.run()
    }
}
