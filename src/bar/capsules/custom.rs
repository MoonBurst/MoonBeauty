use super::{label, CapsuleAction};
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::settings::{CustomModuleDef, ReadoutSeverity};
use crate::libraries::config::theme::ShellTheme;
use iced::{Color, Element};

pub(super) fn render<'a, Message: 'a>(
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let col = theme.text;
    let elem = label::<Message>(vec![("Custom".to_string(), col)], theme.font_size_normal);
    (elem, CapsuleAction::OpenOverlay("custom".into()), col)
}

pub(super) fn render_user<'a, Message: 'a>(
    def: &CustomModuleDef,
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let status = telemetry.custom_modules.get(&def.id);
    let txt = status
        .map(|s| s.bar_text.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(def.name.as_str())
        .to_string();
    let (fg, border) = match status
        .map(|s| s.severity)
        .unwrap_or(ReadoutSeverity::Normal)
    {
        ReadoutSeverity::Danger => (theme.danger, theme.danger),
        ReadoutSeverity::Warning => (theme.warning, theme.warning),
        ReadoutSeverity::Success => (theme.success, theme.border),
        ReadoutSeverity::Normal => (theme.text, theme.border),
    };
    let elem = label::<Message>(vec![(txt, fg)], theme.font_size_normal);
    (elem, CapsuleAction::OpenOverlay(def.id.clone()), border)
}

pub(super) fn fallback<'a, Message: 'a>(
    id: &str,
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let elem = label::<Message>(
        vec![(id.to_uppercase(), theme.text)],
        theme.font_size_normal,
    );
    (
        elem,
        CapsuleAction::OpenOverlay(id.to_string()),
        theme.border,
    )
}
