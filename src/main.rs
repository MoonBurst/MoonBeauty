use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings};
use moonbeauty::libraries::config::ShellSettings;
use moonbeauty::libraries::ipc::OverlayTarget;

mod cli;
pub mod debug;

use moonbeauty::app;
use moonbeauty::app::argv::{detect_bar_sibling, detect_notif_surface, detect_standalone_overlay};
use moonbeauty::app::render_env::apply_renderer_env;
use moonbeauty::app::MoonBeautyApp;

/// The output named in settings, or `None` to let the compositor choose.
/// "Auto", "Auto (Primary)" and empty all mean "no explicit choice".
fn configured_output(settings: &ShellSettings) -> Option<String> {
    let name = settings.notifications.notif_screen_name.trim();
    (!name.is_empty() && name != "Auto" && name != "Auto (Primary)")
        .then(|| moonbeauty::libraries::compositor::resolve_output_name(name))
}

/// Bind a surface to a named output, or let the compositor pick the active one.
fn start_mode(output: Option<String>) -> iced_layershell::settings::StartMode {
    output
        .map(iced_layershell::settings::StartMode::TargetScreen)
        .unwrap_or(iced_layershell::settings::StartMode::Active)
}

/// Start one bar process per extra output. "All monitors" cannot use one
/// process: iced_layershell makes one bar surface per process.
fn spawn_extra_bars(outputs: &[String]) {
    let exe = moonbeauty::libraries::process::resolve_exe();
    for name in outputs {
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("--bar-sibling").env("MBS_OUTPUT", name);
        match moonbeauty::libraries::process::spawn_and_reap(&mut cmd) {
            Ok(pid) => moonbeauty::dbg_log!("[bar] extra bar on {} (pid {})", name, pid),
            Err(e) => eprintln!("[bar] extra bar on {} failed: {}", name, e),
        }
    }
}

fn app_theme(_state: &MoonBeautyApp) -> iced::Theme {
    iced::Theme::Dark
}

pub fn main() -> Result<(), iced_layershell::Error> {
    // Allocator tuning first: it has to run before iced spawns its threads.
    moonbeauty::libraries::process::tune_allocator();
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--debug") {
        std::env::set_var("MBS_DEBUG", "1");
        eprintln!("[main] MBS_DEBUG=1 enabled via --debug flag");
    }

    // Install restrictive ImageMagick policy via MAGICK_CONFIGURE_PATH for
    // child processes. One-shot commands can spawn `magick` too (screenshots),
    // so this runs before dispatch rather than only for the GUI.
    if let Some(dir) = moonbeauty::libraries::process::ensure_imagemagick_policy() {
        std::env::set_var("MAGICK_CONFIGURE_PATH", &dir);
    }

    // One-shot commands (bar cover, IPC, screenshots, tray menus, askpass, …).
    // A command that claims the argument list ends this process; see cli.rs.
    if let Some(command) = cli::dispatch(&args) {
        moonbeauty::dbg_log!("[main] handled by {} ({})", command.name, command.flags);
        return Ok(());
    }

    // `--overlay <name>` spawns one overlay child; a hand-typed one gets the
    // list of overlays rather than a whole second bar.
    cli::validate_overlay_target(&args);

    let is_notif_surface = detect_notif_surface(&args);
    let is_bar_sibling = detect_bar_sibling(&args);
    // Output handed to a bar by its unit or parent before main resolves it
    // for notification surfaces. A bar on this output does not start siblings.
    let inherited_output = std::env::var("MBS_OUTPUT")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if is_bar_sibling {
        // The bar that started this one is gone once it restarts.
        moonbeauty::libraries::process::exit_with_parent();
    }
    let settings = ShellSettings::load();

    // notif-surface reads its target monitor directly from settings.json,
    // ignoring inherited MBS_OUTPUT so bar-spawn and D-Bus activation agree.
    if is_notif_surface {
        match configured_output(&settings) {
            Some(target) => {
                std::env::set_var("MBS_OUTPUT", &target);
                moonbeauty::dbg_log!(
                    "[notif-surface] MBS_OUTPUT={:?} (from settings.json, overrides env)",
                    target
                );
            }
            None => {
                std::env::remove_var("MBS_OUTPUT");
                moonbeauty::dbg_log!(
                    "[notif-surface] MBS_OUTPUT unset (settings=Auto; using sway primary)"
                );
            }
        }
    }

    let standalone_target = detect_standalone_overlay(&args);
    moonbeauty::dbg_log!(
        "[main] standalone_target={:?} is_notif={}",
        standalone_target,
        is_notif_surface
    );
    // Tighten user-content file permissions once per process (0600).
    // Only the bar owns these files; child surfaces just read/inherit them.
    if standalone_target.is_none() && !is_notif_surface {
        moonbeauty::libraries::process::tighten_user_state_files();
    }

    apply_renderer_env(&settings);
    // Eager spawn: D-Bus cold-start takes ~800-1500ms, so keeping notif-surface
    // warm avoids late toast delivery while keeping D-Bus activation as fallback.
    if !is_notif_surface && standalone_target.is_none() && !is_bar_sibling {
        // SIGKILL, not SIGTERM: the previous notif-surface may never
        // poll was_sigterm_signaled(). SIGKILL is uncatchable.
        let _ = std::process::Command::new("pkill")
            .args(["-9", "-f", "--", "(^|/)(moonbeauty) --notif-surface$"])
            .status();
    }

    // Fast path: bar already set MBS_OUTPUT — child inherits it.
    let resolved_output: Option<String> = if std::env::var("MBS_OUTPUT").is_ok() {
        None
    } else if let Some(name) = configured_output(&settings) {
        Some(name)
    } else {
        let outs = moonbeauty::libraries::compositor::list_outputs();
        outs.iter()
            .find(|o| o.primary)
            .or_else(|| outs.iter().find(|o| o.focused))
            .map(|o| o.name.clone())
    };
    // Only the top-level bar process resolves MBS_OUTPUT.
    // Child processes (notif-surface, standalone overlays) inherit
    // it via std::process env, guaranteeing they all agree on the target output.
    if std::env::var("MBS_OUTPUT").is_err() {
        if let Some(ref name) = resolved_output {
            std::env::set_var("MBS_OUTPUT", name);
            moonbeauty::dbg_log!("[bar] resolved bound output → {} (parent)", name);
        }
    } else if let Ok(name) = std::env::var("MBS_OUTPUT") {
        let resolved = moonbeauty::libraries::compositor::resolve_output_name(&name);
        if resolved != name {
            std::env::set_var("MBS_OUTPUT", &resolved);
            moonbeauty::dbg_log!("[main] mapped MBS_OUTPUT {name:?} → {resolved:?}");
        } else {
            moonbeauty::dbg_log!(
                "[child] MBS_OUTPUT inherited → {:?}",
                std::env::var("MBS_OUTPUT")
            );
        }
    }
    let bound_output_name = std::env::var("MBS_OUTPUT").ok().filter(|s| !s.is_empty());

    if is_notif_surface {
        moonbeauty::dbg_log!(
            "[notif-surface] startup bound output={:?}",
            bound_output_name
        );
    }
    let layer_settings = if is_notif_surface {
        let anchor = moonbeauty::libraries::ui::corner_anchor(&settings.notifications.notif_corner);
        LayerShellSettings {
            size: Some((1, 1)),
            exclusive_zone: -1,
            anchor,
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::None,
            events_transparent: false,
            start_mode: start_mode(bound_output_name.clone()),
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
            .or(bound_output_name.clone());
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
            start_mode: start_mode(bound_output_name.clone()),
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
            keyboard_interactivity:
                moonbeauty::libraries::overlay_surface::overlay_keyboard_interactivity(target),
            events_transparent: false,
            // Honour the inherited target instead of `Active`, which let the
            // compositor pick a different output from one open to the next.
            start_mode: start_mode(bound_output_name.clone()),
            ..Default::default()
        }
    } else {
        // "All" gives every active output a bar. This process takes the first
        // output and starts one more process for each of the others; a sibling
        // takes the output its parent put in `MBS_OUTPUT`.
        let all_monitors = !is_bar_sibling
            && inherited_output.is_none()
            && settings.notifications.bar_monitor == "All";
        let bar_targets: Vec<String> = if all_monitors {
            moonbeauty::libraries::compositor::list_outputs()
                .into_iter()
                .filter(|o| o.active)
                .map(|o| o.name)
                .collect()
        } else {
            Vec::new()
        };
        if all_monitors {
            spawn_extra_bars(bar_targets.get(1..).unwrap_or(&[]));
        }
        let bar_target = if is_bar_sibling || inherited_output.is_some() {
            bound_output_name.clone()
        } else if all_monitors {
            bar_targets.first().cloned()
        } else {
            match settings.notifications.bar_monitor.trim() {
                "" => None,
                "Auto" | "Auto (Primary)" => {
                    let outs = moonbeauty::libraries::compositor::list_outputs();
                    outs.iter()
                        .find(|o| o.primary)
                        .or_else(|| outs.iter().find(|o| o.focused))
                        .map(|o| o.name.clone())
                }
                n => Some(moonbeauty::libraries::compositor::resolve_output_name(n)),
            }
        };
        // The bar's own output is what its tooltips and child menus measure
        // against. In "All" mode each process has a different answer.
        if let Some(name) = &bar_target {
            std::env::set_var("MBS_OUTPUT", name);
        } else {
            std::env::remove_var("MBS_OUTPUT");
        }
        let total_bar_height = settings.bar_total_height();
        LayerShellSettings {
            size: Some((0, total_bar_height)),
            exclusive_zone: total_bar_height as i32,
            anchor: Anchor::Top | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::None,
            events_transparent: false,
            start_mode: match bar_target {
                Some(name) => iced_layershell::settings::StartMode::TargetScreen(name),
                // No outputs listed (or an empty bar monitor): the compositor
                // picks one, so the bar cannot claim a fixed output.
                None => iced_layershell::settings::StartMode::Active,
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
        .style(moonbeauty::libraries::style::clear_window)
        .settings(Settings {
            layer_settings,
            ..Default::default()
        })
        .run()
    } else {
        iced_layershell::application(
            MoonBeautyApp::new_app,
            || "moonbeauty".to_string(),
            MoonBeautyApp::update,
            MoonBeautyApp::view,
        )
        .subscription(MoonBeautyApp::subscription)
        .theme(app_theme)
        .style(moonbeauty::libraries::style::clear_window)
        .settings(Settings {
            layer_settings,
            ..Default::default()
        })
        .run()
    }
}
