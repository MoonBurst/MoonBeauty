use super::*;

impl SystemCollector {
    pub fn new() -> Self {
        Self {
            prev_bandwidth: std::collections::HashMap::new(),
            prev_rx_bytes: 0,
            prev_tx_bytes: 0,
            prev_iface: String::new(),
            prev_net_time: std::time::Instant::now(),
        }
    }

    pub async fn collect_all() -> (CpuMetrics, RamMetrics) {
        Self::collect_all_inner(false, true).await
    }

    pub async fn collect_all_pss() -> (CpuMetrics, RamMetrics) {
        Self::collect_all_inner(true, true).await
    }

    /// CPU% and RAM totals only. Skips the per-process scan, which is by far
    /// the most expensive part of a collection (~5% of a core at a 3 s poll
    /// on a busy machine) and is not needed to draw the capsules.
    /// CPU% and RAM totals only. Skips the per-process scan, which is by far
    /// the most expensive part of a collection (~5% of a core at a 3 s poll
    /// on a busy machine) and is not needed to draw the capsules.
    pub async fn collect_totals() -> (CpuMetrics, RamMetrics) {
        Self::collect_all_inner(false, false).await
    }

    async fn collect_all_inner(use_pss: bool, include_procs: bool) -> (CpuMetrics, RamMetrics) {
        let temp_c = read_cpu_temp();

        tokio::task::spawn_blocking(move || {
            use std::collections::HashMap;
            use std::sync::Mutex;
            static PREV_TOTAL: Mutex<Option<(u64, u64)>> = Mutex::new(None);
            static PREV_PROCS: Mutex<Option<HashMap<u32, u64>>> = Mutex::new(None);

            let is_first = PREV_TOTAL.lock().unwrap().is_none()
                || (include_procs && PREV_PROCS.lock().unwrap().is_none());
            let loops = if is_first { 2 } else { 1 };
            let mut usage_pct = 0;
            let mut top_procs_cpu = Vec::new();
            let mut procs_ram_raw = Vec::new();

            for i in 0..loops {
                if i == 1 {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }

                let stat_str = std::fs::read_to_string("/proc/stat").unwrap_or_default();
                let mut delta_total = 0;
                if let Some(line) = stat_str.lines().next() {
                    let parts: Vec<u64> = line
                        .split_whitespace()
                        .skip(1)
                        .filter_map(|x| x.parse().ok())
                        .collect();
                    if parts.len() >= 4 {
                        let idle = parts[3] + parts.get(4).copied().unwrap_or(0);
                        let total = parts.iter().sum::<u64>();
                        let mut g = PREV_TOTAL.lock().unwrap();
                        if let Some((prev_idle, prev_total)) = *g {
                            delta_total = total.saturating_sub(prev_total);
                            let delta_idle = idle.saturating_sub(prev_idle);
                            if delta_total > 0 {
                                usage_pct = (((delta_total - delta_idle) as f64
                                    / delta_total as f64)
                                    * 100.0) as u8;
                            }
                        }
                        *g = Some((idle, total));
                    }
                }

                let mut next_procs = HashMap::new();
                let mut procs_cpu = Vec::new();
                let mut seen_ram = std::collections::HashSet::new();
                procs_ram_raw.clear();

                if include_procs {
                    if let Ok(entries) = std::fs::read_dir("/proc") {
                        for entry in entries.flatten() {
                            if let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() {
                                if let Ok(stat) = std::fs::read_to_string(entry.path().join("stat"))
                                {
                                    if let (Some(open), Some(close)) =
                                        (stat.find('('), stat.rfind(')'))
                                    {
                                        let name = &stat[open + 1..close];
                                        let rest = &stat[close + 2..];
                                        let fields: Vec<&str> = rest.split_whitespace().collect();

                                        // CPU
                                        if fields.len() > 12 {
                                            if let (Ok(utime), Ok(stime)) = (
                                                fields[11].parse::<u64>(),
                                                fields[12].parse::<u64>(),
                                            ) {
                                                let proc_ticks = utime + stime;
                                                next_procs.insert(pid, proc_ticks);

                                                let g_procs = PREV_PROCS.lock().unwrap();
                                                if let Some(prev_map) = g_procs.as_ref() {
                                                    if let Some(&prev_ticks) = prev_map.get(&pid) {
                                                        let delta_proc =
                                                            proc_ticks.saturating_sub(prev_ticks);
                                                        let cpu_pct = if delta_total > 0 {
                                                            (delta_proc as f64 / delta_total as f64)
                                                                * 100.0
                                                        } else {
                                                            0.0
                                                        };
                                                        procs_cpu.push((
                                                            pid,
                                                            name.to_string(),
                                                            cpu_pct as f32,
                                                        ));
                                                    }
                                                }
                                            }
                                        }

                                        // RAM (read statm on the final loop)
                                        if i == loops - 1 {
                                            if let Some(rss_bytes) =
                                                read_proc_ram_bytes(&entry.path(), use_pss)
                                            {
                                                // Only dedupe browser-style renderer subprocesses (" #N");
                                                // keep distinct multi-process entries like moonbeauty.
                                                if !name.contains(" #") {
                                                    procs_ram_raw.push((
                                                        pid,
                                                        name.to_string(),
                                                        rss_bytes,
                                                    ));
                                                } else {
                                                    let base_name = name
                                                        .split(" #")
                                                        .next()
                                                        .unwrap_or("")
                                                        .to_string();
                                                    if seen_ram.insert(base_name) {
                                                        procs_ram_raw.push((
                                                            pid,
                                                            name.to_string(),
                                                            rss_bytes,
                                                        ));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    *PREV_PROCS.lock().unwrap() = Some(next_procs);
                }

                if include_procs && i == loops - 1 {
                    procs_cpu
                        .sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
                    top_procs_cpu = procs_cpu
                        .into_iter()
                        .take(100)
                        .map(|(pid, name, pct)| ProcessItem {
                            pid,
                            name: label_moonbeauty_role(pid, &name),
                            metric: format!("{:.1}%", pct),
                            is_highlight: false,
                        })
                        .collect();
                }
            }

            let cpu = CpuMetrics {
                usage_pct,
                temp_c,
                top_procs: top_procs_cpu,
            };

            // System Totals from /proc/meminfo
            let mut total_kb = 0;
            let mut avail_kb = 0;
            if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
                for line in meminfo.lines() {
                    if line.starts_with("MemTotal:") {
                        total_kb = line
                            .split_whitespace()
                            .nth(1)
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0);
                    } else if line.starts_with("MemAvailable:") {
                        avail_kb = line
                            .split_whitespace()
                            .nth(1)
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0);
                    }
                }
            }
            let total_gib = total_kb as f32 / (1024.0 * 1024.0);
            let avail_gib = avail_kb as f32 / (1024.0 * 1024.0);

            // ZRAM
            let zram_orig = std::fs::read_to_string("/sys/block/zram0/orig_data_size")
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok())
                .unwrap_or(0.0);
            let zram_comp = std::fs::read_to_string("/sys/block/zram0/compr_data_size")
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok())
                .unwrap_or(0.0);
            let (zram_ratio, zram_saved_gib) = if zram_comp > 0.0 && zram_orig > 0.0 {
                (
                    zram_orig / zram_comp,
                    (zram_orig - zram_comp) / (1024.0 * 1024.0 * 1024.0),
                )
            } else {
                (1.0, 0.0)
            };

            let top_procs_ram = if include_procs {
                procs_ram_raw.sort_by_key(|x| std::cmp::Reverse(x.2));
                procs_ram_raw
                    .into_iter()
                    .take(150)
                    .map(|(pid, name, bytes)| ProcessItem {
                        pid,
                        name: label_moonbeauty_role(pid, &name),
                        metric: format!("{} MiB", bytes / (1024 * 1024)),
                        is_highlight: false,
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let ram = RamMetrics {
                total_gib,
                available_gib: avail_gib,
                effective_avail_gib: avail_gib + zram_saved_gib,
                zram_ratio,
                zram_saved_gib,
                top_procs: top_procs_ram,
            };

            (cpu, ram)
        })
        .await
        .unwrap_or_default()
    }
}
