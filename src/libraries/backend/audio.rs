use std::io::BufRead;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use tokio::process::Command;

/// Generation of the alarm sound that should keep playing. A newer alarm (or
/// an explicit stop) bumps it, and the old player thread exits its wait loop.
static ALARM_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioStatus {
    pub volume_pct: u8,
    pub is_muted: bool,
}

/// Path of the shared audio status file. `$XDG_RUNTIME_DIR` is tmpfs (RAM),
/// so this never touches the disk.
pub fn state_path() -> std::path::PathBuf {
    crate::libraries::process::runtime_dir().join("moonbeauty-audio.json")
}

/// One pushed change: `(mic, status)`. `mic == false` is the sink.
pub type AudioUpdate = (bool, AudioStatus);

static AUDIO_TX: OnceLock<tokio::sync::mpsc::Sender<AudioUpdate>> = OnceLock::new();
static LAST_STATE_FILE: OnceLock<std::sync::Mutex<Option<String>>> = OnceLock::new();

/// Create the channel the watcher thread pushes changes into.
pub fn init_audio_channel() -> tokio::sync::mpsc::Receiver<AudioUpdate> {
    let (tx, rx) = tokio::sync::mpsc::channel(32);
    let _ = AUDIO_TX.set(tx);
    rx
}

/// Write the status file only when its content changed, using an atomic rename
/// so a reader never sees half a file.
fn write_state_file(sink: &AudioStatus, mic: &AudioStatus) {
    let content = serde_json::json!({
        "sink": { "volume_pct": sink.volume_pct, "is_muted": sink.is_muted },
        "mic": { "volume_pct": mic.volume_pct, "is_muted": mic.is_muted },
    })
    .to_string();
    let cell = LAST_STATE_FILE.get_or_init(|| std::sync::Mutex::new(None));
    let mut last = crate::libraries::process::lock_or_recover(cell);
    if last.as_deref() == Some(content.as_str()) {
        return;
    }
    if crate::libraries::process::atomic_write_private(&state_path(), content.as_bytes()).is_ok() {
        *last = Some(content);
    }
}

fn probe_wpctl_sync(target: &str) -> Option<AudioStatus> {
    let out = std::process::Command::new("wpctl")
        .args(["get-volume", target])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(AudioBackend::parse_wpctl(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

/// Re-read sink and source. Push each side only when it changed.
fn refresh_audio(
    tx: &tokio::sync::mpsc::Sender<AudioUpdate>,
    last_sink: &mut Option<AudioStatus>,
    last_mic: &mut Option<AudioStatus>,
) {
    if let Some(s) = probe_wpctl_sync("@DEFAULT_AUDIO_SINK@") {
        if last_sink.as_ref() != Some(&s) {
            *last_sink = Some(s.clone());
            let _ = tx.try_send((false, s));
        }
    }
    if let Some(s) = probe_wpctl_sync("@DEFAULT_AUDIO_SOURCE@") {
        if last_mic.as_ref() != Some(&s) {
            *last_mic = Some(s.clone());
            let _ = tx.try_send((true, s));
        }
    }
    if last_sink.is_some() || last_mic.is_some() {
        let sink = last_sink.clone().unwrap_or_default();
        let mic = last_mic.clone().unwrap_or_default();
        write_state_file(&sink, &mic);
    }
}

fn audio_watch_loop(tx: tokio::sync::mpsc::Sender<AudioUpdate>) {
    let mut last_sink: Option<AudioStatus> = None;
    let mut last_mic: Option<AudioStatus> = None;
    // First probe: create the file at once and sync the bar.
    refresh_audio(&tx, &mut last_sink, &mut last_mic);

    loop {
        let child = std::process::Command::new("pactl")
            .arg("subscribe")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else {
            // No pactl: the slow hardware poll still works.
            std::thread::sleep(std::time::Duration::from_secs(30));
            continue;
        };
        if let Some(stdout) = child.stdout.take() {
            let reader = std::io::BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                // Only sink/source/server changes affect the readout. Ignore
                // per-app streams (sink-input / source-output).
                let relevant = line.contains(" on sink ")
                    || line.contains(" on source ")
                    || line.contains(" on server ");
                if !relevant {
                    continue;
                }
                // Let a burst of events land, then read the final value once.
                std::thread::sleep(std::time::Duration::from_millis(40));
                refresh_audio(&tx, &mut last_sink, &mut last_mic);
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}

/// Start the background audio watcher. It runs `pactl subscribe`, writes the
/// state file to RAM only on change, and pushes each change to the app.
pub fn start_watcher() {
    let Some(tx) = AUDIO_TX.get().cloned() else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("audio-watch".into())
        .spawn(move || audio_watch_loop(tx));
}

/// Spawn an audio player from the pw-play -> paplay -> aplay fallback
/// chain. Returns (Child, tool_name) on success. The caller decides
/// whether to wait (fire-and-forget sound), or hold-and-kill (alarm
/// sound with duration cap).
///
/// Shared by `notifications::ui::play_sound` and `audio::play_alarm_sound`
/// to eliminate the previously duplicated 3-player chain in each.
pub fn spawn_audio_player(
    path: &str,
    volume_pct: u32,
) -> std::io::Result<(std::process::Child, &'static str)> {
    let vol_f = (volume_pct as f32) / 100.0;
    let vol_pa = (vol_f * 65536.0) as u32;

    let try_spawn = |bin: &str, args: Vec<String>| -> Option<std::process::Child> {
        std::process::Command::new(bin)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()
    };

    if let Some(c) = try_spawn(
        "pw-play",
        vec![format!("--volume={:.2}", vol_f), path.to_string()],
    ) {
        return Ok((c, "pw-play"));
    }
    if let Some(c) = try_spawn(
        "paplay",
        vec![format!("--volume={}", vol_pa), path.to_string()],
    ) {
        return Ok((c, "paplay"));
    }
    if let Some(c) = try_spawn("aplay", vec![path.to_string()]) {
        return Ok((c, "aplay"));
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "no audio player available (tried pw-play, paplay, aplay)",
    ))
}

pub struct AudioBackend;

type AudioCache = std::collections::HashMap<&'static str, (std::time::Instant, AudioStatus)>;

fn cache() -> &'static std::sync::Mutex<AudioCache> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<AudioCache>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(AudioCache::new()))
}

/// Short cache only: the hardware poll runs at least every 500 ms and `wpctl`
/// takes about 10 ms, so a long cache made external volume changes (media
/// keys, other apps) show up seconds late.
const CACHE_TTL: std::time::Duration = std::time::Duration::from_millis(250);

fn cached(which: &'static str) -> Option<AudioStatus> {
    let g = crate::libraries::process::lock_or_recover(cache());
    g.get(which)
        .filter(|(t, _)| t.elapsed() < CACHE_TTL)
        .map(|(_, s)| s.clone())
}

fn store(which: &'static str, status: AudioStatus) {
    crate::libraries::process::lock_or_recover(cache())
        .insert(which, (std::time::Instant::now(), status));
}

impl AudioBackend {
    pub async fn get_sink() -> AudioStatus {
        if let Some(s) = cached("sink") {
            return s;
        }
        let s = Self::get_sink_uncached().await;
        store("sink", s.clone());
        s
    }

    pub async fn get_source() -> AudioStatus {
        if let Some(s) = cached("source") {
            return s;
        }
        let s = Self::get_source_uncached().await;
        store("source", s.clone());
        s
    }

    async fn get_sink_uncached() -> AudioStatus {
        if let Some(status) = Self::probe_wpctl("@DEFAULT_AUDIO_SINK@").await {
            return status;
        }

        if let Ok(out) = Command::new("pactl")
            .args(["get-sink-volume", "@DEFAULT_SINK@"])
            .output()
            .await
        {
            let text = String::from_utf8_lossy(&out.stdout);
            let mute_out = Command::new("pactl")
                .args(["get-sink-mute", "@DEFAULT_SINK@"])
                .output()
                .await
                .map(|o| String::from_utf8_lossy(&o.stdout).contains("yes"))
                .unwrap_or(false);

            if let Some(pos) = text.find('%') {
                if let Some(start) = text[..pos].rfind(|c: char| !c.is_ascii_digit()) {
                    let vol = text[start + 1..pos].parse().unwrap_or(0);
                    return AudioStatus {
                        volume_pct: vol,
                        is_muted: mute_out,
                    };
                }
            }
        }

        AudioStatus::default()
    }

    async fn get_source_uncached() -> AudioStatus {
        Self::probe_wpctl("@DEFAULT_AUDIO_SOURCE@")
            .await
            .unwrap_or_default()
    }

    async fn probe_wpctl(target: &str) -> Option<AudioStatus> {
        let out = Command::new("wpctl")
            .args(["get-volume", target])
            .output()
            .await
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        Some(Self::parse_wpctl(&text))
    }
    /// Toggle the sink mute and return the new status, so the caller can
    /// update the bar at once instead of waiting for the cached poll.
    pub async fn toggle_sink_mute() -> AudioStatus {
        Self::toggle_wpctl_mute("@DEFAULT_AUDIO_SINK@").await;
        let s = Self::get_sink_uncached().await;
        store("sink", s.clone());
        s
    }

    /// Toggle the source mute and return the new status (see above).
    pub async fn toggle_source_mute() -> AudioStatus {
        Self::toggle_wpctl_mute("@DEFAULT_AUDIO_SOURCE@").await;
        let s = Self::get_source_uncached().await;
        store("source", s.clone());
        s
    }

    async fn toggle_wpctl_mute(target: &str) {
        let _ = Command::new("wpctl")
            .args(["set-mute", target, "toggle"])
            .status()
            .await;
    }

    pub(crate) fn parse_wpctl(text: &str) -> AudioStatus {
        let is_muted = text.contains("[MUTED]");
        let mut volume_pct = 0;
        if let Some(vol_str) = text.strip_prefix("Volume:") {
            let num_part = vol_str.split_whitespace().next().unwrap_or("0.0");
            if let Ok(f) = num_part.parse::<f32>() {
                volume_pct = (f * 100.0).round().clamp(0.0, 150.0) as u8;
            }
        }
        AudioStatus {
            volume_pct,
            is_muted,
        }
    }
}

/// Resolve a user-configured alarm sound. Tries in order:
///   1. Absolute path as-is
///   2. `~/.local/share/moonbeauty/sounds/<basename>`
pub fn resolve_alarm_sound_path(sound: &str) -> Option<std::path::PathBuf> {
    use std::path::PathBuf;

    let raw = PathBuf::from(sound);
    if raw.is_absolute() && raw.exists() && raw.is_file() {
        return Some(raw);
    }

    // Filename-only fallback in XDG data sounds dir.
    let filename = raw
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| raw.clone());

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(data) = dirs::data_dir() {
        candidates.push(data.join("moonbeauty").join("sounds").join(&filename));
    }

    for c in &candidates {
        if c.exists() && c.is_file() {
            return Some(c.clone());
        }
    }
    None
}

/// Stop the playing alarm sound early, if one is active.
/// Cross-process stop marker. The alarm thread lives in the bar process, while
/// the dismiss button and the reminders overlay run in child processes, so the
/// thread also watches this file's token.
fn alarm_stop_path() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(|dir| std::path::PathBuf::from(dir).join("moonbeauty-alarm-stop"))
}

fn read_alarm_stop_token() -> Option<String> {
    alarm_stop_path().and_then(|path| std::fs::read_to_string(path).ok())
}

fn write_alarm_stop_token() {
    let Some(path) = alarm_stop_path() else {
        return;
    };
    let token = format!(
        "{}-{}",
        std::process::id(),
        crate::libraries::process::random_token()
    );
    let _ = crate::libraries::process::atomic_write_private(&path, token.as_bytes());
}

pub fn stop_alarm_sound() {
    ALARM_GEN.fetch_add(1, Ordering::SeqCst);
    write_alarm_stop_token();
}

/// Play an alarm sound. Tries pw-play, then paplay, then aplay. A detached
/// thread waits for `duration_secs` in short steps, so a new alarm or
/// [`stop_alarm_sound`] can end this one early, and exits sooner if the player
/// finishes on its own.
pub fn play_alarm_sound(sound: &str, volume_pct: u32, duration_secs: u32) {
    // A new request always cancels the old alarm, even when the new sound
    // path cannot be resolved.
    let generation = ALARM_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let stop_token = read_alarm_stop_token();
    let Some(path) = resolve_alarm_sound_path(sound) else {
        crate::dbg_log!(
            "[alarm-sound] NOT FOUND: {:?} — tried XDG data/sounds",
            sound
        );
        return;
    };
    let path_str = path.display().to_string();
    let dur = std::time::Duration::from_secs(duration_secs.max(1) as u64);

    crate::dbg_log!(
        "[alarm-sound] playing {} (vol={}%, dur={}s)",
        path_str,
        volume_pct,
        duration_secs
    );

    std::thread::spawn(move || {
        let (mut child, tool) = match spawn_audio_player(&path_str, volume_pct) {
            Ok(pair) => pair,
            Err(_) => {
                crate::dbg_log!(
                    "[alarm-sound] no audio tool available (tried pw-play, paplay, aplay)"
                );
                return;
            }
        };

        let deadline = std::time::Instant::now() + dur;
        let mut stopped_early = false;
        loop {
            if ALARM_GEN.load(Ordering::SeqCst) != generation
                || read_alarm_stop_token() != stop_token
            {
                stopped_early = true;
                break;
            }
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                break;
            }
            std::thread::sleep((deadline - now).min(std::time::Duration::from_millis(50)));
        }
        let _ = child.kill();
        let _ = child.wait();
        crate::dbg_log!(
            "[alarm-sound] finished ({}{})",
            tool,
            if stopped_early { ", stopped early" } else { "" }
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sound_cancels_previous_alarm_generation() {
        let before = ALARM_GEN.load(Ordering::SeqCst);
        play_alarm_sound("mbs-definitely-missing-alarm-sound", 50, 1);
        let after = ALARM_GEN.load(Ordering::SeqCst);
        assert_eq!(after, before.wrapping_add(1));
    }
}
