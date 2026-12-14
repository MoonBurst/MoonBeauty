//! Small helpers shared across the backend and the overlays.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current wall-clock time as whole seconds since the Unix epoch.
pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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

/// Case-insensitive substring test. `needle` must already be lowercase, and an
/// empty needle matches everything.
///
/// ASCII text is compared in place: the search runs on every keystroke over
/// rows of text, and a lowercased copy of each row was most of the work. Text
/// outside ASCII falls back to a lowercase copy, so `Ärger` still matches
/// `ärger`.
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
        haystack.to_lowercase().contains(needle)
    }
}

/// serde default for switches that are on unless configured off.
pub fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::contains_ignore_case;

    #[test]
    fn case_insensitive_match_covers_ascii_unicode_and_edge_cases() {
        assert!(contains_ignore_case("Steam Receipt", "steam"));
        assert!(contains_ignore_case("Ärger im Büro", "ärger"));
        assert!(!contains_ignore_case("Steam", "stema"));
        assert!(!contains_ignore_case("abc", "abcd"));
        assert!(contains_ignore_case("anything", ""));
    }
}
