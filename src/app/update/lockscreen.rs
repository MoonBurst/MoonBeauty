//! Lockscreen-related update handlers, extracted from `app/update.rs`.
//!
//! Covers:
//!   - `Message::Lock(msg)` — LockMessage dispatch (KeyPress, PollIpc)
//!   - `start_lockscreen_service` — trigger the systemd-managed
//!     lockscreen coordinator (moonbeauty-lockscreen.service)
//!
//! Crash recovery for the coordinator is handled by systemd
//! (Restart=on-failure + RestartSec=500ms on the unit), not by a
//! bar-side watchdog. Auth success exits the coordinator with code 0,
//! which Restart=on-failure correctly does NOT restart.

use super::*;

use moonbeauty::overlays::lockscreen::{LockMessage, LockscreenOverlay};

impl MoonBeautyApp {
    pub(crate) fn handle_lock(&mut self, msg: LockMessage) -> Command<Message> {
        match msg {
            LockMessage::KeyPress(key) => {
                self.lockscreen.forward_key(&key);
                Command::none()
            }
            LockMessage::PollIpc => {
                if let Some(LockMessage::AuthSuccess) = self.lockscreen.drain_ipc() {
                    crate::dbg_log!("[lock] coordinator signaled success — exiting");
                    std::process::exit(0);
                }
                Command::none()
            }
            LockMessage::Tick => {
                self.lockscreen.is_caps_lock = LockscreenOverlay::check_caps_lock();
                Command::none()
            }
            LockMessage::AuthSuccess => Command::none(),
        }
    }

    /// Start the systemd-managed lockscreen coordinator. Idempotent:
    /// `systemctl --user start` is a no-op when already active. Never
    /// stop from here — unlocking requires password auth handled by
    /// the coordinator. Signals are ignored and the unit keeps the lock
    /// windows as blockers, so a stop or kill does not unlock.
    ///
    /// Non-blocking: `.spawn()` forks systemctl without waiting for
    /// the unit to be up. The coordinator becomes visible within
    /// ~200-500ms; the UI does not stall in the meantime.
    pub(crate) fn start_lockscreen_service(&self) -> Command<Message> {
        crate::dbg_log!("[ipc] lockscreen: systemctl --user start moonbeauty-lockscreen.service");
        let mut cmd = std::process::Command::new("systemctl");
        cmd.args(["--user", "start", "moonbeauty-lockscreen.service"]);
        if let Err(e) = moonbeauty::libraries::process::spawn_and_reap(&mut cmd) {
            eprintln!("[ipc] systemctl spawn failed: {e}");
        }
        Command::none()
    }
}
