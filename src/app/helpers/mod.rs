use super::*;

impl MoonBeautyApp {
    /// Resize the bar's layer surface and reserved exclusive zone after a
    /// settings reload changed the bar height. Other window kinds must not
    /// touch their own surface size here.
    pub(crate) fn bar_height_resize_cmd(&self, prev_height: u32) -> Command<Message> {
        if self.is_standalone || self.is_notif_surface {
            return Command::none();
        }
        let height = self.settings.bar_total_height();
        if height == prev_height {
            return Command::none();
        }
        let Some(id) = self.main_window_id else {
            return Command::none();
        };
        Command::batch(vec![
            Command::done(Message::ResizeNotifSurface(Some(id), 0, height)),
            Command::done(Message::SetExclusiveZone(Some(id), height as i32)),
        ])
    }
}

mod capsule;
mod notif;
pub(super) mod overlay;
mod tooltip;
mod tray;

/// Run a standalone-overlay copy to completion, then exit the process.
/// On runtime creation failure, logs a diagnostic and exits anyway so
/// the overlay still closes.
pub(crate) fn run_then_exit<F>(future: F) -> !
where
    F: std::future::Future<Output = ()>,
{
    match tokio::runtime::Runtime::new() {
        Ok(rt) => rt.block_on(future),
        Err(e) => eprintln!(
            "[standalone-copy] failed to create tokio runtime: {e} \
             (copy skipped, exiting anyway)"
        ),
    }
    std::process::exit(0)
}

/// Run `cmd`, then dispatch `late` once the new layer surface has been
/// mapped (~100 ms). Iced clears focus on map, so a focus request issued
/// during init would otherwise be lost.
fn after_layout(cmd: Command<Message>, late: Message) -> Command<Message> {
    Command::batch([
        cmd,
        Command::perform(
            async {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            },
            move |_| late.clone(),
        ),
    ])
}

/// Output that has the keyboard focus right now, falling back to the primary.
///
/// Transient overlays are created at open time, so this is resolved fresh
/// rather than from the bar's minute-old cache: a stale answer is what made
/// the launcher land on the bar's monitor on some opens and the focused one
/// on others.
pub(crate) fn focused_output_name() -> Option<String> {
    let outs = moonbeauty::libraries::compositor::list_outputs();
    outs.iter()
        .find(|o| o.focused)
        .or_else(|| outs.iter().find(|o| o.primary))
        .map(|o| o.name.clone())
}

/// Fixed layer-surface size for an overlay target.
///
/// Shared by in-process overlays and standalone `--overlay` children so a
/// target keeps the same size whichever path launched it.
pub fn overlay_surface_size_for(target: &OverlayTarget, settings: &ShellSettings) -> (u32, u32) {
    let (w, h) = match target {
        // The annotator and the lock screen are separate surfaces with their
        // own geometry, not launcher overlays.
        OverlayTarget::Annotator | OverlayTarget::Lockscreen => (1600.0, 1000.0),
        OverlayTarget::Dictionary => settings.get_window_size("dictionary", 0, 0),
        _ => settings.get_window_size(target.as_arg().as_ref(), 0, 0),
    };
    ((w.round() as u32).max(200), (h.round() as u32).max(200))
}
