#![allow(clippy::type_complexity)]
#![allow(clippy::empty_line_after_doc_comments)]
use std::fs;
use std::path::Path;
use tokio::process::Command;

#[derive(Debug, Clone, Default)]
pub struct CpuMetrics {
    pub usage_pct: u8,
    pub temp_c: u32,
    pub top_procs: Vec<ProcessItem>,
}

#[derive(Debug, Clone, Default)]
pub struct GpuMetrics {
    pub name: String,
    pub usage_pct: u8,
    pub temp_c: u32,
    pub power_w: u32,
    pub vram_free_gib: u32,
    pub vram_total_gib: u32,
    pub top_procs: Vec<ProcessItem>,
}

/// `vendor:device` of a DRM card, the id the Vulkan loader's device
/// selection wants (`VK_LOADER_DEVICE_SELECT` / `MESA_VK_DEVICE_SELECT`),
/// e.g. "1002:744c" for the RX 7900 XT.
///
/// Read from sysfs rather than lspci so the bar does not depend on a tool
/// having parsed the same device.
pub fn vulkan_device_key(card_id: &str) -> Option<String> {
    let field = |name: &str| {
        std::fs::read_to_string(format!("/sys/class/drm/{card_id}/device/{name}"))
            .ok()
            .map(|v| v.trim().trim_start_matches("0x").to_string())
            .filter(|v| !v.is_empty())
    };
    let vendor = field("vendor")?;
    let device = field("device")?;
    Some(render_gpu_key(&vendor, &device))
}

/// Format a `vendor`/`device` pair as the `render_gpu` key: lower-case hex
/// without the `0x` prefix, e.g. `1002:744c`.
///
/// The patched compositor in `vendor/iced_wgpu/src/window/compositor.rs`
/// parses both halves back into numbers, so the match does not depend on
/// padding or casing surviving the trip through settings.json.
pub fn render_gpu_key(vendor: &str, device: &str) -> String {
    let id = |value: &str| value.trim().trim_start_matches("0x").to_ascii_lowercase();
    format!("{}:{}", id(vendor), id(device))
}

#[derive(Debug, Clone, Default)]
pub struct GpuInfo {
    pub card_id: String,
    pub pci_addr: String,
    pub name: String,
    pub is_nvidia: bool,
    pub nv_index: u32,
}

#[derive(Debug, Clone, Default)]
pub struct RamMetrics {
    pub total_gib: f32,
    pub available_gib: f32,
    pub effective_avail_gib: f32,
    pub top_procs: Vec<ProcessItem>,
}

#[derive(Debug, Clone, Default)]
pub struct NetMetrics {
    pub iface: String,
    pub down_str: String,
    pub up_str: String,
    pub ping_str: String,
    pub top_procs: Vec<ProcessItem>,
}

#[derive(Debug, Clone, Default)]
pub struct BatteryMetrics {
    pub has_battery: bool,
    pub percent: u8,
    pub status: String,
    pub power_w: f32,
}

#[derive(Debug, Clone)]
pub struct ProcessItem {
    pub pid: u32,
    pub name: String,
    pub metric: String,
}

fn read_cpu_temp() -> u32 {
    static SENSOR_PATH: std::sync::OnceLock<Option<std::path::PathBuf>> =
        std::sync::OnceLock::new();
    let sensor = SENSOR_PATH.get_or_init(|| {
        for i in 0..10 {
            let path =
                std::path::PathBuf::from(format!("/sys/class/thermal/thermal_zone{}/temp", i));
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(v) = raw.trim().parse::<u32>() {
                    let t = if v > 1000 { v / 1000 } else { v };
                    if t > 0 {
                        return Some(path);
                    }
                }
            }
        }
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let dir = entry.path();
                let name = fs::read_to_string(dir.join("name"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if name == "k10temp" || name == "coretemp" || name == "zenpower" {
                    let p = dir.join("temp1_input");
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
        None
    });
    if let Some(path) = sensor {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(v) = raw.trim().parse::<u32>() {
                return if v > 1000 { v / 1000 } else { v };
            }
        }
    }
    0
}

pub struct SystemCollector {
    prev_bandwidth: std::collections::HashMap<u32, (u64, u64)>,
    prev_rx_bytes: u64,
    prev_tx_bytes: u64,
    prev_iface: String,
    prev_net_time: std::time::Instant,
}

impl Default for SystemCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn short_gpu_name(full: &str) -> String {
    let s = full.trim();
    for p in ["Radeon ", "GeForce ", "NVIDIA ", "AMD ", "Intel "] {
        if let Some(rest) = s.strip_prefix(p) {
            return rest.to_string();
        }
    }
    s.to_string()
}

fn label_moonbeauty_from_cmdline(name: &str, cmdline: &[u8]) -> String {
    if name != "moonbeauty" {
        return name.to_string();
    }
    let display = "moonbeauty";
    let args: Vec<&str> = cmdline
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .filter_map(|s| std::str::from_utf8(s).ok())
        .collect();
    if args.is_empty() {
        return display.to_string();
    }
    let role = if args.contains(&"--notif-surface") {
        "notifs"
    } else if args.contains(&"--overlay") {
        "overlay"
    } else if args.contains(&"--lockscreen") || args.contains(&"--lockscreen-instance") {
        "lock"
    } else if args.contains(&"--annotator-session")
        || args.contains(&"--screenshot")
        || args.contains(&"--freeze-fragment")
    {
        "shot"
    } else if args.contains(&"--tray-context-menu") {
        "tray"
    } else if args.contains(&"--clipboard-ingest") {
        "ingest"
    } else if args.contains(&"--audio-daemon") {
        "music"
    } else {
        "bar"
    };
    format!("{} ({})", display, role)
}

fn label_moonbeauty_role(pid: u32, name: &str) -> String {
    if name != "moonbeauty" {
        return name.to_string();
    }
    let Ok(bytes) = fs::read(format!("/proc/{}/cmdline", pid)) else {
        return name.to_string();
    };
    label_moonbeauty_from_cmdline(name, &bytes)
}

fn read_proc_ram_bytes(proc_dir: &Path, use_pss: bool) -> Option<u64> {
    if use_pss {
        if let Ok(rollup) = fs::read_to_string(proc_dir.join("smaps_rollup")) {
            for line in rollup.lines() {
                if let Some(rest) = line.strip_prefix("Pss:") {
                    if let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                    {
                        return Some(kb * 1024);
                    }
                }
            }
        }
    }
    let statm = fs::read_to_string(proc_dir.join("statm")).ok()?;
    let rss_pages = statm.split_whitespace().nth(1)?.parse::<u64>().ok()?;
    #[allow(unsafe_code)]
    let page_size = {
        static PAGE_SIZE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        *PAGE_SIZE.get_or_init(|| {
            let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
            if size > 0 {
                size as u64
            } else {
                4096
            }
        })
    };
    Some(rss_pages * page_size)
}

mod battery;
mod cpu;
mod gpu_detect;
mod gpu_metrics;
mod net;
mod procs;

#[cfg(test)]
mod tests;
