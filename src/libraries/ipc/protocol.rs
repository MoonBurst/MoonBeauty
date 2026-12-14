use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum OverlayTarget {
    Launcher,
    Calc,
    Calendar,
    Clipboard,
    Dictionary,
    Unicode,
    Notes,
    Pass,
    Power,
    Todo,
    Settings,
    Email,
    Reminders,
    Rng,
    Amogus,
    NotificationsHistory,
    Lockscreen,
    Annotator,
    Unified,
    Custom(String),
    CustomEditor,
}

impl OverlayTarget {
    pub fn as_arg(&self) -> std::borrow::Cow<'static, str> {
        use std::borrow::Cow;
        match self {
            Self::Launcher => Cow::Borrowed("launcher"),
            Self::Calc => Cow::Borrowed("calc"),
            Self::Calendar => Cow::Borrowed("calendar"),
            Self::Clipboard => Cow::Borrowed("clipboard"),
            Self::Dictionary => Cow::Borrowed("dict"),
            Self::Unicode => Cow::Borrowed("unicode"),
            Self::Notes => Cow::Borrowed("notes"),
            Self::Pass => Cow::Borrowed("pass"),
            Self::Power => Cow::Borrowed("power"),
            Self::Todo => Cow::Borrowed("todo"),
            Self::Settings => Cow::Borrowed("settings"),
            Self::Email => Cow::Borrowed("email"),
            Self::Reminders => Cow::Borrowed("reminders"),
            Self::Rng => Cow::Borrowed("rng"),
            Self::Amogus => Cow::Borrowed("amogus"),
            Self::NotificationsHistory => Cow::Borrowed("history"),
            Self::Lockscreen => Cow::Borrowed("lockscreen"),
            Self::Annotator => Cow::Borrowed("annotator"),
            Self::Unified => Cow::Borrowed("unified"),
            Self::Custom(id) => Cow::Owned(id.clone()),
            Self::CustomEditor => Cow::Borrowed("custom-editor"),
        }
    }

    /// The name the command line and the overlay argument use for this
    /// target. It is not `std::str::FromStr`: a bad name is an unknown
    /// target, not an error, and the callers test for `None`.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        let lower = s.trim().to_lowercase();
        if let Some(rest) = lower.strip_prefix("custom:") {
            if !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Some(Self::Custom(format!("custom:{}", rest)));
            }
            return None;
        }
        match lower.as_str() {
            "launcher" | "app" | "run" => Some(Self::Launcher),
            "calc" | "calculator" => Some(Self::Calc),
            "calendar" | "cal" | "events" | "birthdays" => Some(Self::Calendar),
            "clipboard" | "clip" => Some(Self::Clipboard),
            "dictionary" | "dict" | "def" => Some(Self::Dictionary),
            "unicode" => Some(Self::Unicode),
            "notes" | "note" => Some(Self::Notes),
            "pass" | "password" => Some(Self::Pass),
            "power" | "pwr" => Some(Self::Power),
            "todo" | "td" => Some(Self::Todo),
            "settings" | "cfg" => Some(Self::Settings),
            "email" | "mail" => Some(Self::Email),
            "reminders" | "remind" => Some(Self::Reminders),
            "rng" | "dice" | "roll" => Some(Self::Rng),
            "amogus" | "amongus" | "sus" => Some(Self::Amogus),
            "history" | "notif_history" => Some(Self::NotificationsHistory),
            "lockscreen" | "lock" => Some(Self::Lockscreen),
            "annotator" | "annotate" => Some(Self::Annotator),
            "unified" | "unified-editor" => Some(Self::Unified),
            "custom-editor" => Some(Self::CustomEditor),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcCommand {
    Toggle(OverlayTarget),
    Open(OverlayTarget, Option<String>),
    Close(OverlayTarget),
    DismissLatestNotif,
    ActivateLatestNotif,
    JumpToLatestNotif,
    ToggleHistory,
    ReloadSettings,
    TestNotification,
    MusicCycle,
    MusicNext,
    MusicPrevious,
    MusicPlayPause,
}

/// Names that `--toggle` and bare `--<overlay>` accept, in the order `--help`
/// lists them. `custom:<id>` is open-ended and appended by
/// [`toggle_target_lines`].
pub const TOGGLE_TARGETS: &[&str] = &[
    "launcher",
    "calendar",
    "clipboard",
    "notes",
    "todo",
    "calc",
    "history",
    "settings",
    "email",
    "reminders",
    "dict",
    "unicode",
    "pass",
    "power",
    "rng",
    "amogus",
    "lockscreen",
    "annotator",
    "unified",
    "custom-editor",
];

/// The overlay names, wrapped for a usage message. Every name here also has
/// aliases (`--cal`, `--mail`, …) that `OverlayTarget::from_str` accepts.
pub fn toggle_target_lines() -> String {
    const WIDTH: usize = 70;
    let mut out = String::new();
    let mut line = 0;
    for (index, name) in TOGGLE_TARGETS
        .iter()
        .copied()
        .chain(["custom:<id>"])
        .enumerate()
    {
        let separator = if index == 0 { "" } else { ", " };
        if index > 0 && line + separator.len() + name.len() > WIDTH {
            out.push_str(",\n  ");
            line = 2 + name.len();
        } else {
            out.push_str(separator);
            line += separator.len() + name.len();
        }
        out.push_str(name);
    }
    out
}

pub fn get_socket_path() -> PathBuf {
    // XDG_RUNTIME_DIR is user-owned 0700. Falling back to /tmp is unsafe:
    // any local user can race for the socket or read/write it.
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
        panic!("XDG_RUNTIME_DIR is not set; refusing to place IPC socket in shared /tmp");
    });
    PathBuf::from(runtime_dir).join("moonbeauty.sock")
}

pub async fn send_client_command(
    cmd: IpcCommand,
) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let path = get_socket_path();
    let mut stream = UnixStream::connect(path).await?;
    let encoded = serde_json::to_vec(&cmd)?;
    stream.write_all(&encoded).await?;
    stream.shutdown().await?;

    let mut response = String::new();
    stream.read_to_string(&mut response).await?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::{toggle_target_lines, OverlayTarget, TOGGLE_TARGETS};

    #[test]
    fn every_listed_target_parses_and_is_canonical() {
        for name in TOGGLE_TARGETS {
            let target =
                OverlayTarget::from_str(name).unwrap_or_else(|| panic!("{name} does not parse"));
            assert_eq!(
                target.as_arg(),
                *name,
                "{name} is an alias, not the canonical name"
            );
        }
    }

    #[test]
    fn custom_target_is_listed_but_not_a_keyword() {
        assert!(toggle_target_lines().ends_with("custom:<id>"));
        assert!(OverlayTarget::from_str("custom:<id>").is_none());
    }
}
