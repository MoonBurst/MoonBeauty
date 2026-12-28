//! Notification text-to-speech readout formatting and dispatch.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Closures waiting to speak. Each one does the player invocation for one
/// announcement, so the worker is the only thing talkative at any moment.
type Utterance = Box<dyn FnOnce() + Send>;

/// Pending announcements kept before the oldest is dropped.
const MAX_PENDING: usize = 3;

/// An announcement that has waited this long is no longer news; skip it.
const MAX_STALENESS: Duration = Duration::from_secs(30);

struct TtsQueue {
    /// Queued utterances with the key identifying what they will say.
    pending: Mutex<VecDeque<(Instant, String, Utterance)>>,
    /// Key of the utterance the worker is speaking right now.
    in_flight: Mutex<Option<String>>,
    ready: Condvar,
}

impl TtsQueue {
    fn new() -> Self {
        Self {
            pending: Mutex::new(VecDeque::new()),
            in_flight: Mutex::new(None),
            ready: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<(Instant, String, Utterance)>> {
        crate::libraries::process::lock_or_recover(&self.pending)
    }

    fn in_flight(&self) -> MutexGuard<'_, Option<String>> {
        crate::libraries::process::lock_or_recover(&self.in_flight)
    }

    /// Queue one utterance, skipping it when the same announcement is already
    /// waiting or being spoken, and dropping the oldest pending one when full so
    /// a burst degrades into the freshest few announcements instead of a backlog.
    fn push(&self, key: String, speak: Utterance) {
        let mut pending = self.lock();
        let already_queued = pending.iter().any(|(_, queued, _)| *queued == key);
        if already_queued || self.in_flight().as_deref() == Some(key.as_str()) {
            crate::dbg_log!("[tts] skipping duplicate announcement: {key:?}");
            return;
        }
        while pending.len() >= MAX_PENDING {
            pending.pop_front();
            crate::dbg_log!(
                "[tts] {} announcements pending, dropping the oldest",
                MAX_PENDING
            );
        }
        pending.push_back((Instant::now(), key, speak));
        drop(pending);
        self.ready.notify_one();
    }
}

static QUEUE: OnceLock<&'static TtsQueue> = OnceLock::new();

/// The one queue every announcement goes through, with its worker running.
fn queue() -> &'static TtsQueue {
    QUEUE.get_or_init(|| {
        let queue: &'static TtsQueue = Box::leak(Box::new(TtsQueue::new()));
        match std::thread::Builder::new()
            .name("mbs-tts".into())
            .spawn(move || run(queue))
        {
            Ok(_) => {}
            Err(e) => eprintln!("[tts] worker spawn failed: {e}"),
        }
        queue
    })
}

/// Speak queued announcements one at a time, oldest first.
fn run(queue: &'static TtsQueue) -> ! {
    loop {
        let (queued_at, key, speak) = {
            let mut pending = queue.lock();
            loop {
                if let Some(next) = pending.pop_front() {
                    break next;
                }
                pending = queue
                    .ready
                    .wait(pending)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };
        let waited = queued_at.elapsed();
        if waited > MAX_STALENESS {
            crate::dbg_log!(
                "[tts] dropping stale announcement queued {:.1}s ago",
                waited.as_secs_f32()
            );
            continue;
        }
        *queue.in_flight() = Some(key);
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(speak));
        if outcome.is_err() {
            eprintln!("[tts] announcement panicked; worker continuing");
        }
        *queue.in_flight() = None;
    }
}

/// Hand one announcement to the TTS worker instead of running it here. `key`
/// identifies what will be said, so a repeat can be recognised and dropped.
fn enqueue(key: String, speak: impl FnOnce() + Send + 'static) {
    queue().push(key, Box::new(speak));
}

/// Spawn order for the built-in TTS players. `sage-tts` has no volume option,
/// so when the volume is not full, try the players that accept one first and
/// keep `sage-tts` as the last resort rather than dropping it entirely.
fn player_candidates(volume: u32) -> Vec<String> {
    let sage = ["/run/current-system/sw/bin/sage-tts", "sage-tts"];
    let others = ["spd-say", "espeak-ng", "espeak"];
    let mut out = Vec::with_capacity(5);
    if volume.min(100) == 100 {
        out.extend(sage.iter().map(|bin| (*bin).to_string()));
        out.extend(others.iter().map(|bin| (*bin).to_string()));
    } else {
        out.extend(others.iter().map(|bin| (*bin).to_string()));
        out.extend(sage.iter().map(|bin| (*bin).to_string()));
    }
    out
}

/// Volume flags for a built-in TTS player. `spd-say` takes -100..100 with 0
/// as its default level, so map 0..100% across the whole range.
fn player_args(bin: &str, volume: u32) -> Vec<String> {
    let pct = volume.min(100) as i32;
    if bin.ends_with("spd-say") {
        vec!["-i".into(), (pct * 2 - 100).to_string()]
    } else if bin.contains("espeak") {
        vec!["-a".into(), (pct * 2).to_string()]
    } else {
        Vec::new()
    }
}

pub fn speak_tts(
    app_name: &str,
    summary: &str,
    body: &str,
    custom_readout: Option<&str>,
    known_sender: Option<&str>,
    tts_command: Option<String>,
    volume: u32,
    read_body: bool,
) {
    let a = app_name.to_string();
    let s = summary.to_string();
    let b = body.to_string();
    // The name the user set in the sender's profile, when a profile matched.
    let profile_name = known_sender.map(strip_name_tags).filter(|n| !n.is_empty());
    let mut readout_template = custom_readout.map(|s| s.to_string()).unwrap_or_else(|| {
        let lower = format!("{} {}", s, b).to_lowercase();
        if lower.contains("logged in") || lower.contains("signed in") {
            "{sender} has logged in".to_string()
        } else {
            "Message from {sender}".to_string()
        }
    });
    if !read_body {
        for pat in [
            ": {body}",
            ": $body",
            ": {message}",
            ": $message",
            " - {body}",
            " - $body",
            " - {message}",
            " - $message",
            " {body}",
            " $body",
            " {message}",
            " $message",
            "{body}",
            "$body",
            "{message}",
            "$message",
        ] {
            readout_template = readout_template.replace(pat, "");
        }
        readout_template = readout_template
            .trim()
            .trim_end_matches(':')
            .trim()
            .to_string();
    }

    let key = format!("{}|{}|{}|{}", a, s, b, read_body);
    enqueue(key, move || {
        // Smart sender extraction
        let mut sender = String::new();
        let mut msg = b.clone();

        // 1. Try to parse "Alice: Hello" from the body. A display name may
        //    carry a tag ("Alice [federated.nexus]") or pronouns
        //    ("Alice (they/she)"); drop those and keep the name.
        if let Some(idx) = b.find(':') {
            let prefix = b[..idx].trim();
            let name = strip_name_tags(prefix);
            if !name.is_empty() && name.chars().count() <= 60 && !prefix.contains("http") {
                sender = name;
                msg = b[idx + 1..].trim().to_string();
            }
        }

        // 2. If no sender found, check if the summary is a real name
        if sender.is_empty() {
            let lower = s.to_lowercase();
            let is_generic = lower.contains("new message")
                || lower.contains("new voice")
                || lower.contains("voice activity")
                || lower.contains("notification")
                || lower == "test"
                || looks_like_action(&s)
                || is_program_name(&s, &a);

            if !is_generic {
                sender = s.clone();
                // Strip common login suffixes so "{sender} has logged in"
                // doesn't become "Player has logged in has logged in".
                let lower_sender = sender.to_lowercase();
                for suffix in [
                    " has logged in",
                    " has signed in",
                    " is now online",
                    " logged in",
                ] {
                    if lower_sender.ends_with(suffix) {
                        sender = sender[..sender.len() - suffix.len()].trim().to_string();
                        break;
                    }
                }
            } else {
                // Summary is generic. Try to find the real sender:
                //   "New Voice from Alice" -> "Alice"
                //   "Alice spoke in room"  -> "Alice"
                //   "Alice" (short body)   -> "Alice"
                //   else                   -> app name
                if let Some(name) = extract_from_phrase(&s) {
                    sender = name;
                } else if let Some(name) = extract_leading_name(&b) {
                    // Walk words instead of slicing by the joined name's byte
                    // length: extra spaces or non-ASCII letters made that cut
                    // land inside a character or leave part of the name behind.
                    let remaining = strip_leading_words(&b, name.split_whitespace().count())
                        .trim()
                        .to_string();
                    sender = name;
                    if !remaining.is_empty() {
                        msg = remaining;
                    }
                } else {
                    sender = a.clone();
                }
            }
        }

        // A tag can also arrive on a summary-derived sender.
        sender = strip_name_tags(&sender);

        // Belt-and-suspenders: reject any sender that still looks
        // like an action phrase, using the app name instead.
        if !sender.is_empty() && looks_like_action(&sender) {
            crate::dbg_log!(
                "[tts-sanitize] rejecting action-phrase sender={:?}, using app={:?}",
                sender,
                a
            );
            sender = a.clone();
        }

        // Post-process: try to rescue a bad sender by looking in
        // the summary. Runs after the primary extraction so we can
        // also improve cases where the original path fell back to
        // the app name or used an action phrase as the "name".
        let needs_tts_rescue = sender.is_empty() || sender == a || looks_like_action(&sender);
        if needs_tts_rescue {
            let sender_before = sender.clone();
            let rescued = extract_name_from_summary(&s)
                .or_else(|| extract_from_phrase(&s))
                .or_else(|| looks_like_clean_name(&s).then(|| s.trim().to_string()));
            match rescued {
                Some(n) => {
                    crate::dbg_log!(
                        "[tts-rescue] summary={:?} sender {:?} -> {:?}",
                        s,
                        sender_before,
                        n
                    );
                    sender = n;
                }
                None => {
                    if sender.is_empty() || looks_like_action(&sender) || sender == a {
                        crate::dbg_log!(
                            "[tts-rescue] no name in summary={:?}, using app={:?}",
                            s,
                            a
                        );
                        sender = a.clone();
                    }
                }
            }
        }

        // A matched friend profile knows who sent this. Its name wins over any
        // guess from the summary or the body prefix, so the readout always
        // says the name the user set for that person.
        if let Some(name) = &profile_name {
            if *name != sender {
                crate::dbg_log!(
                    "[tts-profile] sender {:?} -> profile name {:?}",
                    sender,
                    name
                );
            }
            sender = name.clone();
        }

        let template_has_body = ["{body}", "$body", "{message}", "$message"]
            .iter()
            .any(|k| readout_template.contains(k));
        let is_login_rule = {
            let low = readout_template.to_lowercase();
            low.contains("logged in") || low.contains("signed in")
        };
        let mut spoken = readout_template.clone();
        for (key, val) in [
            ("{sender}", &sender),
            ("$sender", &sender),
            ("{user}", &sender),
            ("$user", &sender),
            ("{name}", &sender),
            ("$name", &sender),
            ("{message}", &msg),
            ("$message", &msg),
            ("{body}", &msg),
            ("$body", &msg),
            ("{summary}", &s),
            ("$summary", &s),
            ("{app}", &a),
            ("$app", &a),
            ("{app_name}", &a),
            ("$app_name", &a),
            ("{appname}", &a),
            ("$appname", &a),
        ] {
            spoken = spoken.replace(key, val);
        }

        if read_body && !template_has_body && !is_login_rule {
            let clean_msg = msg.trim();
            if !clean_msg.is_empty() && !clean_msg.eq_ignore_ascii_case(&sender) {
                spoken = format!("{}: {}", spoken.trim_end(), clean_msg);
            }
        }

        crate::dbg_log!("[tts-trace] app={:?} summary={:?} body={:?}", a, s, b);
        crate::dbg_log!(
            "[tts-trace] extracted sender={:?} message={:?}",
            sender,
            msg
        );
        crate::dbg_log!(
            "[tts-trace] template={:?} -> spoken={:?}",
            readout_template,
            spoken
        );

        if let Some(cmd) = tts_command {
            let vol_str = format!("{:.2}", (volume as f32) / 100.0);
            let script = if cmd.contains("{text}") {
                cmd.replace("{text}", "\"$1\"")
                    .replace("{volume}", &vol_str)
            } else {
                format!("{} \"$1\"", cmd).replace("{volume}", &vol_str)
            };
            match std::process::Command::new("sh")
                .args(["-c", &script, "--", &spoken])
                .output()
            {
                Ok(o) => crate::dbg_log!(
                    "[tts] custom exit={:?} stderr={}",
                    o.status.code(),
                    String::from_utf8_lossy(&o.stderr)
                        .trim()
                        .chars()
                        .take(200)
                        .collect::<String>(),
                ),
                Err(e) => eprintln!("[tts] custom spawn failed: {e}"),
            }
            return;
        }

        let candidates = player_candidates(volume);
        let mut tried: Vec<String> = Vec::new();
        for bin in &candidates {
            tried.push(bin.clone());
            let mut cmd = std::process::Command::new(bin);
            cmd.args(player_args(bin, volume));
            match cmd.arg(&spoken).output() {
                Ok(o) => {
                    let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    let really_ok = o.status.success() && !stderr.contains("daemon not running");
                    if really_ok {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    eprintln!("[tts] spawn {} failed: {e}", bin);
                    return;
                }
            }
        }
        eprintln!("[tts] NO TTS BINARY FOUND; tried {:?}", tried);
    });
}

/// True when `text` looks like a clean person-name summary:
/// short, no separators, no action verbs, all words capitalised,
/// and no generic notification vocabulary.
/// Cut a display-name tag or pronoun group from the end of `name`:
///   "Alice [federated.nexus]" -> "Alice"
///   "Alice (they/she)"        -> "Alice"
///   "Alice [a] (they/she)"    -> "Alice"
fn strip_name_tags(name: &str) -> String {
    let mut out = name.trim().to_string();
    loop {
        let trimmed = out.trim_end();
        let Some((open, _close)) = [('[', ']'), ('(', ')'), ('{', '}'), ('<', '>')]
            .into_iter()
            .find(|(_, close)| trimmed.ends_with(*close))
        else {
            break;
        };
        let Some(idx) = trimmed.rfind(open) else {
            break;
        };
        let head = trimmed[..idx].trim();
        if head.is_empty() {
            break;
        }
        out = head.to_string();
    }
    out.trim().to_string()
}

/// True when `summary` is the name of the program itself ("Sable Client" for
/// app "@sable/electron"), so it must never be read as a person's name.
fn is_program_name(summary: &str, app_name: &str) -> bool {
    let words = |t: &str| -> Vec<String> {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let summary_words = words(summary);
    if summary_words.is_empty() {
        return true;
    }
    let app_words = words(app_name);
    // Every summary word appears in the app name: "Sable" for "@sable/electron".
    let all_in_app = !app_words.is_empty()
        && summary_words
            .iter()
            .all(|w| app_words.iter().any(|a| a.contains(w.as_str())));
    // Or the summary ends in a client label: "Sable Client", "Discord App".
    const LABELS: &[&str] = &["client", "app", "desktop", "messenger", "electron"];
    let client_label = summary_words
        .last()
        .is_some_and(|w| LABELS.contains(&w.as_str()));
    all_in_app || client_label
}

fn looks_like_clean_name(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 40 {
        return false;
    }
    if trimmed.contains(':')
        || trimmed.contains(" - ")
        || trimmed.contains('/')
        || trimmed.contains('(')
        || trimmed.contains(')')
    {
        return false;
    }
    if looks_like_action(trimmed) {
        return false;
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.is_empty() || words.len() > 4 {
        return false;
    }
    const GENERIC: &[&str] = &[
        "new",
        "message",
        "messages",
        "voice",
        "activity",
        "notification",
        "notifications",
        "alert",
        "alerts",
        "system",
        "test",
        "app",
        "you",
        "have",
        "a",
        "an",
        "the",
        "this",
        "that",
        "incoming",
        "audio",
        "video",
        "call",
        "missed",
        "recent",
        "update",
        "updates",
        "reminder",
        "warning",
        "info",
        "success",
        "error",
        "received",
        "unread",
        "from",
        "to",
        "in",
        "on",
        "at",
        "by",
        "here",
        "there",
    ];
    words.iter().all(|w| {
        let starts_upper = w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
        let is_generic = GENERIC.iter().any(|g| g.eq_ignore_ascii_case(w));
        starts_upper && !is_generic
    })
}

fn looks_like_action(text: &str) -> bool {
    const VERBS: &[&str] = &[
        "spoke",
        "speaks",
        "said",
        "says",
        "sent",
        "sends",
        "started",
        "starts",
        "called",
        "calls",
        "joined",
        "joins",
        "left",
        "leaves",
        "replied",
        "replies",
        "mentioned",
        "mentions",
        "pinged",
        "pings",
        "posted",
        "posts",
        "reacted",
        "reacts",
        "uploaded",
        "uploads",
        "shared",
        "shares",
        "playing",
        "paused",
        "changed",
        "updated",
    ];
    VERBS
        .iter()
        .any(|v| text.split_whitespace().any(|w| w.eq_ignore_ascii_case(v)))
}

/// Extract a leading name from "Alice spoke in room" -> "Alice".
/// Rejects generic sentence prefixes ("New", "Voice", "Audio", …).
fn extract_leading_name(text: &str) -> Option<String> {
    const GENERIC_PREFIX: &[&str] = &[
        "new",
        "a",
        "an",
        "the",
        "this",
        "that",
        "voice",
        "audio",
        "video",
        "incoming",
        "notification",
        "system",
        "app",
        "activity",
        "alert",
    ];
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    if GENERIC_PREFIX
        .iter()
        .any(|p| words[0].eq_ignore_ascii_case(p))
    {
        return None;
    }
    let is_name_word = |w: &str| -> bool {
        !w.is_empty()
            && w.chars()
                .all(|c| c.is_alphabetic() || c == '-' || c == '_' || c == '.')
            && w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
    };
    let mut name_parts = Vec::new();
    for w in words.iter().take(3) {
        if is_name_word(w) {
            name_parts.push(*w);
        } else {
            break;
        }
    }
    if name_parts.is_empty() {
        None
    } else {
        Some(name_parts.join(" "))
    }
}

/// Try to find a person name inside a summary that is NOT of the
/// form "… from Name". Handles common Electron/Horizon shapes:
///   "Genesis Frost: New Message"  -> "Genesis Frost"
///   "Genesis Frost - New Message" -> "Genesis Frost"
///   "Genesis Frost spoke in…"     -> "Genesis Frost"
fn extract_name_from_summary(text: &str) -> Option<String> {
    const MAX_NAME_CHARS: usize = 40;
    // 1) "Name: rest" — split on the first colon
    if let Some(idx) = text.find(':') {
        let candidate = strip_name_tags(text[..idx].trim());
        if !candidate.is_empty()
            && candidate.chars().count() <= MAX_NAME_CHARS
            && candidate.chars().any(|c| c.is_alphabetic())
        {
            return Some(candidate);
        }
    }
    // 2) "Name - rest" — split on " - "
    if let Some(idx) = text.find(" - ") {
        let candidate = strip_name_tags(text[..idx].trim());
        if !candidate.is_empty() && candidate.chars().count() <= MAX_NAME_CHARS {
            return Some(candidate);
        }
    }
    // 3) "Name <verb> rest" — leading words before the first action verb
    let words: Vec<&str> = text.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        if looks_like_action(w) && i > 0 {
            let candidate = words[..i].join(" ");
            if candidate.chars().count() <= MAX_NAME_CHARS {
                return Some(candidate);
            }
            break;
        }
    }
    None
}

/// Text after the first `count` words, keeping the original whitespace.
fn strip_leading_words(text: &str, count: usize) -> &str {
    if count == 0 {
        return text;
    }
    let mut words = 0;
    let mut in_word = false;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            if in_word {
                words += 1;
                in_word = false;
                if words == count {
                    return &text[i..];
                }
            }
        } else {
            in_word = true;
        }
    }
    ""
}

fn extract_from_phrase(text: &str) -> Option<String> {
    // ASCII lowering keeps byte offsets aligned with `text`; full Unicode
    // lowering can change the length and shift the cut into the wrong place.
    let lower = text.to_ascii_lowercase();
    let idx = lower.find(" from ")?;
    let after = text[idx + 6..].trim();
    if after.is_empty() {
        return None;
    }
    let name: String = after
        .split_whitespace()
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = name.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '-');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod queue_tests {
    use super::*;

    #[test]
    fn configured_volume_reaches_spd_say_and_espeak() {
        assert_eq!(player_args("spd-say", 0), vec!["-i", "-100"]);
        assert_eq!(player_args("spd-say", 50), vec!["-i", "0"]);
        assert_eq!(player_args("spd-say", 100), vec!["-i", "100"]);
        assert_eq!(player_args("espeak-ng", 30), vec!["-a", "60"]);
        assert_eq!(player_args("espeak", 100), vec!["-a", "200"]);
        assert!(player_args("/run/current-system/sw/bin/sage-tts", 50).is_empty());
    }

    #[test]
    fn volume_aware_players_go_first_when_volume_is_not_full() {
        assert_eq!(
            player_candidates(100)[0],
            "/run/current-system/sw/bin/sage-tts"
        );
        let quiet = player_candidates(50);
        assert_eq!(quiet[0], "spd-say");
        assert_eq!(quiet.last().unwrap(), "sage-tts");
    }

    fn push(queue: &TtsQueue, key: &str, value: usize, log: &std::sync::Arc<Mutex<Vec<usize>>>) {
        let log = log.clone();
        queue.push(
            key.to_string(),
            Box::new(move || log.lock().unwrap().push(value)),
        );
    }

    fn len(queue: &TtsQueue) -> usize {
        queue.lock().len()
    }

    #[test]
    fn queue_keeps_pending_in_arrival_order() {
        let queue = TtsQueue::new();
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        for i in 0..MAX_PENDING {
            push(&queue, &format!("key-{i}"), i, &log);
        }
        assert_eq!(len(&queue), MAX_PENDING);
        while let Some((_, _, speak)) = queue.lock().pop_front() {
            speak();
        }
        assert_eq!(*log.lock().unwrap(), vec![0, 1, 2]);
    }

    #[test]
    fn push_drops_the_oldest_when_full() {
        let queue = TtsQueue::new();
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        for i in 0..MAX_PENDING + 2 {
            push(&queue, &format!("key-{i}"), i, &log);
        }
        assert_eq!(len(&queue), MAX_PENDING);
        while let Some((_, _, speak)) = queue.lock().pop_front() {
            speak();
        }
        assert_eq!(*log.lock().unwrap(), vec![2, 3, 4]);
    }

    #[test]
    fn duplicate_key_is_skipped_while_pending() {
        let queue = TtsQueue::new();
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        push(&queue, "same", 1, &log);
        push(&queue, "same", 2, &log);
        assert_eq!(len(&queue), 1);
        while let Some((_, _, speak)) = queue.lock().pop_front() {
            speak();
        }
        assert_eq!(*log.lock().unwrap(), vec![1]);
    }

    #[test]
    fn duplicate_key_is_skipped_while_in_flight() {
        let queue = TtsQueue::new();
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        *queue.in_flight() = Some("same".to_string());
        push(&queue, "same", 1, &log);
        assert_eq!(len(&queue), 0);
    }

    #[test]
    fn distinct_keys_are_all_kept() {
        let queue = TtsQueue::new();
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        push(&queue, "alice", 1, &log);
        push(&queue, "bob", 2, &log);
        assert_eq!(len(&queue), 2);
    }
}

/// Pins the sender-extraction heuristics so the readout can be lifted out of
/// the worker without silently changing what gets announced.
#[cfg(test)]
mod heuristic_tests {
    use super::*;

    #[test]
    fn action_phrases_are_recognised_ignoring_case() {
        assert!(looks_like_action("Alice spoke in room"));
        assert!(looks_like_action("Alice SPOKE"));
        assert!(looks_like_action("Started"));
        assert!(looks_like_action("Alice Reacted to your message"));
        assert!(!looks_like_action("Alice"));
        assert!(!looks_like_action("Alice: hello there"));
        assert!(!looks_like_action(""));
    }

    #[test]
    fn clean_names_are_short_capitalised_and_free_of_generic_words() {
        assert!(looks_like_clean_name("Alice"));
        assert!(looks_like_clean_name("Genesis Frost"));
        assert!(looks_like_clean_name("  Alice  "));

        assert!(!looks_like_clean_name(""));
        assert!(!looks_like_clean_name("New Message"));
        assert!(!looks_like_clean_name("Alice: hello"));
        assert!(!looks_like_clean_name("Alice - hello"));
        assert!(!looks_like_clean_name("Alice (work)"));
        assert!(!looks_like_clean_name("Alice spoke"));
        assert!(!looks_like_clean_name("alice"));
        assert!(!looks_like_clean_name("One Two Three Four Five"));
    }

    #[test]
    fn leading_name_takes_at_most_three_name_words() {
        assert_eq!(
            extract_leading_name("Alice spoke in room").as_deref(),
            Some("Alice")
        );
        assert_eq!(
            extract_leading_name("Genesis Frost spoke").as_deref(),
            Some("Genesis Frost")
        );
        assert_eq!(extract_leading_name("Alice").as_deref(), Some("Alice"));

        // Generic sentence openers are never names.
        assert_eq!(extract_leading_name("New Voice from Alice"), None);
        assert_eq!(extract_leading_name("The server restarted"), None);
        // A lowercase word or punctuation ends the name immediately.
        assert_eq!(extract_leading_name("alice spoke"), None);
        assert_eq!(extract_leading_name("Alice, welcome"), None);
        assert_eq!(extract_leading_name(""), None);
    }

    #[test]
    fn summary_names_come_from_colon_dash_or_verb_shapes() {
        assert_eq!(
            extract_name_from_summary("Genesis Frost: New Message").as_deref(),
            Some("Genesis Frost")
        );
        assert_eq!(
            extract_name_from_summary("Genesis Frost - New Message").as_deref(),
            Some("Genesis Frost")
        );
        assert_eq!(
            extract_name_from_summary("Genesis Frost spoke in #general").as_deref(),
            Some("Genesis Frost")
        );
        assert_eq!(
            extract_name_from_summary("Alice said hi").as_deref(),
            Some("Alice")
        );

        // Nothing name-shaped in these.
        assert_eq!(extract_name_from_summary("New Message"), None);
        assert_eq!(extract_name_from_summary(": hi"), None);
        assert_eq!(extract_name_from_summary("spoke in room"), None);
        assert_eq!(extract_name_from_summary(""), None);
    }

    #[test]
    fn leading_words_keep_their_byte_boundaries() {
        assert_eq!(strip_leading_words("Alice  Bé spoke", 2), " spoke");
        assert_eq!(strip_leading_words("Alice", 1), "");
        assert_eq!(strip_leading_words("Alice", 0), "Alice");
        // A name with extra spaces must not leave part of the name behind.
        let body = "Alice  Bé spoke";
        let name = extract_leading_name(body).unwrap();
        assert_eq!(name, "Alice Bé");
        assert_eq!(
            strip_leading_words(body, name.split_whitespace().count()).trim(),
            "spoke"
        );
    }

    #[test]
    fn from_phrases_find_the_ascii_marker_after_unicode_text() {
        assert_eq!(
            extract_from_phrase("İİ from Alice").as_deref(),
            Some("Alice")
        );
        assert_eq!(
            extract_from_phrase("Ärger from Bob").as_deref(),
            Some("Bob")
        );
    }

    #[test]
    fn tags_and_pronouns_are_cut_from_display_names() {
        assert_eq!(strip_name_tags("Alice"), "Alice");
        assert_eq!(strip_name_tags("Alice [federated.nexus]"), "Alice");
        assert_eq!(strip_name_tags("Alice (they/she)"), "Alice");
        assert_eq!(strip_name_tags("Alice [a] (they/she)"), "Alice");
        // A group that does not close the name is left alone.
        assert_eq!(strip_name_tags("Alice [tag"), "Alice [tag");
        // A name made only of a group keeps the text, so nothing is lost.
        assert_eq!(strip_name_tags("[tag]"), "[tag]");
    }

    #[test]
    fn program_names_are_not_person_names() {
        assert!(is_program_name("Sable Client", "@sable/electron"));
        assert!(is_program_name("Sable", "@sable/electron"));
        assert!(is_program_name("Vesktop", "vesktop"));
        assert!(!is_program_name(
            "Swarn (#general-chat, /Public)",
            "vesktop"
        ));
        assert!(is_program_name("Discord App", "discord"));
        assert!(!is_program_name("Genesis Frost", "@sable/electron"));
        assert!(!is_program_name("Luster Dawn", "@sable/electron"));
        // A summary equal to the app name is the program name too.
        assert!(is_program_name("Email", "Email"));
        assert!(is_program_name("", "anything"));
    }

    #[test]
    fn from_phrases_take_up_to_three_words_and_drop_trailing_punctuation() {
        assert_eq!(
            extract_from_phrase("New Voice from Alice").as_deref(),
            Some("Alice")
        );
        assert_eq!(
            extract_from_phrase("New message from Bob Smith").as_deref(),
            Some("Bob Smith")
        );
        assert_eq!(
            extract_from_phrase("Message from Alice!").as_deref(),
            Some("Alice")
        );

        assert_eq!(extract_from_phrase("no sender here"), None);
        assert_eq!(extract_from_phrase("from"), None);
        assert_eq!(extract_from_phrase("Message from   "), None);
        assert_eq!(extract_from_phrase("FROM Alice"), None);
    }
}
