use super::*;

/// Sum of the two per-second rates in a metric line (`▼…/s ▲…/s`), in bytes.
/// The formatted numbers carry width padding, so split on the arrows instead
/// of whitespace.
fn net_rate_sum(s: &str) -> f32 {
    fn parse_val(v: &str) -> f32 {
        let v = v.trim().trim_end_matches("/s");
        if let Some(n) = v.strip_suffix("Gb") {
            n.trim().parse::<f32>().unwrap_or(0.0) * 1_000_000_000.0
        } else if let Some(n) = v.strip_suffix("Mb") {
            n.trim().parse::<f32>().unwrap_or(0.0) * 1_000_000.0
        } else if let Some(n) = v.strip_suffix("Kb") {
            n.trim().parse::<f32>().unwrap_or(0.0) * 1_000.0
        } else if let Some(n) = v.strip_suffix('b') {
            n.trim().parse::<f32>().unwrap_or(0.0)
        } else {
            v.parse::<f32>().unwrap_or(0.0)
        }
    }
    s.split(['▼', '▲'])
        .filter(|part| !part.trim().is_empty())
        .map(parse_val)
        .sum()
}

impl SystemCollector {
    pub fn update_net(&mut self) -> NetMetrics {
        self.update_net_totals()
    }

    pub fn update_net_totals(&mut self) -> NetMetrics {
        self.update_net_inner(false)
    }

    fn update_net_inner(&mut self, include_procs: bool) -> NetMetrics {
        let mut chosen_iface = String::from("none");
        let mut chosen_rx = 0;
        let mut chosen_tx = 0;

        // Read directly from /proc/net/dev
        if let Ok(dev) = fs::read_to_string("/proc/net/dev") {
            for line in dev.lines().skip(2) {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 10 {
                    let name = parts[0].trim_end_matches(':');
                    if name == "lo"
                        || name.starts_with("docker")
                        || name.starts_with("veth")
                        || name.starts_with("br-")
                    {
                        continue;
                    }
                    let rx: u64 = parts[1].parse().unwrap_or(0);
                    let tx: u64 = parts[9].parse().unwrap_or(0);

                    // Pick the active interface (the one with the most traffic)
                    if chosen_iface == "none" || rx > chosen_rx {
                        chosen_iface = name.to_string();
                        chosen_rx = rx;
                        chosen_tx = tx;
                    }
                }
            }
        }

        if self.prev_iface != chosen_iface {
            self.prev_iface = chosen_iface.clone();
            self.prev_rx_bytes = chosen_rx;
            self.prev_tx_bytes = chosen_tx;
            self.prev_net_time = std::time::Instant::now();
            return NetMetrics {
                iface: chosen_iface,
                down_str: "0.0Kb".into(),
                up_str: "0.0Kb".into(),
                ping_str: "--".into(),
                top_procs: Vec::new(),
            };
        }

        let now = std::time::Instant::now();
        let dt = now
            .duration_since(self.prev_net_time)
            .as_secs_f32()
            .max(0.1);
        let rx_rate = (chosen_rx.saturating_sub(self.prev_rx_bytes) as f32 / dt) * 8.0;
        let tx_rate = (chosen_tx.saturating_sub(self.prev_tx_bytes) as f32 / dt) * 8.0;

        self.prev_rx_bytes = chosen_rx;
        self.prev_tx_bytes = chosen_tx;
        self.prev_net_time = now;

        // Keep the cached ping
        let ping_str = {
            use std::sync::{Mutex, OnceLock};
            use std::time::Instant;
            static PING_CACHE: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();
            let cache = PING_CACHE.get_or_init(|| Mutex::new(None));
            let mut g = cache.lock().unwrap();
            if g.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= 15) {
                let mut new_ping = "OFFLINE".to_string();
                if let Ok(addr) = "1.1.1.1:80".parse() {
                    let t0 = std::time::Instant::now();
                    // 150ms timeout: reachable hosts respond in <50ms; >150ms is offline for UI feedback.
                    if std::net::TcpStream::connect_timeout(
                        &addr,
                        std::time::Duration::from_millis(150),
                    )
                    .is_ok()
                    {
                        new_ping = format!("{}ms", t0.elapsed().as_millis());
                    }
                }
                *g = Some((Instant::now(), new_ping));
            }
            format!("{:>6}", g.as_ref().unwrap().1)
        };

        NetMetrics {
            iface: chosen_iface,
            down_str: Self::format_bits(rx_rate),
            up_str: Self::format_bits(tx_rate),
            ping_str,
            top_procs: if include_procs {
                Self::get_top_net_procs()
            } else {
                Vec::new()
            },
        }
    }

    pub fn get_top_net_procs_bandwidth(&mut self) -> Vec<ProcessItem> {
        let out = std::process::Command::new("ss").args(["-tunapi"]).output();
        let Ok(out) = out else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&out.stdout);

        let mut current_snapshot: std::collections::HashMap<u32, (u64, u64)> =
            std::collections::HashMap::new();
        let mut pid_to_name = std::collections::HashMap::new();
        let mut current_pid: Option<u32> = None;

        for line in text.lines() {
            if let Some(pid_idx) = line.find("pid=") {
                let rest = &line[pid_idx + 4..];
                if let Some(end) = rest.find(',') {
                    if let Ok(pid) = rest[..end].parse::<u32>() {
                        current_pid = Some(pid);
                        let mut name = "unknown".to_string();
                        if let Some(u_idx) = line.find("users:((\"") {
                            let n_rest = &line[u_idx + 9..];
                            if let Some(n_end) = n_rest.find("\"") {
                                name = n_rest[..n_end].to_string();
                            }
                        }
                        pid_to_name.insert(pid, name);
                    }
                }
            }

            if let Some(pid) = current_pid {
                let mut sent = 0;
                let mut recv = 0;
                if let Some(s_idx) = line.find("bytes_sent:") {
                    let rest = &line[s_idx + 11..];
                    if let Some(end) = rest.find(|c: char| !c.is_ascii_digit()) {
                        sent = rest[..end].parse::<u64>().unwrap_or(0);
                    } else {
                        sent = rest.parse::<u64>().unwrap_or(0);
                    }
                }
                if let Some(r_idx) = line.find("bytes_received:") {
                    let rest = &line[r_idx + 15..];
                    if let Some(end) = rest.find(|c: char| !c.is_ascii_digit()) {
                        recv = rest[..end].parse::<u64>().unwrap_or(0);
                    } else {
                        recv = rest.parse::<u64>().unwrap_or(0);
                    }
                }
                if sent > 0 || recv > 0 {
                    let entry = current_snapshot.entry(pid).or_insert((0, 0));
                    entry.0 += recv;
                    entry.1 += sent;
                }
            }
        }

        let mut procs = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for (&pid, &(recv, sent)) in &current_snapshot {
            let (delta_recv, delta_sent) =
                if let Some((prev_recv, prev_sent)) = self.prev_bandwidth.get(&pid) {
                    (
                        recv.saturating_sub(*prev_recv),
                        sent.saturating_sub(*prev_sent),
                    )
                } else {
                    (0, 0)
                };

            let name = pid_to_name.get(&pid).cloned().unwrap_or_default();
            let base_name = name.split(" #").next().unwrap_or("").to_string();

            if seen.insert(base_name) {
                let rx_rate = delta_recv as f32 * 8.0; // bits
                let tx_rate = delta_sent as f32 * 8.0;
                procs.push(ProcessItem {
                    pid,
                    name,
                    metric: format!(
                        "▼{}/s ▲{}/s",
                        Self::format_bits(rx_rate),
                        Self::format_bits(tx_rate)
                    ),
                });
            }
        }

        self.prev_bandwidth = current_snapshot;

        // Parse each metric once. The old comparator split and parsed both
        // strings again on every comparison.
        let mut keyed: Vec<(f32, ProcessItem)> = procs
            .into_iter()
            .map(|p| (net_rate_sum(&p.metric), p))
            .collect();
        keyed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        keyed.into_iter().map(|(_, p)| p).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::net_rate_sum;

    #[test]
    fn rate_sum_reads_both_padded_rates() {
        // Values under 100 carry width padding from `format_bits`.
        let sum = net_rate_sum("▼  5.0Kb/s ▲  2.0Mb/s");
        assert!((sum - 2_005_000.0).abs() < 1.0, "sum={sum}");
        let unpadded = net_rate_sum("▼100.0Kb/s ▲ 12.3Kb/s");
        assert!((unpadded - 112_300.0).abs() < 1.0, "sum={unpadded}");
        let gb = net_rate_sum("▼  1.5Gb/s ▲  0.0Kb/s");
        assert!((gb - 1_500_000_000.0).abs() < 1.0, "sum={gb}");
    }
}
