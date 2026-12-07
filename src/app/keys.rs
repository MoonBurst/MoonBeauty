use crate::app::Message;
use moonbeauty::overlays::screenshot::annotator::Tool;
use moonbeauty::overlays::*;

pub fn focused_app_id() -> Option<String> {
    let out = std::process::Command::new("swaymsg")
        .args(["-t", "get_tree", "-r"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    fn walk(node: &serde_json::Value) -> Option<String> {
        if node.get("focused").and_then(|f| f.as_bool()) == Some(true) {
            if let Some(app_id) = node.get("app_id").and_then(|a| a.as_str()) {
                if !app_id.is_empty() {
                    return Some(app_id.to_string());
                }
            }
        }
        for key in ["nodes", "floating_nodes"] {
            if let Some(nodes) = node.get(key).and_then(|n| n.as_array()) {
                for child in nodes {
                    if let Some(r) = walk(child) {
                        return Some(r);
                    }
                }
            }
        }
        None
    }
    walk(&v)
}

pub fn notification_candidates(app_name: &str, desktop_entry: Option<&str>) -> Vec<String> {
    use std::collections::HashSet;
    let lower = app_name.to_lowercase();
    let mut cand_set: HashSet<String> = HashSet::new();
    cand_set.insert(lower.clone());
    cand_set.insert(lower.replace(' ', "-"));
    cand_set.insert(lower.replace(' ', "_"));
    cand_set.insert(lower.replace(' ', ""));
    if let Some(de) = desktop_entry {
        let de_clean = de.trim_end_matches(".desktop").to_lowercase();
        cand_set.insert(de_clean);
    }
    cand_set
        .into_iter()
        .filter(|s| !s.is_empty() && moonbeauty::libraries::process::is_safe_app_id(s))
        .collect()
}

pub fn is_app_focused(candidates: &[String]) -> bool {
    let Some(focused) = focused_app_id() else {
        return false;
    };
    candidates.iter().any(|c| focused.eq_ignore_ascii_case(c))
}

pub fn focus_notification_app(
    app_name: &str,
    desktop_entry: Option<&str>,
    activation_token: Option<&str>,
) -> bool {
    let candidates = notification_candidates(app_name, desktop_entry);
    if is_app_focused(&candidates) {
        return true;
    }
    if std::env::var("SWAYSOCK").is_ok() {
        for cand in &candidates {
            let _ = std::process::Command::new("swaymsg")
                .args(["-t", "command", &format!("[app_id=\"{}\"] focus", cand)])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
        if is_app_focused(&candidates) {
            return true;
        }
    }
    if let Some(de) = desktop_entry {
        let de_clean = de.trim_end_matches(".desktop");
        if moonbeauty::libraries::process::is_safe_app_id(de_clean) {
            let mut cmd = std::process::Command::new("gtk-launch");
            cmd.arg(de_clean);
            if let Some(tok) = activation_token.filter(|s| !s.is_empty()) {
                cmd.env("XDG_ACTIVATION_TOKEN", tok);
            }
            let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
            if ok {
                return true;
            }
        }
    }
    if let Some(first) = candidates.first() {
        let mut cmd = std::process::Command::new("gtk-launch");
        cmd.arg(first);
        if let Some(tok) = activation_token.filter(|s| !s.is_empty()) {
            cmd.env("XDG_ACTIVATION_TOKEN", tok);
        }
        let _ = cmd.status();
    }
    false
}

pub fn handle_lock_keypress(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    if status == iced::event::Status::Captured {
        return None;
    }
    let debug = std::env::var_os("MBS_LOCK_DEBUG").is_some();
    moonbeauty::overlays::lockscreen::resolve_lock_key(event).map(|k| {
        if debug {
            eprintln!("[lock-key] resolved: {:?}", k);
        }
        Message::Lock(LockMessage::KeyPress(k))
    })
}

pub fn handle_email_keypress(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) = event
    else {
        return None;
    };
    use iced::keyboard::{key::Named, Key};

    if key == Key::Named(Named::Escape) {
        return Some(Message::Email(EmailMessage::Dismiss));
    }
    if key == Key::Named(Named::Enter) && (modifiers.control() || modifiers.alt()) {
        return Some(Message::Email(EmailMessage::SendMail));
    }
    if let Key::Character(c) = &key {
        if modifiers.control() && c.to_lowercase() == "s" {
            return Some(Message::Email(EmailMessage::SendMail));
        }
        if modifiers.control() && c.to_lowercase() == "o" {
            return Some(Message::Email(EmailMessage::AddAttachment));
        }
        if modifiers.control() && c.to_lowercase() == "f" {
            return Some(Message::Email(EmailMessage::OpenSearch));
        }
    }
    if key == Key::Named(Named::Tab) {
        return Some(Message::ComposeTabPressed(modifiers.shift()));
    }
    if modifiers.alt() || modifiers.control() {
        match key {
            Key::Named(Named::ArrowUp) => return Some(Message::Email(EmailMessage::SelectFolderPrev)),
            Key::Named(Named::ArrowDown) => return Some(Message::Email(EmailMessage::SelectFolderNext)),
            _ => {}
        }
    }
    if modifiers.control() {
        if let Key::Character(c) = &key {
            match c.to_lowercase().as_str() {
                "n" | "j" => return Some(Message::Email(EmailMessage::SelectMailNext)),
                "p" | "k" => return Some(Message::Email(EmailMessage::SelectMailPrev)),
                _ => {}
            }
        }
    }
    if matches!(key, Key::Character(_)) && status == iced::event::Status::Captured && !modifiers.control() {
        return None;
    }
    match key {
        Key::Named(Named::ArrowUp) => Some(Message::Email(EmailMessage::SelectMailPrev)),
        Key::Named(Named::ArrowDown) => Some(Message::Email(EmailMessage::SelectMailNext)),
        Key::Named(Named::Enter) => Some(Message::Email(EmailMessage::OpenSelected)),
        Key::Named(Named::Delete) => Some(Message::Email(EmailMessage::DeleteSelected)),
        Key::Character(c) if c == "n" && !modifiers.control() => Some(Message::Email(EmailMessage::OpenComposer)),
        Key::Character(c) if c == "s" && !modifiers.control() => Some(Message::Email(EmailMessage::ToggleStar)),
        Key::Character(c) if c == "d" && !modifiers.control() => Some(Message::Email(EmailMessage::DeleteSelected)),
        Key::Character(c) if c == "c" && !modifiers.control() => Some(Message::Email(EmailMessage::SaveContact)),
        _ => None,
    }
}

pub fn handle_annotator_text_input(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { modified_key, text, modifiers, .. }) = event
    else {
        return None;
    };
    use iced::keyboard::{key::Named, Key};

    if matches!(modified_key, Key::Named(Named::Escape)) {
        return Some(Message::Annotator(AnnotatorMessage::CancelText));
    }
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    if status == iced::event::Status::Captured {
        return None;
    }
    if let Key::Named(named) = &modified_key {
        match named {
            Named::Enter => return Some(Message::Annotator(AnnotatorMessage::NewLinePressed)),
            Named::Backspace => return Some(Message::Annotator(AnnotatorMessage::BackspacePressed)),
            _ => {}
        }
    }
    if let Some(t) = text {
        if !t.is_empty() && !t.chars().any(|c| c.is_control()) {
            return Some(Message::Annotator(AnnotatorMessage::CharacterInput(t.to_string())));
        }
    }
    if let Key::Character(c) = modified_key {
        if !c.is_empty() {
            return Some(Message::Annotator(AnnotatorMessage::CharacterInput(c.to_string())));
        }
    }
    None
}

fn key_pressed(event: iced::Event) -> Option<(iced::keyboard::Key, iced::keyboard::Modifiers)> {
    match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            Some((key, modifiers))
        }
        _ => None,
    }
}

pub fn handle_escape_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    matches!(key_pressed(event)?.0, Key::Named(Named::Escape)).then_some(Message::DismissActiveOverlay)
}

pub fn handle_annotator_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::Enter) => Some(Message::Annotator(AnnotatorMessage::Save)),
        Key::Character(c) => match c.as_str() {
            "r" | "R" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Rect))),
            "o" | "O" | "c" | "C" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Ellipse))),
            "a" | "A" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Arrow))),
            "p" | "P" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Pen))),
            "t" | "T" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Text))),
            "n" | "N" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Counter))),
            _ => None,
        },
        _ => None,
    }
}

pub fn handle_clipboard_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowUp) => Some(Message::Clipboard(ClipboardMessage::SelectPrev)),
        Key::Named(Named::ArrowDown) => Some(Message::Clipboard(ClipboardMessage::SelectNext)),
        Key::Named(Named::Enter) => Some(Message::Clipboard(ClipboardMessage::CopySelected)),
        Key::Named(Named::Delete | Named::Backspace) => Some(Message::Clipboard(ClipboardMessage::DeleteSelected)),
        _ => None,
    }
}

pub fn handle_todo_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowLeft) => Some(Message::Todo(TodoMessage::CategoryPrev)),
        Key::Named(Named::ArrowRight) => Some(Message::Todo(TodoMessage::CategoryNext)),
        Key::Named(Named::ArrowUp) => Some(Message::Todo(TodoMessage::TaskSelectPrev)),
        Key::Named(Named::ArrowDown) => Some(Message::Todo(TodoMessage::TaskSelectNext)),
        Key::Named(Named::Delete) => Some(Message::Todo(TodoMessage::DeleteSelected)),
        _ => None,
    }
}

pub fn handle_reminders_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    let (key, modifiers) = key_pressed(event)?;
    match key {
        Key::Named(Named::Tab) if modifiers.shift() => Some(Message::Reminders(ReminderMessage::FocusPrevField)),
        Key::Named(Named::Tab) => Some(Message::Reminders(ReminderMessage::FocusNextField)),
        Key::Named(Named::ArrowUp) => Some(Message::Reminders(ReminderMessage::ScrollUp)),
        Key::Named(Named::ArrowDown) => Some(Message::Reminders(ReminderMessage::ScrollDown)),
        Key::Named(Named::Delete) => Some(Message::Reminders(ReminderMessage::DeleteSelected)),
        Key::Named(Named::Home) => Some(Message::Reminders(ReminderMessage::SelectFirst)),
        Key::Named(Named::End) => Some(Message::Reminders(ReminderMessage::SelectLast)),
        Key::Character(c) if modifiers.control() && c.to_lowercase() == "s" => {
            Some(Message::Reminders(ReminderMessage::ToggleSoundSelected))
        }
        _ => None,
    }
}

pub fn handle_rng_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    let (key, modifiers) = key_pressed(event)?;
    moonbeauty::overlays::rng::resolve_rng_key(&key, modifiers).map(Message::Rng)
}

pub fn handle_notes_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowDown) => Some(Message::Notes(NotesMessage::SelectNext)),
        Key::Named(Named::ArrowUp) => Some(Message::Notes(NotesMessage::SelectPrev)),
        Key::Named(Named::Delete) => Some(Message::Notes(NotesMessage::DeleteSelected)),
        _ => None,
    }
}

pub fn handle_unicode_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowLeft) => Some(Message::Unicode(UnicodeMessage::SelectPrev)),
        Key::Named(Named::ArrowRight) => Some(Message::Unicode(UnicodeMessage::SelectNext)),
        Key::Named(Named::ArrowUp) => Some(Message::Unicode(UnicodeMessage::SelectPrevRow)),
        Key::Named(Named::ArrowDown) => Some(Message::Unicode(UnicodeMessage::SelectNextRow)),
        Key::Named(Named::Enter) => Some(Message::Unicode(UnicodeMessage::CopySelected)),
        _ => None,
    }
}

pub fn handle_history_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowUp) => Some(Message::Notif(NotifMessage::HistorySelectPrev)),
        Key::Named(Named::ArrowDown) => Some(Message::Notif(NotifMessage::HistorySelectNext)),
        Key::Named(Named::Enter) => Some(Message::Notif(NotifMessage::HistoryActivateSelected)),
        Key::Named(Named::Delete) => Some(Message::Notif(NotifMessage::HistoryDeleteSelected)),
        _ => None,
    }
}

pub fn handle_launcher_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowUp) => Some(Message::Launcher(LauncherMessage::SelectUp)),
        Key::Named(Named::ArrowDown) => Some(Message::Launcher(LauncherMessage::SelectDown)),
        Key::Named(Named::ArrowRight) => Some(Message::Launcher(LauncherMessage::SelectNext)),
        Key::Named(Named::ArrowLeft) => Some(Message::Launcher(LauncherMessage::SelectPrev)),
        Key::Named(Named::Enter) => Some(Message::Launcher(LauncherMessage::EnterPressed)),
        _ => None,
    }
}

pub fn handle_custom_overlay_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowDown) => Some(Message::CustomOverlay(CustomOverlayMessage::SelectNext)),
        Key::Named(Named::ArrowUp) => Some(Message::CustomOverlay(CustomOverlayMessage::SelectPrev)),
        Key::Named(Named::Enter) => Some(Message::CustomOverlay(CustomOverlayMessage::ActivateSelected)),
        _ => None,
    }
}

pub fn handle_in_bar_music_keypress(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    use iced::keyboard::{key::Named, Key};
    match key_pressed(event)?.0 {
        Key::Named(Named::ArrowDown) => Some(Message::InBarInfoTip(
            moonbeauty::overlays::info_tooltip::Message::MusicSelectNext,
        )),
        Key::Named(Named::ArrowUp) => Some(Message::InBarInfoTip(
            moonbeauty::overlays::info_tooltip::Message::MusicSelectPrev,
        )),
        _ => None,
    }
}
