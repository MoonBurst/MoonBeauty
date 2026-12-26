//! Command-line classification shared by the binary entry point and the app.
//!
//! These used to live in `main.rs`, where nothing could test them.

use moonbeauty::libraries::ipc::OverlayTarget;

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// True when this process is the notification layer surface rather than the bar.
pub fn detect_notif_surface(args: &[String]) -> bool {
    has_flag(args, "--notif-surface")
}

/// True when this process is one of the extra bars that "All monitors"
/// starts for the outputs the first bar does not cover.
pub fn detect_bar_sibling(args: &[String]) -> bool {
    has_flag(args, "--bar-sibling")
}

/// The single overlay this process was spawned to host, if any.
///
/// `--lockscreen-instance` and `--annotator-session` name their target
/// directly; `--overlay <name>` and `--ipc <name>` carry it as a value.
pub fn detect_standalone_overlay(args: &[String]) -> Option<OverlayTarget> {
    for (i, arg) in args.iter().enumerate() {
        if arg == "--lockscreen-instance" {
            return Some(OverlayTarget::Lockscreen);
        }
        if arg == "--annotator-session" {
            return Some(OverlayTarget::Annotator);
        }
        if arg == "--overlay" || arg == "--ipc" {
            if let Some(target_str) = args.get(i + 1) {
                return OverlayTarget::from_str(target_str);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_bar_is_neither_a_notif_surface_nor_an_overlay() {
        let argv = args(&["/home/u/.nix-profile/bin/moonbeauty"]);
        assert!(!detect_notif_surface(&argv));
        assert_eq!(detect_standalone_overlay(&argv), None);
    }

    #[test]
    fn notif_surface_is_detected_by_the_flag_alone() {
        assert!(detect_notif_surface(&args(&[
            "moonbeauty",
            "--notif-surface"
        ])));
        // A child inherits its target through the environment, so the flag is
        // the only thing that separates it from the bar.
        assert!(!detect_notif_surface(&args(&["moonbeauty"])));
    }

    #[test]
    fn a_sibling_bar_is_recognised_by_its_flag() {
        assert!(detect_bar_sibling(&args(&["moonbeauty", "--bar-sibling"])));
        assert!(!detect_bar_sibling(&args(&["moonbeauty"])));
        // It is neither an overlay nor the notification surface.
        assert_eq!(
            detect_standalone_overlay(&args(&["moonbeauty", "--bar-sibling"])),
            None
        );
    }

    #[test]
    fn dedicated_session_flags_name_their_target() {
        assert_eq!(
            detect_standalone_overlay(&args(&["moonbeauty", "--lockscreen-instance"])),
            Some(OverlayTarget::Lockscreen)
        );
        assert_eq!(
            detect_standalone_overlay(&args(&["moonbeauty", "--annotator-session"])),
            Some(OverlayTarget::Annotator)
        );
    }

    #[test]
    fn overlay_flag_takes_the_next_argument_as_its_target() {
        assert_eq!(
            detect_standalone_overlay(&args(&["moonbeauty", "--overlay", "amogus"])),
            Some(OverlayTarget::Amogus)
        );
        assert_eq!(
            detect_standalone_overlay(&args(&["moonbeauty", "--ipc", "notes"])),
            Some(OverlayTarget::Notes)
        );
        // An unknown name is not silently treated as "open the bar's overlay":
        // the process falls through to the bar path instead.
        assert_eq!(
            detect_standalone_overlay(&args(&["moonbeauty", "--overlay", "nope"])),
            None
        );
        assert_eq!(
            detect_standalone_overlay(&args(&["moonbeauty", "--overlay"])),
            None
        );
    }
}
