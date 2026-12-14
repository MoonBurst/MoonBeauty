use super::{label, CapsuleAction};
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::theme::ShellTheme;
use iced::{Color, Element};

/// Case-insensitive `contains` for an ASCII needle, without the lowercase copy
/// the bar used to allocate on every view.
fn status_has(status: &str, needle: &str) -> bool {
    status.len() >= needle.len()
        && status
            .as_bytes()
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

pub(super) fn render<'a, Message: 'a>(
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    if !telemetry.battery.has_battery {
        let elem = label::<Message>(
            vec![
                ("⚡ AC:".to_string(), theme.text),
                (" Online".to_string(), theme.success),
            ],
            theme.font_size_normal,
        );
        return (
            elem,
            CapsuleAction::OpenOverlay("power".into()),
            theme.border,
        );
    }
    let pct = telemetry.battery.percent;
    let status = telemetry.battery.status.as_str();
    let charging = status_has(status, "charging");
    let icon = if charging {
        "⚡ "
    } else if pct <= 20 {
        "🪫 "
    } else {
        "🔋 "
    };
    let val_col = if charging || status_has(status, "full") || status_has(status, "mains") {
        theme.success
    } else if pct <= 20 {
        theme.danger
    } else if pct <= 40 {
        theme.warning
    } else {
        theme.text
    };
    let elem = label::<Message>(
        vec![
            (format!("{}BAT:", icon), theme.text),
            (
                format!(" {}% ({:.1}W)", pct, telemetry.battery.power_w),
                val_col,
            ),
        ],
        theme.font_size_normal,
    );
    (elem, CapsuleAction::OpenOverlay("power".into()), val_col)
}
