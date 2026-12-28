use super::*;
use crate::libraries::backend::clock::local_now;
use time::macros::format_description;

pub(super) fn render<'a, Message: 'a>(
    theme: &ShellTheme,
) -> (Element<'a, Message>, CapsuleAction, Color) {
    let date_str = local_now()
        .format(&format_description!(
            "[weekday repr:short], [month repr:short] [day]"
        ))
        .unwrap_or_default();
    let elem = label::<Message>(vec![(date_str, theme.text)], theme.font_size_normal);
    (
        elem,
        CapsuleAction::OpenOverlay("calendar".into()),
        theme.border,
    )
}
