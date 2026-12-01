use super::{label, CapsuleAction};
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::settings::{BarDisplay, ReadoutSeverity};
use crate::libraries::config::theme::ShellTheme;
use iced::{Color, Element};

fn cap_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", head)
    }
}

fn severity_rank(sev: ReadoutSeverity) -> u8 {
    match sev {
        ReadoutSeverity::Danger => 0,
        ReadoutSeverity::Warning => 1,
        ReadoutSeverity::Success => 2,
        ReadoutSeverity::Normal => 3,
    }
}

pub(super) fn render<'a, Message: 'a>(
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let failing_always = telemetry
        .unified_items
        .iter()
        .find(|i| i.bar_display == BarDisplay::Always && !i.is_ok);
    let active_msg = telemetry
        .unified_items
        .iter()
        .find(|i| i.bar_display != BarDisplay::Off && i.is_ok && !i.message.is_empty());
    let event_readout = telemetry
        .unified_items
        .iter()
        .filter(|i| i.bar_display != BarDisplay::Off)
        .filter_map(|i| i.bar_readout.as_ref().map(|(txt, sev)| (txt, *sev)))
        .min_by_key(|(_, sev)| severity_rank(*sev));

    let (txt, col) = if let Some((readout_txt, sev)) = event_readout {
        let col = match sev {
            ReadoutSeverity::Danger => theme.danger,
            ReadoutSeverity::Warning => theme.warning,
            ReadoutSeverity::Success => theme.success,
            ReadoutSeverity::Normal => theme.text,
        };
        (cap_chars(readout_txt, 28), col)
    } else if telemetry.podman.is_rate_limited {
        ("Miner: Limited!".to_string(), theme.warning)
    } else if telemetry.borg.is_failed {
        ("Borg: Failed".to_string(), theme.danger)
    } else if telemetry.borg.is_active && !telemetry.borg.state_label.is_empty() {
        (telemetry.borg.state_label.clone(), theme.success)
    } else if let Some(item) = failing_always {
        let s = if item.message.is_empty() {
            format!("{}: Fail", item.name)
        } else {
            format!("{}: {}", item.name, item.message)
        };
        (cap_chars(&s, 28), theme.danger)
    } else if let Some(item) = active_msg {
        let s = format!("{}: {}", item.name, item.message);
        (cap_chars(&s, 28), theme.success)
    } else if let Some(w) = telemetry
        .podman
        .watchers
        .iter()
        .find(|w| w.is_running && !w.streamer.is_empty())
    {
        (format!("📺 {}", w.streamer), theme.success)
    } else if !telemetry.podman.summary_label.is_empty() {
        (telemetry.podman.summary_label.clone(), theme.success)
    } else {
        ("Sys OK".to_string(), theme.success)
    };
    let border = if col == theme.danger || col == theme.warning {
        col
    } else {
        theme.border
    };
    let elem = label::<Message>(&[(txt, col)], theme.font_size_normal);
    (elem, CapsuleAction::OpenOverlay("unified".into()), border)
}
