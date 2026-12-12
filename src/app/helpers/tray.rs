use super::*;

impl MoonBeautyApp {
    pub fn close_tray(&mut self) {
        crate::dbg_log!(
            "[close-tray] invoked: expanded={} width={:.1} target_set={} (settings.bar.tray_width)",
            self.tray_expanded,
            self.tray_anim_width,
            self.settings.bar.tray_width
        );
        if self.tray_expanded {
            self.tray_expanded = false;
            self.tray_anim_start_width = self.tray_anim_width;
            self.tray_anim_started_at = std::time::Instant::now();
            self.tray_target_width = self.settings.bar.tray_width as f32;
            self.tray_anim_duration_ms = 180;
        }
    }

    pub fn kill_standalone(&mut self) {
        if let Some((target, mut child)) = self.standalone_child.take() {
            // For lockscreen, SIGKILL bypasses the coordinator's clean exit,
            // leaving orphan --lockscreen-instance children holding dead sockets.
            // The pattern is anchored on the binary path and the argv tail so a
            // stray shell mentioning the flag is not killed.
            if matches!(target, OverlayTarget::Lockscreen) {
                let _ = std::process::Command::new("pkill")
                    .args([
                        "-KILL",
                        "-f",
                        "--",
                        "(^|/)(moonbeauty) --lockscreen-instance( .*)?$",
                    ])
                    .status();
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
