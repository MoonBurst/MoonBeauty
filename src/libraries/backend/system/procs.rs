use super::*;

impl SystemCollector {
    pub fn get_top_net_procs() -> Vec<ProcessItem> {
        use std::sync::{Mutex, OnceLock};
        use std::time::Instant;
        static CACHE: OnceLock<Mutex<(Option<Instant>, Vec<ProcessItem>)>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new((None, Vec::new())));

        {
            let g = cache.lock().unwrap();
            if let Some(t) = g.0 {
                if t.elapsed().as_secs() < 3 {
                    return g.1.clone();
                }
            }
        }

        let out = std::process::Command::new("ss").args(["-tunap"]).output();
        let Ok(out) = out else {
            // On transient failure, return the previous result rather than empty.
            return cache.lock().unwrap().1.clone();
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut procs = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        for line in text.lines().skip(1) {
            if let Some(idx) = line.find("pid=") {
                let rest = &line[idx + 4..];
                if let Some(end) = rest.find(',') {
                    if let Ok(pid) = rest[..end].parse::<u32>() {
                        let mut name = "unknown".to_string();
                        if let Some(u_idx) = line.find("users:((\"") {
                            let n_rest = &line[u_idx + 9..];
                            if let Some(n_end) = n_rest.find("\"") {
                                name = n_rest[..n_end].to_string();
                            }
                        }

                        // Deduplicate by process name instead of PID
                        let base_name = name.split(" #").next().unwrap_or("").to_string();
                        if seen.insert(base_name) {
                            procs.push(ProcessItem {
                                pid,
                                name,
                                metric: "net".into(),
                                is_highlight: false,
                            });
                        }
                    }
                }
            }
        }
        procs.truncate(15);

        {
            let mut g = cache.lock().unwrap();
            g.0 = Some(Instant::now());
            g.1 = procs.clone();
        }
        procs
    }

    pub fn format_bits(bps: f32) -> String {
        if bps >= 1_000_000_000.0 {
            format!("{:>5.1}Gb", bps / 1_000_000_000.0)
        } else if bps >= 1_000_000.0 {
            format!("{:>5.1}Mb", bps / 1_000_000.0)
        } else {
            format!("{:>5.1}Kb", (bps / 1_000.0).max(0.0))
        }
    }

    pub async fn kill_process(pid: u32) -> Result<(), std::io::Error> {
        if pid <= 1 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Refusing to terminate PID <= 1",
            ));
        }
        Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
            .await?;
        Ok(())
    }
}
