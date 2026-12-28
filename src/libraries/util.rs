//! Small helpers shared across the backend and the overlays.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current wall-clock time as whole seconds since the Unix epoch.
pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Current wall-clock time in milliseconds since the Unix epoch.
pub fn now_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Modification time in nanoseconds and byte length of `path`. `None` when
/// the file cannot be read.
pub fn file_stamp(path: &std::path::Path) -> Option<(u128, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((modified, meta.len()))
}

/// Cut a string to at most `max` characters, never splitting a UTF-8 sequence.
pub fn truncate_chars(s: &str, max: usize) -> String {
    truncate_tail(s, max, "")
}

/// Like [`truncate_chars`], but a cut string ends in `tail`.
/// `max` counts the tail characters.
pub fn truncate_tail(s: &str, max: usize, tail: &str) -> String {
    let keep = max.saturating_sub(tail.chars().count());
    // One walk: stop at the cut instead of counting the whole string first.
    match s.char_indices().nth(keep) {
        None => s.to_string(),
        Some((cut, _)) => format!("{}{}", &s[..cut], tail),
    }
}

/// `~` and `~/path` with the first component replaced by the home directory.
/// Any other path comes back as it went in, trimmed.
pub fn expand_tilde(raw: &str) -> std::path::PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return crate::libraries::process::home_dir();
    }
    match trimmed.strip_prefix("~/") {
        Some(rest) => crate::libraries::process::home_dir().join(rest),
        None => std::path::PathBuf::from(trimmed),
    }
}

/// Name of the active Linux virtual console, for example `tty2`.
pub fn active_tty() -> Option<String> {
    std::fs::read_to_string("/sys/class/tty/tty0/active")
        .ok()
        .map(|s| s.trim().to_string())
}

/// Case-insensitive substring test. `needle` may be in any case, and an empty
/// needle matches everything.
///
/// ASCII text is compared in place: the search runs on every keystroke over
/// rows of text, and a lowercased copy of each row was most of the work. Text
/// outside ASCII falls back to lowercase copies of both sides, so `Ärger`
/// still matches `ärger`.
pub fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        haystack
            .as_bytes()
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
    } else {
        haystack.to_lowercase().contains(&needle.to_lowercase())
    }
}

/// Case-insensitive prefix test. ASCII compares in place; text outside ASCII
/// falls back to lowercase copies.
pub fn starts_with_ignore_case(haystack: &str, prefix: &str) -> bool {
    if haystack.is_ascii() && prefix.is_ascii() {
        haystack
            .as_bytes()
            .get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
    } else {
        haystack.to_lowercase().starts_with(&prefix.to_lowercase())
    }
}

/// Case-insensitive whole-string equality. ASCII compares in place; text
/// outside ASCII falls back to lowercase copies.
pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        a.to_lowercase() == b.to_lowercase()
    }
}

/// serde default for switches that are on unless configured off.
pub fn default_true() -> bool {
    true
}

/// Show a desktop notification. Returns whether the sender could be started;
/// callers that ignore the result still let a missing daemon pass quietly.
pub fn notify(app: &str, title: &str, body: &str) -> bool {
    notify_with_urgency(app, title, body, None)
}

/// Show a critical desktop notification (`-u critical`). Returns whether the
/// sender could be started.
pub fn notify_urgent(app: &str, title: &str, body: &str) -> bool {
    notify_with_urgency(app, title, body, Some("critical"))
}

/// How long an in-process alert waits for the notification service. Some
/// callers run in the update loop, so a stuck service must not freeze them.
const NOTIFY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(750);

struct AlertJob {
    app: String,
    title: String,
    body: String,
    level: u8,
    reply: std::sync::mpsc::SyncSender<bool>,
}

async fn send_alert_dbus(
    conn: &mut Option<zbus::Connection>,
    app: &str,
    title: &str,
    body: &str,
    level: u8,
) -> bool {
    if conn.is_none() {
        match zbus::Connection::session().await {
            Ok(connection) => *conn = Some(connection),
            Err(_) => return false,
        }
    }
    let result = {
        let Some(connection) = conn.as_ref() else {
            return false;
        };
        let mut hints: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
            std::collections::HashMap::new();
        hints.insert("urgency", zbus::zvariant::Value::U8(level));
        connection
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(app, 0u32, "", title, body, Vec::<&str>::new(), hints, -1i32),
            )
            .await
    };
    if result.is_err() {
        // A timed-out connection can still hold a late reply; reconnect for
        // the next alert instead of reusing a broken stream.
        *conn = None;
    }
    result.is_ok()
}

fn alert_worker(rx: std::sync::mpsc::Receiver<AlertJob>) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let mut conn: Option<zbus::Connection> = None;
    while let Ok(job) = rx.recv() {
        let AlertJob {
            app,
            title,
            body,
            level,
            reply,
        } = job;
        let result = rt.block_on(async {
            tokio::select! {
                _ = tokio::time::sleep(NOTIFY_TIMEOUT) => None,
                sent = send_alert_dbus(&mut conn, &app, &title, &body, level) => Some(sent),
            }
        });
        if result.is_none() {
            conn = None;
        }
        let _ = reply.send(result.unwrap_or(false));
    }
}

fn alert_worker_tx() -> &'static std::sync::mpsc::Sender<AlertJob> {
    use std::sync::OnceLock;
    static TX: OnceLock<std::sync::mpsc::Sender<AlertJob>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<AlertJob>();
        let _ = std::thread::Builder::new()
            .name("mbs-notify".into())
            .spawn(move || alert_worker(rx));
        tx
    })
}

/// Send a notification to the session's `org.freedesktop.Notifications`
/// service in this process. The shell owns that name, so in-process alerts
/// go through the same toast path as every other application.
fn notify_via_dbus(app: &str, title: &str, body: &str, urgency: Option<&str>) -> bool {
    let level: u8 = if urgency == Some("critical") { 2 } else { 1 };
    let (reply, reply_rx) = std::sync::mpsc::sync_channel(1);
    let job = AlertJob {
        app: app.to_string(),
        title: title.to_string(),
        body: body.to_string(),
        level,
        reply,
    };
    if alert_worker_tx().send(job).is_err() {
        return false;
    }
    reply_rx
        .recv_timeout(NOTIFY_TIMEOUT + std::time::Duration::from_millis(250))
        .unwrap_or(false)
}

fn notify_with_urgency(app: &str, title: &str, body: &str, urgency: Option<&str>) -> bool {
    if notify_via_dbus(app, title, body, urgency) {
        return true;
    }
    let mut cmd = std::process::Command::new("notify-send");
    if let Some(urgency) = urgency {
        cmd.args(["-u", urgency]);
    }
    cmd.args(["-a", app, "--", title, body]);
    crate::libraries::process::spawn_and_reap(&mut cmd).is_ok()
}

/// Put `text` on the Wayland clipboard. Returns whether wl-copy succeeded.
pub async fn copy_to_clipboard(text: &str) -> bool {
    tokio::process::Command::new("wl-copy")
        .arg(text)
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Open a path or URL with the desktop's default application.
pub fn open_external(target: impl AsRef<std::ffi::OsStr>) {
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(target);
    let _ = crate::libraries::process::spawn_and_reap(&mut cmd);
}

/// GET `url` with curl. Returns `(succeeded, body)`. An `Err` means curl could
/// not be started; a non-zero curl exit is `Ok((false, stdout))`.
pub async fn curl_get(
    url: &str,
    timeout_secs: u64,
    user_agent: Option<&str>,
) -> Result<(bool, Vec<u8>), String> {
    let timeout = timeout_secs.to_string();
    let mut cmd = tokio::process::Command::new("curl");
    cmd.args(["-s", "--max-time", &timeout]);
    if let Some(agent) = user_agent {
        cmd.args(["-A", agent]);
    }
    let out = cmd.arg(url).output().await.map_err(|e| e.to_string())?;
    Ok((out.status.success(), out.stdout))
}

/// Move through `len` items with wrap-around. `None` starts at the first item
/// forward, or the last item backward.
pub fn step_wrap(current: Option<usize>, len: usize, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match current {
        None if forward => Some(0),
        None => Some(len - 1),
        Some(i) if forward => Some((i + 1) % len),
        Some(i) => Some((i + len - 1) % len),
    }
}

/// Copy `text` with wl-copy and show a desktop notification.
pub async fn copy_with_notice(text: &str, app: &str, title: &str) {
    if text.is_empty() {
        return;
    }
    let _ = copy_to_clipboard(text).await;
    notify(app, title, text);
}

/// Keyboard subscription that turns Escape into `$msg`.
///
/// A macro, not a function: iced's `listen_with` needs a plain function
/// pointer, so the closure must capture nothing.
#[macro_export]
macro_rules! escape_subscription {
    ($msg:expr) => {
        iced::event::listen_with(|event, _status, _window| {
            let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) = event else {
                return None;
            };
            (key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)).then(|| $msg)
        })
    };
}

#[cfg(test)]
mod tests {
    use super::{contains_ignore_case, eq_ignore_case, starts_with_ignore_case};

    #[test]
    fn case_insensitive_match_covers_ascii_unicode_and_edge_cases() {
        assert!(contains_ignore_case("Steam Receipt", "steam"));
        assert!(contains_ignore_case("Steam Receipt", "STEAM"));
        assert!(contains_ignore_case("Ärger im Büro", "ärger"));
        assert!(contains_ignore_case("Ärger im Büro", "ÄRGER"));
        assert!(!contains_ignore_case("Steam", "stema"));
        assert!(!contains_ignore_case("abc", "abcd"));
        assert!(contains_ignore_case("anything", ""));
        assert!(starts_with_ignore_case("Steam Receipt", "steam"));
        assert!(starts_with_ignore_case("Ärger", "ÄR"));
        assert!(!starts_with_ignore_case("Steam", "team"));
        assert!(eq_ignore_case("Steam", "STEAM"));
        assert!(eq_ignore_case("Ärger", "ärger"));
        assert!(!eq_ignore_case("Steam", "Steam Receipt"));
    }
}
