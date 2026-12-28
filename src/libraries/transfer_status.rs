//! `--transfer-status`: compact live progress for a wormhole transfer.
//!
//! The check runs from a unified bar item. It finds the wormhole process,
//! reads the position of its open file, and prints one short line once the
//! transfer speed can be sampled from the previous call.

use std::fs;
use std::path::{Path, PathBuf};

const SYSTEM_PREFIXES: &[&str] = &[
    "/nix/store/",
    "/usr/",
    "/lib/",
    "/lib64/",
    "/proc/",
    "/sys/",
    "/dev/",
    "/run/",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Sending,
    Receiving,
}

impl Direction {
    fn arrow(self) -> &'static str {
        match self {
            Self::Sending => "▲",
            Self::Receiving => "▼",
        }
    }
}

/// Run the command if `--transfer-status <wormhole> [pid]` was passed.
pub fn run(args: &[String]) {
    let Some(index) = args.iter().position(|arg| arg == "--transfer-status") else {
        return;
    };
    let kind = args.get(index + 1).map(String::as_str).unwrap_or("");
    let pid = args.get(index + 2).and_then(|value| parse_pid_arg(value));
    run_status(kind, pid);
    std::process::exit(0);
}

fn parse_pid_arg(value: &str) -> Option<i32> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn run_status(kind: &str, pid_arg: Option<i32>) {
    let found = if let Some(pid) = pid_arg {
        Some((pid, None))
    } else if kind == "wormhole" {
        find_wormhole()
    } else {
        None
    };
    let Some((pid, mut direction)) = found else {
        let _ = fs::remove_file(status_file(kind));
        return;
    };
    if direction.is_none() {
        direction = parse_wormhole(&read_args(pid));
    }
    let direction = direction.unwrap_or(Direction::Sending);

    let files = regular_files(pid);
    let (done, total) = if let Some(largest) = files.iter().max_by_key(|file| file.2) {
        let (fd, _, size) = *largest;
        let pos = read_fdinfo_pos(pid, fd);
        match direction {
            Direction::Sending => (pos, Some(size)),
            Direction::Receiving => (pos.max(size), None),
        }
    } else {
        (0, None)
    };
    let speed = sample(kind, pid, done);
    let eta = match (speed, total) {
        (Some(speed), Some(total)) if speed > 0.0 && total > done => {
            Some(((total - done) as f64 / speed + 0.999) as i64)
        }
        _ => None,
    };
    println!("{}", readout(direction, done, total, speed, eta));
}

fn readout(
    direction: Direction,
    done: i64,
    total: Option<i64>,
    speed: Option<f64>,
    eta: Option<i64>,
) -> String {
    let mut parts = vec![direction.arrow().to_string()];
    if let Some(total) = total.filter(|total| *total != 0) {
        parts.push(fmt_pair(done, total));
        let pct = ((done as f64 * 100.0 / total as f64) + 0.5) as i64;
        parts.push(format!("{}%", pct.clamp(0, 100)));
    } else if done != 0 {
        parts.push(fmt_bytes(done).replace(' ', ""));
    }
    if let Some(speed) = speed {
        let bytes = speed.max(0.0) as i64;
        parts.push(format!("{}/s", fmt_bytes(bytes).replace(' ', "")));
    }
    if let Some(eta) = eta {
        parts.push(fmt_duration(eta));
    }
    parts.join(" ")
}

fn fmt_bytes(n: i64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut index = 0;
    while value >= 1000.0 && index + 1 < UNITS.len() {
        value /= 1000.0;
        index += 1;
    }
    if index == 0 {
        return format!("{n} B");
    }
    let unit = UNITS[index];
    if value >= 100.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

fn fmt_pair(done: i64, total: i64) -> String {
    let (scale, unit) = if total >= 1_000_000_000 {
        (1_000_000_000.0, "GB")
    } else if total >= 1_000_000 {
        (1_000_000.0, "MB")
    } else if total >= 1_000 {
        (1_000.0, "KB")
    } else {
        (1.0, "B")
    };
    if scale == 1.0 {
        format!("{done}/{total}B")
    } else {
        format!(
            "{:.0}/{:.0}{unit}",
            done as f64 / scale,
            total as f64 / scale
        )
    }
}

fn fmt_duration(secs: i64) -> String {
    let secs = secs.max(0);
    let hours = secs / 3600;
    let rem = secs % 3600;
    let minutes = rem / 60;
    let seconds = rem % 60;
    if hours > 0 {
        format!("{hours}h{minutes}m{seconds}s")
    } else if minutes > 0 {
        format!("{minutes}m{seconds}s")
    } else {
        format!("{seconds}s")
    }
}

fn read_args(pid: i32) -> Vec<String> {
    let Ok(raw) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return Vec::new();
    };
    raw.split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

fn parse_wormhole(args: &[String]) -> Option<Direction> {
    let exec_index = args.iter().take(2).position(|arg| {
        Path::new(arg)
            .file_name()
            .is_some_and(|name| name.to_string_lossy().contains("wormhole"))
    })?;
    for arg in &args[exec_index + 1..] {
        if arg.starts_with('-') {
            continue;
        }
        return match arg.as_str() {
            "send" => Some(Direction::Sending),
            "receive" => Some(Direction::Receiving),
            _ => None,
        };
    }
    None
}

fn find_wormhole() -> Option<(i32, Option<Direction>)> {
    let entries = fs::read_dir("/proc").ok()?;
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !name.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        let args = read_args(pid);
        if args.is_empty() {
            continue;
        }
        if let Some(direction) = parse_wormhole(&args) {
            return Some((pid, Some(direction)));
        }
    }
    None
}

fn is_system_path(path: &str) -> bool {
    SYSTEM_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

fn regular_files(pid: i32) -> Vec<(i32, PathBuf, i64)> {
    let mut out = Vec::new();
    let fd_dir = format!("/proc/{pid}/fd");
    let Ok(entries) = fs::read_dir(&fd_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Ok(fd) = name.parse::<i32>() else {
            continue;
        };
        if fd <= 2 {
            continue;
        }
        let Ok(target) = fs::read_link(format!("{fd_dir}/{name}")) else {
            continue;
        };
        let Some(target_str) = target.to_str() else {
            continue;
        };
        if !target_str.starts_with('/') || is_system_path(target_str) {
            continue;
        }
        let Ok(meta) = fs::metadata(&target) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        out.push((fd, target, meta.len() as i64));
    }
    out
}

fn read_fdinfo_pos(pid: i32, fd: i32) -> i64 {
    let Ok(text) = fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")) else {
        return 0;
    };
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("pos:") {
            if let Ok(pos) = value.trim().parse::<i64>() {
                return pos;
            }
        }
    }
    0
}

fn runtime_base() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn status_file(kind: &str) -> PathBuf {
    runtime_base().join(format!("moonbeauty-{kind}-status.json"))
}

fn monotonic_secs() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a valid timespec, and CLOCK_MONOTONIC needs no setup.
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } == 0;
    if ok {
        ts.tv_sec as f64 + ts.tv_nsec as f64 / 1_000_000_000.0
    } else {
        0.0
    }
}

fn sample(kind: &str, pid: i32, done: i64) -> Option<f64> {
    let now = monotonic_secs();
    let path = status_file(kind);
    let mut speed = None;
    if let Some(prev) = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    {
        let prev_pid = prev.get("pid").and_then(serde_json::Value::as_i64);
        let prev_pos = prev.get("pos").and_then(serde_json::Value::as_i64);
        let prev_t = prev.get("t").and_then(serde_json::Value::as_f64);
        if let (Some(prev_pos), Some(prev_t)) = (prev_pos, prev_t) {
            let dt = now - prev_t;
            if prev_pid == Some(pid as i64) && dt >= 0.1 && done >= prev_pos {
                speed = Some((done - prev_pos) as f64 / dt);
            }
        }
    }
    let payload = serde_json::json!({"pid": pid, "pos": done, "t": now});
    if fs::write(&path, payload.to_string()).is_err() {
        // A missing runtime directory only loses speed sampling for this call.
    }
    speed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wormhole_direction_from_early_arguments() {
        let args = ["wormhole", "--relay", "send", "file.txt"]
            .map(String::from)
            .to_vec();
        assert_eq!(parse_wormhole(&args), Some(Direction::Sending));
        let args = ["/usr/bin/wormhole", "receive", "code"]
            .map(String::from)
            .to_vec();
        assert_eq!(parse_wormhole(&args), Some(Direction::Receiving));
        let args = ["bash", "wormhole-script", "other"]
            .map(String::from)
            .to_vec();
        assert_eq!(parse_wormhole(&args), None);
    }

    #[test]
    fn formats_sizes_pairs_and_durations() {
        assert_eq!(fmt_bytes(999), "999 B");
        assert_eq!(fmt_bytes(1_500), "1.5 KB");
        assert_eq!(fmt_bytes(250_000_000), "250 MB");
        assert_eq!(fmt_pair(12_000_000_000, 26_000_000_000), "12/26GB");
        assert_eq!(fmt_pair(512, 1024), "1/1KB");
        assert_eq!(fmt_duration(45), "45s");
        assert_eq!(fmt_duration(153), "2m33s");
        assert_eq!(fmt_duration(10_845), "3h0m45s");
    }

    #[test]
    fn builds_compact_transfer_line() {
        let line = readout(
            Direction::Sending,
            done_value(),
            Some(26_000_000_000),
            Some(1_300_000.0),
            Some(10_845),
        );
        assert_eq!(line, "▲ 12/26GB 46% 1.3MB/s 3h0m45s");
        let line = readout(Direction::Receiving, 2_500, None, None, None);
        assert_eq!(line, "▼ 2.5KB");
    }

    fn done_value() -> i64 {
        12_000_000_000
    }
}
