//! Last frame of the bar strip, shown while the bar restarts.
//!
//! The renderer and its GPU are fixed when iced builds its compositor, so
//! switching either restarts the bar. The bar's layer surface disappears
//! during that restart and the desktop flashes through; this puts a capture of
//! the strip on the overlay layer for the gap so the switch looks like the bar
//! blinking rather than the whole top of the screen dropping out.
//!
//! The cover only lives as long as the gap. It exits as soon as the service
//! reports a new main process (plus a short settle), and never outlives a
//! fixed deadline in case the bar is restarted some other way.
//!
//! It runs in its own transient scope (`systemd-run --scope`): the unit's
//! stop kills everything in the service cgroup, so a plain child of the bar
//! would be taken down by the very restart it is covering.

use iced::{Element, Length, Subscription, Task};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};

use crate::libraries::config::ShellSettings;

/// CLI flag that turns this process into a cover.
pub const FLAG: &str = "--bar-cover";

/// How long the cover lingers after a new bar process appears, so the new
/// surface has time to map underneath it.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(700);
/// Hard limit, for a bar that was not restarted through the service.
const DEADLINE: std::time::Duration = std::time::Duration::from_millis(2500);
/// How long `spawn` waits for the cover to report it is on screen.
const READY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(600);

#[derive(Debug, Clone)]
enum Message {
    Poll,
}

crate::no_layershell_action!(Message);

struct Cover {
    strip: iced::widget::image::Handle,
    png: std::path::PathBuf,
    marker: std::path::PathBuf,
    old_pid: String,
    announced: bool,
    new_seen: Option<std::time::Instant>,
    last_pid_check: std::time::Instant,
    started: std::time::Instant,
}

impl Cover {
    fn new(
        png: std::path::PathBuf,
        marker: std::path::PathBuf,
        old_pid: String,
    ) -> (Self, Task<Message>) {
        (
            Self {
                strip: iced::widget::image::Handle::from_path(&png),
                png,
                marker,
                old_pid,
                announced: false,
                new_seen: None,
                last_pid_check: std::time::Instant::now(),
                started: std::time::Instant::now(),
            },
            Task::none(),
        )
    }

    fn update(&mut self, _message: Message) -> Task<Message> {
        // The first tick is the earliest point at which the surface exists,
        // which is what the bar is waiting for before it restarts.
        if !self.announced {
            self.announced = true;
            let _ = std::fs::write(&self.marker, b"1");
        }

        let now = std::time::Instant::now();
        if now.duration_since(self.started) > DEADLINE {
            self.finish();
        }
        match self.new_seen {
            Some(seen) if seen.elapsed() > SETTLE => self.finish(),
            Some(_) => {}
            None => {
                // Poll systemctl at 4 Hz, not on every 50 ms paint tick.
                if now.duration_since(self.last_pid_check) >= std::time::Duration::from_millis(250)
                {
                    self.last_pid_check = now;
                    let pid = service_main_pid();
                    if !pid.is_empty() && pid != "0" && pid != self.old_pid {
                        self.new_seen = Some(now);
                    }
                }
            }
        }

        Task::none()
    }

    fn finish(&self) -> ! {
        let _ = std::fs::remove_file(&self.png);
        let _ = std::fs::remove_file(&self.marker);
        std::process::exit(0)
    }

    fn view(&self) -> Element<'_, Message> {
        iced::widget::image(self.strip.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced::ContentFit::Fill)
            .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::time::every(std::time::Duration::from_millis(50)).map(|_| Message::Poll)
    }
}

/// `MainPID` of the bar's user unit, or an empty string outside systemd.
fn service_main_pid() -> String {
    std::process::Command::new("systemctl")
        .args([
            "--user",
            "show",
            "-p",
            "MainPID",
            "--value",
            "moonbeauty.service",
        ])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Capture the bar strip and put it on screen while the bar restarts.
///
/// Returns the marker path once the cover has mapped, or `None` when the
/// capture or the cover could not be started (the restart still goes ahead,
/// just with the usual gap).
pub fn spawn(settings: &ShellSettings) -> Option<std::path::PathBuf> {
    let output = crate::bar::tooltip_spawn::bar_output(settings);
    let outputs = crate::libraries::compositor::list_outputs();
    let target = outputs
        .iter()
        .find(|o| Some(&o.name) == output.as_ref())
        .or_else(|| outputs.iter().find(|o| o.focused))
        .or_else(|| outputs.iter().find(|o| o.primary))
        .or_else(|| outputs.first())?;

    // The service runs with systemd's minimal PATH, so tools are looked up
    // the same way the rest of the shell finds them.
    let path = crate::libraries::process::augmented_path();
    let grim = crate::libraries::process::find_bin("grim", &["/run/current-system/sw/bin/grim"])?;

    let height = settings.bar_total_height().max(1);
    let png = crate::libraries::process::mbs_unique_tmp("mbs-bar-cover", "png");
    let marker = crate::libraries::process::mbs_unique_tmp("mbs-bar-cover", "ready");
    let geometry = format!("{},{} {}x{}", target.x, target.y, target.width, height);
    let captured = std::process::Command::new(grim)
        .env("PATH", &path)
        .args(["-g", &geometry, "-t", "png"])
        .arg(&png)
        .output();
    match &captured {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            crate::dbg_log!(
                "[bar-cover] capture failed ({geometry}): {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
            return None;
        }
        Err(error) => {
            crate::dbg_log!("[bar-cover] grim did not start: {error}");
            return None;
        }
    }

    let old_pid = service_main_pid();
    let exe = std::env::current_exe().ok()?;
    let mut command = std::process::Command::new(&exe);
    command
        .env("PATH", &path)
        .arg(FLAG)
        .arg(&png)
        .arg(&marker)
        .arg(&old_pid)
        .arg(height.to_string())
        .arg(output.as_deref().unwrap_or(""));

    // A transient scope keeps the cover out of the service's cgroup, so the
    // stop that brings the bar down does not take the cover with it.
    let scoped = crate::libraries::process::find_bin(
        "systemd-run",
        &["/run/current-system/sw/bin/systemd-run"],
    )
    .map(|runner| {
        std::process::Command::new(runner)
            .env("PATH", &path)
            .args(["--user", "--scope", "--quiet", "--collect"])
            .arg(&exe)
            .arg(FLAG)
            .arg(&png)
            .arg(&marker)
            .arg(&old_pid)
            .arg(height.to_string())
            .arg(output.as_deref().unwrap_or(""))
            .spawn()
            .is_ok()
    })
    .unwrap_or(false);
    if !scoped {
        command.spawn().ok()?;
    }

    let deadline = std::time::Instant::now() + READY_TIMEOUT;
    while std::time::Instant::now() < deadline {
        if marker.exists() {
            crate::dbg_log!("[bar-cover] up (scoped={scoped}, old_pid={old_pid})");
            return Some(marker);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    crate::dbg_log!("[bar-cover] not up in time (scoped={scoped})");
    let _ = std::fs::remove_file(&png);
    None
}

/// Run the cover if `--bar-cover` was passed; `true` once it has run.
pub fn run_cli(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == FLAG) else {
        return false;
    };
    let arg = |n: usize| args.get(index + n).cloned().unwrap_or_default();
    let png = std::path::PathBuf::from(arg(1));
    let marker = std::path::PathBuf::from(arg(2));
    let old_pid = arg(3);
    let height = arg(4).parse::<u32>().unwrap_or(50).max(1);
    let output = arg(5);

    let layer_settings = LayerShellSettings {
        // Stretched across the output by the anchors, exactly like the bar.
        size: Some((0, height)),
        exclusive_zone: -1,
        anchor: Anchor::Top | Anchor::Left | Anchor::Right,
        layer: Layer::Overlay,
        keyboard_interactivity: KeyboardInteractivity::None,
        events_transparent: true,
        start_mode: if output.is_empty() {
            StartMode::Active
        } else {
            StartMode::TargetScreen(output)
        },
        ..Default::default()
    };

    if let Err(error) = iced_layershell::application(
        move || Cover::new(png.clone(), marker.clone(), old_pid.clone()),
        || "mbs-bar-cover".to_string(),
        Cover::update,
        Cover::view,
    )
    .subscription(Cover::subscription)
    .style(crate::libraries::style::clear_window)
    .settings(Settings {
        layer_settings,
        ..Default::default()
    })
    .run()
    {
        eprintln!("[bar-cover] {error}");
    }

    true
}
