//! `--magnifier`: control Sway's round screen magnifier.
//!
//! The lens is drawn by Sway, so moonbeauty only passes the request through
//! `swaymsg zoom lens ...`. The lens follows the pointer, shows live content,
//! and stays round on every output.

use crate::libraries::compositor;

const USAGE: &str =
    "usage: moonbeauty --magnifier [on|off|toggle|reset|factor <1-8>|radius <32-1000>]";

pub fn run(args: &[String]) {
    let Some(index) = args.iter().position(|arg| arg == "--magnifier") else {
        return;
    };
    let mut options: Vec<&str> = Vec::new();
    for arg in &args[index + 1..] {
        if arg.starts_with("--") {
            break;
        }
        options.push(arg.as_str());
    }
    let command = match normalize(&options) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("[magnifier] {message}\n{USAGE}");
            std::process::exit(2);
        }
    };
    if compositor::magnifier(&command) {
        std::process::exit(0);
    }
    eprintln!(
        "[magnifier] could not change the magnifier; this needs Sway with the zoom lens command"
    );
    std::process::exit(1);
}

/// Apply the zoom factor and lens radius saved in settings to Sway.
pub fn apply_settings(zoom: f32, radius: u32) {
    let zoom = zoom.clamp(1.0, 8.0);
    let radius = radius.clamp(32, 1000);
    let zoom_value = format!("{zoom:.2}");
    let radius_value = radius.to_string();
    let _ = compositor::magnifier(&["factor", zoom_value.as_str()]);
    let _ = compositor::magnifier(&["radius", radius_value.as_str()]);
}

fn normalize<'a>(options: &[&'a str]) -> Result<Vec<&'a str>, String> {
    match options {
        [] | ["toggle"] => Ok(vec!["toggle"]),
        ["on"] => Ok(vec!["on"]),
        ["off"] => Ok(vec!["off"]),
        ["reset"] => Ok(vec!["reset"]),
        ["factor", value] => {
            let parsed: f32 = value
                .parse()
                .map_err(|_| format!("invalid magnification factor: {value}"))?;
            if !parsed.is_finite() || !(1.0..=8.0).contains(&parsed) {
                return Err("magnification factor must be between 1 and 8".to_string());
            }
            Ok(vec!["factor", value])
        }
        ["radius", value] => {
            let parsed: i32 = value
                .parse()
                .map_err(|_| format!("invalid lens radius: {value}"))?;
            if !(32..=1000).contains(&parsed) {
                return Err("lens radius must be between 32 and 1000".to_string());
            }
            Ok(vec!["radius", value])
        }
        _ => Err("invalid option".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn bare_and_toggle_mean_toggle() {
        assert_eq!(normalize(&[]).unwrap(), ["toggle"]);
        assert_eq!(normalize(&["toggle"]).unwrap(), ["toggle"]);
    }

    #[test]
    fn accepts_on_off_reset_and_bounded_values() {
        assert_eq!(normalize(&["on"]).unwrap(), ["on"]);
        assert_eq!(normalize(&["off"]).unwrap(), ["off"]);
        assert_eq!(normalize(&["reset"]).unwrap(), ["reset"]);
        assert_eq!(normalize(&["factor", "2.5"]).unwrap(), ["factor", "2.5"]);
        assert_eq!(normalize(&["radius", "160"]).unwrap(), ["radius", "160"]);
    }

    #[test]
    fn rejects_unknown_values() {
        assert!(normalize(&["factor", "0"]).is_err());
        assert!(normalize(&["factor", "9"]).is_err());
        assert!(normalize(&["factor", "nan"]).is_err());
        assert!(normalize(&["radius", "10"]).is_err());
        assert!(normalize(&["radius", "2000"]).is_err());
        assert!(normalize(&["zoom", "2"]).is_err());
    }
}
