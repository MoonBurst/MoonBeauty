use super::*;

impl SystemCollector {
    /// Enumerate GPUs via /sys/class/drm (fallback when lspci is unavailable).
    fn list_gpus_via_sysfs() -> Vec<GpuInfo> {
        let mut gpus = Vec::new();
        let drm_dir = match std::fs::read_dir("/sys/class/drm") {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[gpu-detect] cannot read /sys/class/drm: {}", e);
                return gpus;
            }
        };
        let mut seen_pci: std::collections::HashSet<String> = std::collections::HashSet::new();
        for entry in drm_dir.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let card_id = name.clone();
            let uevent_path = entry.path().join("device/uevent");
            let uevent = match std::fs::read_to_string(&uevent_path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let mut pci_id = String::new();
            let mut pci_addr = String::new();
            for line in uevent.lines() {
                if let Some(v) = line.strip_prefix("PCI_ID=") {
                    pci_id = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("PCI_SLOT_NAME=") {
                    pci_addr = v.trim().to_string();
                }
            }
            if pci_id.is_empty() || !seen_pci.insert(pci_addr.clone()) {
                continue;
            }
            let is_nvidia = pci_id.to_lowercase().starts_with("10de:");
            let name = pci_id_to_name(&pci_id)
                .map(short_gpu_name)
                .unwrap_or_else(|| format!("GPU {}", card_id));
            let nv_idx: u32 = gpus.iter().filter(|g| g.is_nvidia).count() as u32;
            crate::dbg_log!(
                "[gpu-detect] sysfs: {} pci={} pci_id={} name={}",
                card_id,
                pci_addr,
                pci_id,
                name
            );
            gpus.push(GpuInfo {
                card_id,
                pci_addr,
                name,
                is_nvidia,
                nv_index: if is_nvidia { nv_idx } else { 0 },
            });
        }
        gpus.sort_by(|a, b| a.card_id.cmp(&b.card_id));
        gpus
    }

    /// Every GPU this machine has, detected once per process.
    ///
    /// Detection shells out to `lspci` and scans /sys, and callers ask for it
    /// on bar start, on every Settings → Hardware open and on every GPU
    /// tooltip; the hardware cannot change under a running bar, so the cost
    /// belongs in a process-wide cache.
    /// Every GPU this machine has, detected once per process.
    ///
    /// Detection shells out to `lspci` and scans /sys, and callers ask for it
    /// on bar start, on every Settings → Hardware open and on every GPU
    /// tooltip; the hardware cannot change under a running bar, so the cost
    /// belongs in a process-wide cache.
    pub fn list_gpus_sync() -> Vec<GpuInfo> {
        static CACHE: std::sync::OnceLock<Vec<GpuInfo>> = std::sync::OnceLock::new();
        CACHE.get_or_init(Self::detect_gpus).clone()
    }

    fn detect_gpus() -> Vec<GpuInfo> {
        let mut gpus: Vec<GpuInfo> = Vec::new();
        let mut seen_pci = std::collections::HashSet::new();

        if let Ok(out) = std::process::Command::new("lspci")
            .args(["-D", "-mm"])
            .output()
        {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    if !(line.contains("VGA compatible controller")
                        || line.contains("3D controller")
                        || line.contains("Display controller"))
                    {
                        continue;
                    }
                    let parts: Vec<&str> = line.split('"').collect();
                    if parts.len() < 6 {
                        continue;
                    }
                    let pci_addr = parts[0].trim().to_string();
                    if !seen_pci.insert(pci_addr.clone()) {
                        continue;
                    }
                    let vendor = parts[3].trim();
                    let device = parts[5].trim();
                    let is_nv = vendor.contains("NVIDIA");

                    let nv_idx: u32 = gpus.iter().filter(|g| g.is_nvidia).count() as u32;

                    let card_id = find_drm_card_for_pci(&pci_addr).unwrap_or_else(|| {
                        if is_nv {
                            format!("nvidia{}", nv_idx)
                        } else {
                            pci_addr.clone()
                        }
                    });

                    let name = short_gpu_name(
                        &pci_id_to_name_from_addr(&pci_addr)
                            .unwrap_or_else(|| clean_gpu_name(device)),
                    );

                    gpus.push(GpuInfo {
                        card_id,
                        pci_addr,
                        name,
                        is_nvidia: is_nv,
                        nv_index: if is_nv { nv_idx } else { 0 },
                    });
                }
            }
        }

        if gpus.is_empty() {
            crate::dbg_log!("[gpu-detect] lspci returned no GPUs; falling back to /sys/class/drm");
            gpus = Self::list_gpus_via_sysfs();
        }

        if gpus.is_empty() {
            gpus.push(GpuInfo {
                card_id: "card0".to_string(),
                pci_addr: String::new(),
                name: "GPU".to_string(),
                is_nvidia: false,
                nv_index: 0,
            });
        }

        gpus
    }

}

pub(super) fn clean_gpu_name(raw: &str) -> String {
    // lspci -vmm can output "Navi 31 [Radeon RX 7900 XT/7900 XTX/7900 GRE/7900M]"
    // for cards that share a PCI ID. In that case there is no way to know which
    // model without the subsystem ID, so we fall back to the codename.
    let t = raw.trim();
    if let Some(start) = t.rfind('[') {
        if let Some(end_rel) = t[start..].find(']') {
            let inner = t[start + 1..start + end_rel].trim();
            if inner.contains('/') {
                return t[..start].trim().to_string();
            }
            if !inner.is_empty() {
                return inner.to_string();
            }
        }
    }
    t.to_string()
}

// ── GPU name cache ──────────────────────────────────────────────────
// Cache the lspci-resolved model names so we only spawn lspci once per
// card, not on every hardware poll.

pub(super) fn resolve_gpu_name_sync_cached(card_id: &str) -> String {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        if let Ok(g) = cache.lock() {
            if let Some(n) = g.get(card_id) {
                return n.clone();
            }
        }
    }
    let gpus = SystemCollector::list_gpus_sync();
    let mut result = card_id.to_uppercase();
    if let Ok(mut g) = cache.lock() {
        for info in gpus {
            g.insert(info.card_id.clone(), info.name.clone());
        }
        if let Some(n) = g.get(card_id) {
            result = n.clone();
        }
    }
    result
}

/// Find the /sys/class/drm/cardN node that owns a given PCI address.
pub(super) fn find_drm_card_for_pci(pci_addr: &str) -> Option<String> {
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let n = entry.file_name().to_string_lossy().to_string();
            if n.starts_with("card") && !n.contains('-') {
                if let Ok(link) = std::fs::read_link(format!("/sys/class/drm/{}/device", n)) {
                    if link.to_string_lossy().contains(pci_addr) {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

/// Look up a card's PCI_ID via its DRM node, then map through pci_id_to_name.
pub(super) fn pci_id_to_name_from_addr(pci_addr: &str) -> Option<String> {
    let card_id = find_drm_card_for_pci(pci_addr)?;
    let uevent =
        std::fs::read_to_string(format!("/sys/class/drm/{}/device/uevent", card_id)).ok()?;
    let pci_id = uevent
        .lines()
        .find_map(|l| l.strip_prefix("PCI_ID="))?
        .trim();
    pci_id_to_name(pci_id).map(|s| s.to_string())
}

/// Curated map of PCI IDs → exact marketing names.
/// Extend as needed. Unknown IDs fall back to lspci output.
pub(super) fn pci_id_to_name(id: &str) -> Option<&'static str> {
    match id.to_lowercase().as_str() {
        // AMD RDNA3 (7000 series)
        "1002:744c" => Some("Radeon RX 7900 XTX"),
        "1002:744a" => Some("Radeon RX 7900 XT"),
        "1002:7448" => Some("Radeon RX 7900 GRE"),
        "1002:7480" => Some("Radeon RX 7800 XT"),
        "1002:747e" => Some("Radeon RX 7800 XT"),
        "1002:7470" => Some("Radeon RX 7700 XT"),
        "1002:7483" => Some("Radeon RX 7600 XT"),
        "1002:7489" => Some("Radeon RX 7600"),
        // AMD RDNA2 (6000 series)
        "1002:73bf" => Some("Radeon RX 6900 XT"),
        "1002:73af" => Some("Radeon RX 6800 XT"),
        "1002:73a5" => Some("Radeon RX 6800"),
        "1002:73df" => Some("Radeon RX 6700 XT"),
        "1002:73ff" => Some("Radeon RX 6600 XT"),
        "1002:73ef" => Some("Radeon RX 6650 XT"),
        // AMD RDNA2 mobile / low-end (Navi 24)
        "1002:7413" => Some("Radeon RX 6500 XT"),
        "1002:743f" => Some("Radeon RX 6400"),
        "1002:7422" => Some("Radeon RX 6500M"),
        "1002:7424" => Some("Radeon RX 6300M"),
        // AMD RDNA (5000 series)
        "1002:731f" => Some("Radeon RX 5700 XT"),
        // AMD Polaris
        "1002:67df" => Some("Radeon RX 580"),
        // NVIDIA RTX 40 series
        "10de:2684" => Some("GeForce RTX 4090"),
        "10de:2704" => Some("GeForce RTX 4080"),
        "10de:2685" => Some("GeForce RTX 4080 SUPER"),
        "10de:2782" => Some("GeForce RTX 4070 Ti"),
        "10de:2786" => Some("GeForce RTX 4070 SUPER"),
        "10de:2783" => Some("GeForce RTX 4070"),
        // NVIDIA RTX 30 series
        "10de:2206" => Some("GeForce RTX 3080"),
        "10de:2204" => Some("GeForce RTX 3090"),
        "10de:2484" => Some("GeForce RTX 3070"),
        "10de:2486" => Some("GeForce RTX 3060 Ti"),
        "10de:2504" => Some("GeForce RTX 3060"),
        // NVIDIA RTX 20 series
        "10de:1e87" => Some("GeForce RTX 2080"),
        _ => None,
    }
}
