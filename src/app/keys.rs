use crate::app::Message;
use iced::keyboard::{key::Named, Key};
use moonbeauty::overlays::screenshot::annotator::Tool;
use moonbeauty::overlays::*;

pub fn focused_app_id() -> Option<String> {
    moonbeauty::libraries::compositor::focused_app_id()
}

pub fn notification_candidates(app_name: &str, desktop_entry: Option<&str>) -> Vec<String> {
    let lower = app_name.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && moonbeauty::libraries::process::is_safe_app_id(&s) && !out.contains(&s)
        {
            out.push(s);
        }
    };
    push(lower.clone());
    push(lower.replace(' ', "-"));
    push(lower.replace(' ', "_"));
    push(lower.replace(' ', ""));
    if let Some(de) = desktop_entry {
        push(de.trim_end_matches(".desktop").to_lowercase());
    }
    out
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
    for cand in &candidates {
        if moonbeauty::libraries::compositor::activate_app(cand) && is_app_focused(&candidates) {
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
    for cand in &candidates {
        let mut cmd = std::process::Command::new("gtk-launch");
        cmd.arg(cand);
        if let Some(tok) = activation_token.filter(|s| !s.is_empty()) {
            cmd.env("XDG_ACTIVATION_TOKEN", tok);
        }
        if cmd.status().map(|s| s.success()).unwrap_or(false) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::notification_candidates;

    #[test]
    fn candidates_keep_priority_order_and_skip_duplicates() {
        assert_eq!(
            notification_candidates("Mozilla Firefox", Some("firefox.desktop")),
            vec![
                "mozilla-firefox",
                "mozilla_firefox",
                "mozillafirefox",
                "firefox"
            ]
        );
        assert_eq!(notification_candidates("Vesktop", None), vec!["vesktop"]);
    }
}

/// Cached `MBS_LOCK_DEBUG` flag, so a key press does not read the environment.
fn lock_debug_enabled() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var_os("MBS_LOCK_DEBUG").is_some())
}

pub fn handle_lock_keypress(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    if status == iced::event::Status::Captured {
        return None;
    }
    let debug = lock_debug_enabled();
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

    if key == Key::Named(Named::Escape) {
        return Some(Message::Email(EmailMessage::Dismiss));
    }
    if key == Key::Named(Named::Enter) && (modifiers.control() || modifiers.alt()) {
        return Some(Message::Email(EmailMessage::SendMail));
    }
    let lower = match &key {
        Key::Character(c) => Some(c.to_lowercase()),
        _ => None,
    };
    if modifiers.control() {
        if let Some(c) = &lower {
            match c.as_str() {
                "s" => return Some(Message::Email(EmailMessage::SendMail)),
                "o" => return Some(Message::Email(EmailMessage::AddAttachment)),
                "f" => return Some(Message::Email(EmailMessage::OpenSearch)),
                _ => {}
            }
        }
    }
    if key == Key::Named(Named::Tab) {
        return Some(Message::ComposeTabPressed(modifiers.shift()));
    }
    if modifiers.alt() || modifiers.control() {
        match key {
            Key::Named(Named::ArrowUp) => {
                return Some(Message::Email(EmailMessage::SelectFolderPrev))
            }
            Key::Named(Named::ArrowDown) => {
                return Some(Message::Email(EmailMessage::SelectFolderNext))
            }
            _ => {}
        }
    }
    if modifiers.control() {
        if let Some(c) = &lower {
            match c.as_str() {
                "n" | "j" => return Some(Message::Email(EmailMessage::SelectMailNext)),
                "p" | "k" => return Some(Message::Email(EmailMessage::SelectMailPrev)),
                _ => {}
            }
        }
    }
    if matches!(key, Key::Character(_))
        && status == iced::event::Status::Captured
        && !modifiers.control()
    {
        return None;
    }
    match key {
        Key::Named(Named::ArrowUp) => Some(Message::Email(EmailMessage::SelectMailPrev)),
        Key::Named(Named::ArrowDown) => Some(Message::Email(EmailMessage::SelectMailNext)),
        Key::Named(Named::Enter) => Some(Message::Email(EmailMessage::OpenSelected)),
        Key::Named(Named::Delete) => Some(Message::Email(EmailMessage::DeleteSelected)),
        Key::Character(c) if c == "n" && !modifiers.control() => {
            Some(Message::Email(EmailMessage::OpenComposer))
        }
        Key::Character(c) if c == "s" && !modifiers.control() => {
            Some(Message::Email(EmailMessage::ToggleStar))
        }
        Key::Character(c) if c == "d" && !modifiers.control() => {
            Some(Message::Email(EmailMessage::DeleteSelected))
        }
        Key::Character(c) if c == "c" && !modifiers.control() => {
            Some(Message::Email(EmailMessage::SaveContact))
        }
        _ => None,
    }
}

pub fn handle_annotator_text_input(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
        modified_key,
        text,
        modifiers,
        ..
    }) = event
    else {
        return None;
    };

    if matches!(modified_key, Key::Named(Named::Escape)) {
        return Some(Message::Annotator(AnnotatorMessage::CancelText));
    }
    if modifiers.control() {
        if let Key::Character(c) = &modified_key {
            if c.eq_ignore_ascii_case("v") {
                return Some(Message::Annotator(AnnotatorMessage::PasteRequested));
            }
        }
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
            Named::Backspace => {
                return Some(Message::Annotator(AnnotatorMessage::BackspacePressed))
            }
            _ => {}
        }
    }
    if let Some(t) = text {
        if !t.is_empty() && !t.chars().any(|c| c.is_control()) {
            return Some(Message::Annotator(AnnotatorMessage::CharacterInput(
                t.to_string(),
            )));
        }
    }
    if let Key::Character(c) = modified_key {
        if !c.is_empty() {
            return Some(Message::Annotator(AnnotatorMessage::CharacterInput(
                c.to_string(),
            )));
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

pub fn handle_escape_keypress(
    event: iced::Event,
    _: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    matches!(key_pressed(event)?.0, Key::Named(Named::Escape))
        .then_some(Message::DismissActiveOverlay)
}

pub fn handle_annotator_keypress(
    event: iced::Event,
    _: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    match key_pressed(event)?.0 {
        Key::Named(Named::Enter) => Some(Message::Annotator(AnnotatorMessage::Save)),
        Key::Character(c) => match c.as_str() {
            "r" | "R" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Rect))),
            "o" | "O" | "c" | "C" => {
                Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Ellipse)))
            }
            "a" | "A" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Arrow))),
            "p" | "P" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Pen))),
            "t" | "T" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Text))),
            "n" | "N" => Some(Message::Annotator(AnnotatorMessage::SetTool(Tool::Counter))),
            "s" | "S" => Some(Message::Annotator(AnnotatorMessage::SetTool(
                Tool::SelectText,
            ))),
            _ => None,
        },
        _ => None,
    }
}

macro_rules! key_handler {
    ($name:ident, $wrap:path, { $($pat:pat => $act:expr),+ $(,)? }) => {
        pub fn $name(
            event: iced::Event,
            _: iced::event::Status,
            _: iced::window::Id,
        ) -> Option<Message> {
            match key_pressed(event)?.0 {
                $( $pat => Some($wrap($act)), )+
                _ => None,
            }
        }
    };
}

pub fn handle_clipboard_keypress(
    event: iced::Event,
    _: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    let (key, modifiers) = key_pressed(event)?;
    match key {
        Key::Named(Named::Tab) => Some(Message::Clipboard(ClipboardMessage::CycleTab(
            modifiers.shift(),
        ))),
        Key::Named(Named::ArrowUp) => Some(Message::Clipboard(ClipboardMessage::SelectPrev)),
        Key::Named(Named::ArrowDown) => Some(Message::Clipboard(ClipboardMessage::SelectNext)),
        Key::Named(Named::Enter) => Some(Message::Clipboard(ClipboardMessage::Confirm)),
        Key::Named(Named::Delete) => Some(Message::Clipboard(ClipboardMessage::DeleteSelected)),
        _ => None,
    }
}

key_handler!(handle_power_keypress, Message::Power, {
    Key::Named(Named::ArrowLeft | Named::ArrowUp) => PowerMessage::MovePrev,
    Key::Named(Named::ArrowRight | Named::ArrowDown) => PowerMessage::MoveNext,
    Key::Named(Named::Enter) => PowerMessage::Activate,
});

key_handler!(handle_todo_keypress, Message::Todo, {
    Key::Named(Named::ArrowLeft) => TodoMessage::CategoryPrev,
    Key::Named(Named::ArrowRight) => TodoMessage::CategoryNext,
    Key::Named(Named::ArrowUp) => TodoMessage::TaskSelectPrev,
    Key::Named(Named::ArrowDown) => TodoMessage::TaskSelectNext,
    Key::Named(Named::Delete) => TodoMessage::DeleteSelected,
});

pub fn handle_reminders_keypress(
    event: iced::Event,
    _: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    let (key, modifiers) = key_pressed(event)?;
    match key {
        Key::Named(Named::Tab) if modifiers.shift() => {
            Some(Message::Reminders(ReminderMessage::FocusPrevField))
        }
        Key::Named(Named::Tab) => Some(Message::Reminders(ReminderMessage::FocusNextField)),
        Key::Named(Named::ArrowUp) => Some(Message::Reminders(ReminderMessage::ScrollUp)),
        Key::Named(Named::ArrowDown) => Some(Message::Reminders(ReminderMessage::ScrollDown)),
        Key::Named(Named::Delete) => Some(Message::Reminders(ReminderMessage::DeleteSelected)),
        Key::Named(Named::Home) => Some(Message::Reminders(ReminderMessage::SelectFirst)),
        Key::Named(Named::End) => Some(Message::Reminders(ReminderMessage::SelectLast)),
        Key::Character(c) if modifiers.control() && c.eq_ignore_ascii_case("s") => {
            Some(Message::Reminders(ReminderMessage::ToggleSoundSelected))
        }
        _ => None,
    }
}

pub fn handle_rng_keypress(
    event: iced::Event,
    _: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    let (key, modifiers) = key_pressed(event)?;
    moonbeauty::overlays::rng::resolve_rng_key(&key, modifiers).map(Message::Rng)
}

key_handler!(handle_notes_keypress, Message::Notes, {
    Key::Named(Named::ArrowDown) => NotesMessage::SelectNext,
    Key::Named(Named::ArrowUp) => NotesMessage::SelectPrev,
    Key::Named(Named::Delete) => NotesMessage::DeleteSelected,
});

key_handler!(handle_unicode_keypress, Message::Unicode, {
    Key::Named(Named::ArrowLeft) => UnicodeMessage::SelectPrev,
    Key::Named(Named::ArrowRight) => UnicodeMessage::SelectNext,
    Key::Named(Named::ArrowUp) => UnicodeMessage::SelectPrevRow,
    Key::Named(Named::ArrowDown) => UnicodeMessage::SelectNextRow,
    Key::Named(Named::Enter) => UnicodeMessage::CopySelected,
});

key_handler!(handle_history_keypress, Message::Notif, {
    Key::Named(Named::ArrowUp) => NotifMessage::HistorySelectPrev,
    Key::Named(Named::ArrowDown) => NotifMessage::HistorySelectNext,
    Key::Named(Named::Enter) => NotifMessage::HistoryActivateSelected,
    Key::Named(Named::Delete) => NotifMessage::HistoryDeleteSelected,
});

key_handler!(handle_launcher_keypress, Message::Launcher, {
    Key::Named(Named::ArrowUp) => LauncherMessage::SelectUp,
    Key::Named(Named::ArrowDown) => LauncherMessage::SelectDown,
    Key::Named(Named::ArrowRight) => LauncherMessage::SelectNext,
    Key::Named(Named::ArrowLeft) => LauncherMessage::SelectPrev,
    Key::Named(Named::Enter) => LauncherMessage::EnterPressed,
});

key_handler!(handle_custom_overlay_keypress, Message::CustomOverlay, {
    Key::Named(Named::ArrowDown) => CustomOverlayMessage::SelectNext,
    Key::Named(Named::ArrowUp) => CustomOverlayMessage::SelectPrev,
    Key::Named(Named::Enter) => CustomOverlayMessage::ActivateSelected,
});

/// Keys for the weather dropdown's address box.
///
/// The dropdown is its own layer surface, and its text field does not always
/// hold the keyboard: the bar's window can see the press instead. Passing the
/// typing on to the field keeps it working either way — `status` says when the
/// field already took the key, and then nothing is typed twice.
pub fn handle_weather_address_keypress(
    event: iced::Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    use moonbeauty::bar::weather::tooltip::Message as Tip;
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
        modified_key,
        text,
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    // Escape is the global dismiss, and a key the field took is already in.
    let field_took_it = status == iced::event::Status::Captured;
    match modified_key {
        // A focused field sends its own submit; a second one would run the
        // same lookup twice.
        Key::Named(Named::Enter) if !field_took_it => {
            Some(Message::InBarWeatherTip(Tip::AddressSubmit))
        }
        Key::Named(Named::Backspace) if !field_took_it => {
            Some(Message::InBarWeatherTip(Tip::AddressBackspace))
        }
        Key::Named(Named::ArrowDown) => Some(Message::InBarWeatherTip(Tip::SelectSuggestionNext)),
        Key::Named(Named::ArrowUp) => Some(Message::InBarWeatherTip(Tip::SelectSuggestionPrev)),
        Key::Named(_) => None,
        Key::Character(_) if field_took_it => None,
        _ => {
            let typed = text.filter(|t| !t.is_empty() && !t.chars().any(|c| c.is_control()))?;
            Some(Message::InBarWeatherTip(Tip::AddressTyped(
                typed.to_string(),
            )))
        }
    }
}

pub fn handle_in_bar_music_keypress(
    event: iced::Event,
    _: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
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
