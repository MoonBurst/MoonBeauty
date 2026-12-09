//! State of the one in-process overlay surface.
//!
//! The bar shows at most one overlay at a time, but the target and the
//! layer-shell window that draws it have different lifetimes: a standalone
//! child has a target and no window, and a window outlives `close` until the
//! compositor reports it gone. Tracking both here keeps those transitions in
//! one place instead of three independent fields on the app.

use crate::libraries::ipc::OverlayTarget;
use iced::window::Id;

/// What the overlay surface is showing, and any window still closing.
///
/// `target` names what should be drawn; `window` is the layer-shell window
/// that draws it. A standalone child runs with a `target` but no `window`,
/// which is why the two are tracked separately rather than as one Option.
/// `closing` remembers a window that was asked to close so its late
/// `WindowClosed` event is recognised instead of being re-dispatched.
#[derive(Debug, Default)]
pub struct OverlaySurface {
    target: Option<OverlayTarget>,
    window: Option<Id>,
    closing: Option<Id>,
}

impl OverlaySurface {
    /// A standalone child's target: it never owns a layer window here.
    pub fn standalone(target: OverlayTarget) -> Self {
        Self {
            target: Some(target),
            ..Self::default()
        }
    }

    pub fn target(&self) -> Option<&OverlayTarget> {
        self.target.as_ref()
    }

    pub fn window(&self) -> Option<Id> {
        self.window
    }

    /// An overlay a toggle should close: a target with a surface of its own.
    pub fn is_open_as(&self, target: &OverlayTarget) -> bool {
        self.target.as_ref() == Some(target) && self.window.is_some()
    }

    pub fn is_window(&self, id: Id) -> bool {
        self.window == Some(id)
    }

    pub fn is_closing(&self, id: Id) -> bool {
        self.closing == Some(id)
    }

    pub fn set_target(&mut self, target: OverlayTarget) {
        self.target = Some(target);
    }

    /// Adopt the window created for the target set by [`Self::set_target`].
    pub fn attach(&mut self, id: Id) {
        self.window = Some(id);
    }

    /// Stop showing the overlay. Its window, if any, stays referenced by
    /// `closing` until the compositor reports it gone.
    pub fn begin_close(&mut self) -> Option<Id> {
        self.target = None;
        let closing = self.window.take();
        self.closing = closing;
        closing
    }

    /// Handle `WindowClosed`, clearing the closing marker for `id`.
    ///
    /// Returns true only when `id` was the *attached* window, in which case
    /// the caller must also drop the overlay program. A window that was
    /// already closed returns false: the program was dropped at
    /// [`Self::begin_close`], and by now the app may be showing a new overlay
    /// in a new window, which must not be disturbed.
    pub fn closed(&mut self, id: Id) -> bool {
        if self.closing == Some(id) {
            self.closing = None;
        }

        if self.window == Some(id) {
            self.window = None;
            self.target = None;
            return true;
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_close_reopen_cycle() {
        let mut surface = OverlaySurface::default();
        let window = Id::unique();

        assert!(surface.target().is_none());
        assert!(!surface.is_open_as(&OverlayTarget::Calendar));

        surface.set_target(OverlayTarget::Calendar);
        // The target alone is not enough to close: the window must exist.
        assert!(!surface.is_open_as(&OverlayTarget::Calendar));

        surface.attach(window);
        assert!(surface.is_open_as(&OverlayTarget::Calendar));
        assert!(!surface.is_open_as(&OverlayTarget::Notes));
        assert!(surface.is_window(window));

        assert_eq!(surface.begin_close(), Some(window));
        assert!(surface.target().is_none());
        assert!(surface.window().is_none());
        assert!(surface.is_closing(window));
        assert!(!surface.is_open_as(&OverlayTarget::Calendar));

        // The program is dropped by `begin_close`; the late event only clears
        // the marker and must not claim the surface again.
        assert!(!surface.closed(window));
        assert!(!surface.is_closing(window));
        assert!(!surface.is_window(window));
    }

    #[test]
    fn standalone_has_a_target_but_no_window() {
        let surface = OverlaySurface::standalone(OverlayTarget::Notes);

        assert_eq!(surface.target(), Some(&OverlayTarget::Notes));
        assert!(surface.window().is_none());
        // A toggle in the parent must open, not close, a child's target.
        assert!(!surface.is_open_as(&OverlayTarget::Notes));
    }

    #[test]
    fn other_windows_do_not_disturb_the_surface() {
        let mut surface = OverlaySurface::default();
        let own = Id::unique();
        let notif = Id::unique();

        surface.set_target(OverlayTarget::Calendar);
        surface.attach(own);

        assert!(!surface.closed(notif));
        assert!(surface.is_window(own));
        assert_eq!(surface.target(), Some(&OverlayTarget::Calendar));

        // The attached window is the one that reports ownership.
        assert!(surface.closed(own));
        assert!(surface.target().is_none());
    }

    #[test]
    fn late_close_of_the_old_window_keeps_the_new_surface() {
        let mut surface = OverlaySurface::default();
        let old = Id::unique();
        let new = Id::unique();

        surface.set_target(OverlayTarget::Calendar);
        surface.attach(old);
        assert_eq!(surface.begin_close(), Some(old));

        // Reopened before the compositor reported the first window gone.
        surface.set_target(OverlayTarget::Notes);
        surface.attach(new);

        assert!(!surface.closed(old));
        assert!(!surface.is_closing(old));
        assert!(surface.is_window(new));
        assert_eq!(surface.target(), Some(&OverlayTarget::Notes));

        assert!(surface.closed(new));
    }

    #[test]
    fn closing_without_a_window_reports_none() {
        let mut surface = OverlaySurface::standalone(OverlayTarget::Notes);

        assert_eq!(surface.begin_close(), None);
        assert!(surface.target().is_none());
        assert!(surface.window().is_none());
        assert!(!surface.closed(Id::unique()));
    }
}
