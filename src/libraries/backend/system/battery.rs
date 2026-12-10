use super::*;

impl SystemCollector {
    pub fn collect_battery() -> BatteryMetrics {
        static BAT_DIR: std::sync::OnceLock<Option<std::path::PathBuf>> =
            std::sync::OnceLock::new();
        let bat_dir = BAT_DIR.get_or_init(|| {
            let ps = Path::new("/sys/class/power_supply");
            if !ps.exists() {
                return None;
            }
            if let Ok(entries) = fs::read_dir(ps) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("BAT") {
                        return Some(entry.path());
                    }
                }
            }
            None
        });
        let Some(b) = bat_dir.as_ref() else {
            return BatteryMetrics {
                has_battery: false,
                percent: 100,
                status: "Mains".into(),
                power_w: 0.0,
            };
        };

        let cap = fs::read_to_string(b.join("capacity"))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .unwrap_or(0);

        let status = fs::read_to_string(b.join("status"))
            .unwrap_or_else(|_| "Unknown".into())
            .trim()
            .to_string();

        let power_now = fs::read_to_string(b.join("power_now"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .map(|p| p / 1_000_000.0)
            .unwrap_or(0.0);

        BatteryMetrics {
            has_battery: true,
            percent: cap,
            status,
            power_w: power_now,
        }
    }

}
