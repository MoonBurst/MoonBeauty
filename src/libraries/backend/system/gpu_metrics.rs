use super::gpu_detect::resolve_gpu_name_sync_cached;
use super::*;

impl SystemCollector {
    pub async fn collect_gpu(card_id: &str, is_nvidia: bool, nv_index: u32) -> GpuMetrics {
        Self::collect_gpu_inner(card_id, is_nvidia, nv_index, true).await
    }

    async fn collect_gpu_inner(
        card_id: &str,
        is_nvidia: bool,
        nv_index: u32,
        include_procs: bool,
    ) -> GpuMetrics {
        if is_nvidia {
            if let Ok(output) = Command::new("nvidia-smi")
                .args([
                    &format!("--id={}", nv_index),
                    "--query-gpu=utilization.gpu,temperature.gpu,power.draw,memory.free,memory.total",
                    "--format=csv,noheader,nounits",
                ])
                .output()
                .await
            {
                let text = String::from_utf8_lossy(&output.stdout);
                let parts: Vec<&str> = text.split(',').map(|s| s.trim()).collect();
                if parts.len() >= 4 {
                    let u = parts[0].parse().unwrap_or(0);
                    let t = parts[1].parse().unwrap_or(0);
                    let p = parts[2].parse::<f32>().unwrap_or(0.0) as u32;
                    let v_free = parts[3].parse::<u32>().unwrap_or(0) / 1024;
                    let v_total = parts.get(4).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0) / 1024;
                    return GpuMetrics {
                        name: format!("NVIDIA GPU {}", nv_index),
                        usage_pct: u,
                        temp_c: t,
                        power_w: p,
                        vram_free_gib: v_free,
                        vram_total_gib: v_total,
                        top_procs: Vec::new(),
                    };
                }
            }
        }

        let base = format!("/sys/class/drm/{}/device", card_id);
        let usage_pct = fs::read_to_string(format!("{}/gpu_busy_percent", base))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .unwrap_or(0);

        let mut temp_c: u32 = 0;
        let mut power_w: u32 = 0;
        type GpuHwmonCache = std::sync::Mutex<
            std::collections::HashMap<
                String,
                (Option<std::path::PathBuf>, Option<std::path::PathBuf>),
            >,
        >;
        static GPU_HWMON: std::sync::OnceLock<GpuHwmonCache> = std::sync::OnceLock::new();
        let hwmon_cache =
            GPU_HWMON.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let (temp_path, power_path) = {
            let mut g = hwmon_cache.lock().unwrap();
            if let Some(paths) = g.get(card_id) {
                paths.clone()
            } else {
                let mut tp = None;
                let mut pp = None;
                if let Ok(entries) = fs::read_dir(format!("{}/hwmon", base)) {
                    for entry in entries.flatten() {
                        let hw = entry.path();
                        if tp.is_none() {
                            let candidate = hw.join("temp1_input");
                            if candidate.exists() {
                                tp = Some(candidate);
                            }
                        }
                        if pp.is_none() {
                            for fname in ["power1_average", "power1_input"] {
                                let candidate = hw.join(fname);
                                if candidate.exists() {
                                    pp = Some(candidate);
                                    break;
                                }
                            }
                        }
                        if tp.is_some() && pp.is_some() {
                            break;
                        }
                    }
                }
                let paths = (tp, pp);
                g.insert(card_id.to_string(), paths.clone());
                paths
            }
        };
        if let Some(ref p) = temp_path {
            if let Ok(raw) = fs::read_to_string(p) {
                if let Ok(v) = raw.trim().parse::<u32>() {
                    temp_c = v / 1000;
                }
            }
        }
        if let Some(ref p) = power_path {
            if let Ok(raw) = fs::read_to_string(p) {
                if let Ok(v) = raw.trim().parse::<u32>() {
                    power_w = v / 1_000_000;
                }
            }
        }

        let vram_free_gib = (|| {
            let total = fs::read_to_string(format!("{}/mem_info_vram_total", base))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()?;
            let used = fs::read_to_string(format!("{}/mem_info_vram_used", base))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()?;
            Some(((total.saturating_sub(used)) / (1024 * 1024 * 1024)) as u32)
        })()
        .unwrap_or(0);

        let vram_total_gib = fs::read_to_string(format!("{}/mem_info_vram_total", base))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .map(|v| (v / (1024 * 1024 * 1024)) as u32)
            .unwrap_or(0);

        let top_procs = if include_procs {
            Self::get_top_gpu_processes(card_id).await
        } else {
            Vec::new()
        };

        GpuMetrics {
            name: card_id.to_uppercase(),
            usage_pct,
            temp_c,
            power_w,
            vram_free_gib,
            vram_total_gib,
            top_procs,
        }
    }

    pub async fn collect_gpu_by_info(info: &GpuInfo) -> GpuMetrics {
        let mut m = Self::collect_gpu(&info.card_id, info.is_nvidia, info.nv_index).await;
        if !info.name.is_empty() && info.name != "GPU" && !info.name.starts_with("CARD") {
            m.name = info.name.clone();
        }
        m
    }

    /// Parse /proc/*/fdinfo for DRM clients whose `drm-pdev` (PCI address)
    /// matches this card, then sum `drm-memory-vram` per PID.
    ///
    /// Uses drm-pdev filtering (works per-card) instead of the clients file,
    /// which does not exist on many modern kernels. Also falls back to
    /// nvidia-smi compute apps for NVIDIA GPUs.
    /// Parse /proc/*/fdinfo for DRM clients whose `drm-pdev` (PCI address)
    /// matches this card, then sum `drm-memory-vram` per PID.
    ///
    /// Uses drm-pdev filtering (works per-card) instead of the clients file,
    /// which does not exist on many modern kernels. Also falls back to
    /// nvidia-smi compute apps for NVIDIA GPUs.
    async fn get_top_gpu_processes(card_id: &str) -> Vec<ProcessItem> {
        if card_id.starts_with("nvidia") {
            return Self::get_nvidia_compute_procs().await;
        }

        // Resolve this card's PCI address.
        let pci_addr = std::fs::read_link(format!("/sys/class/drm/{}/device", card_id))
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .or_else(|| {
                fs::read_to_string(format!("/sys/class/drm/{}/device/uevent", card_id))
                    .ok()
                    .and_then(|s| {
                        s.lines().find_map(|l| {
                            l.strip_prefix("PCI_SLOT_NAME=")
                                .map(|v| v.trim().to_string())
                        })
                    })
            });
        let Some(pci_addr) = pci_addr else {
            return Vec::new();
        };

        let Ok(proc_dir) = fs::read_dir("/proc") else {
            return Vec::new();
        };

        let mut users: std::collections::HashMap<u32, (String, u64, u64)> =
            std::collections::HashMap::new();
        let mut any_vram_reported = false;

        for entry in proc_dir.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let Ok(fds) = fs::read_dir(format!("/proc/{}/fdinfo", pid)) else {
                continue;
            };

            let mut clients: std::collections::HashMap<String, (u64, u64)> =
                std::collections::HashMap::new();

            for fd in fds.flatten() {
                let fd_link = Path::new("/proc")
                    .join(pid.to_string())
                    .join("fd")
                    .join(fd.file_name());
                let Ok(target) = fs::read_link(&fd_link) else {
                    continue;
                };
                if !target.to_string_lossy().starts_with("/dev/dri/") {
                    continue;
                }
                let Ok(content) = fs::read_to_string(fd.path()) else {
                    continue;
                };
                let mut cid: Option<String> = None;
                let mut vram_kib = 0u64;
                let mut pdev = String::new();
                let mut is_amd_or_intel = false;
                let mut engine_ns = 0u64;

                for line in content.lines() {
                    if let Some(v) = line.strip_prefix("drm-client-id:") {
                        cid = Some(v.trim().to_string());
                    } else if let Some(v) = line.strip_prefix("drm-memory-vram:") {
                        vram_kib = v
                            .split_whitespace()
                            .next()
                            .and_then(|n| n.parse::<u64>().ok())
                            .unwrap_or(0);
                        if vram_kib > 0 {
                            any_vram_reported = true;
                        }
                    } else if let Some(v) = line.strip_prefix("drm-pdev:") {
                        pdev = v.trim().to_string();
                    } else if let Some(v) = line.strip_prefix("drm-driver:") {
                        let d = v.trim();
                        is_amd_or_intel = d == "amdgpu" || d == "i915" || d == "xe";
                    } else if let Some(v) = line.strip_prefix("drm-engine-gfx:") {
                        if let Some(ns_str) = v.split_whitespace().next() {
                            if let Ok(ns) = ns_str.parse::<u64>() {
                                engine_ns += ns;
                            }
                        }
                    } else if let Some(v) = line.strip_prefix("drm-engine-compute:") {
                        if let Some(ns_str) = v.split_whitespace().next() {
                            if let Ok(ns) = ns_str.parse::<u64>() {
                                engine_ns += ns;
                            }
                        }
                    }
                }

                if !is_amd_or_intel {
                    continue;
                }
                if pdev != pci_addr && !pdev.ends_with(&pci_addr) && !pci_addr.ends_with(&pdev) {
                    continue;
                }

                if let Some(c) = cid {
                    let e = clients.entry(c).or_insert((0, 0));
                    if vram_kib > e.0 {
                        e.0 = vram_kib;
                    }
                    if engine_ns > e.1 {
                        e.1 = engine_ns;
                    }
                }
            }

            if !clients.is_empty() {
                let total_kib: u64 = clients.values().map(|(v, _)| *v).sum();
                let total_engine_ns: u64 = clients.values().map(|(_, e)| *e).sum();
                let comm = fs::read_to_string(format!("/proc/{}/comm", pid))
                    .map(|s| label_moonbeauty_role(pid, s.trim()))
                    .unwrap_or_else(|_| format!("pid {}", pid));
                users.insert(pid, (comm, total_kib, total_engine_ns));
            }
        }

        let mut procs: Vec<_> = users.into_iter().collect();
        procs.sort_by_key(|(_, (_, mem, _))| std::cmp::Reverse(*mem));

        static PREV_ENGINE_TIMES: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<u32, (std::time::Instant, u64)>>,
        > = std::sync::OnceLock::new();
        let engine_cache = PREV_ENGINE_TIMES
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let mut cache_lock = engine_cache.lock().unwrap();
        let now = std::time::Instant::now();

        let result: Vec<ProcessItem> = procs
            .into_iter()
            .filter_map(|(pid, (name, kib, ns))| {
                let pct = if let Some((prev_time, prev_ns)) = cache_lock.get(&pid) {
                    let dt = now.duration_since(*prev_time).as_nanos() as f64;
                    let dns = ns.saturating_sub(*prev_ns) as f64;
                    if dt > 0.0 && ns > *prev_ns {
                        (dns / dt * 100.0).clamp(0.0, 100.0)
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                cache_lock.insert(pid, (now, ns));

                let metric = if ns > 0 {
                    format!("{:.1}% · {}M", pct, kib / 1024)
                } else if any_vram_reported {
                    format!("{} MiB", kib / 1024)
                } else {
                    "—".to_string()
                };

                if pct < 0.1 && kib < 1024 * 50 {
                    return None; // Filter out idle processes using <50MB VRAM
                }

                Some(ProcessItem {
                    pid,
                    name,
                    metric,
                    is_highlight: false,
                })
            })
            .take(100)
            .collect();

        result
    }

    /// Enumerate NVIDIA compute-app processes via nvidia-smi.
    /// Enumerate NVIDIA compute-app processes via nvidia-smi.
    async fn get_nvidia_compute_procs() -> Vec<ProcessItem> {
        let Ok(out) = tokio::process::Command::new("nvidia-smi")
            .args([
                "--query-compute-apps=pid,process_name,used_memory",
                "--format=csv,noheader,nounits",
            ])
            .output()
            .await
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let mut procs = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
            if parts.len() < 3 {
                continue;
            }
            let Ok(pid) = parts[0].parse::<u32>() else {
                continue;
            };
            let name = parts[1].rsplit('/').next().unwrap_or(parts[1]).to_string();
            let mem_mib = parts[2].parse::<u64>().unwrap_or(0);
            procs.push(ProcessItem {
                pid,
                name,
                metric: format!("{} MiB", mem_mib),
                is_highlight: false,
            });
        }
        procs.sort_by(|a, b| {
            let na = a
                .metric
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let nb = b
                .metric
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            nb.cmp(&na)
        });
        procs.truncate(15);
        procs
    }
    /// Collect GPU metrics for a card_id like "card0" or "nvidia0".
    /// The display name is resolved via lspci (cached after first lookup).
    pub async fn collect_gpu_by_card_id(card_id: &str) -> GpuMetrics {
        use std::sync::{Mutex, OnceLock};
        use std::time::Instant;
        static CACHE: OnceLock<Mutex<std::collections::HashMap<String, (Instant, GpuMetrics)>>> =
            OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));

        {
            let g = cache.lock().unwrap();
            if let Some((t, m)) = g.get(card_id) {
                if t.elapsed().as_secs() < 5 {
                    return m.clone();
                }
            }
        }
        let (is_nv, nv_idx) = if let Some(idx_str) = card_id.strip_prefix("nvidia") {
            (true, idx_str.parse::<u32>().unwrap_or(0))
        } else {
            (false, 0)
        };
        let mut m = Self::collect_gpu_inner(card_id, is_nv, nv_idx, false).await;
        m.name = resolve_gpu_name_sync_cached(card_id);
        {
            let mut g = cache.lock().unwrap();
            g.insert(card_id.to_string(), (Instant::now(), m.clone()));
        }
        m
    }
}
