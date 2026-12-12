//! Cached settings reads keyed by the signatures of the settings and
//! friend-profile files.

use std::fs;
use std::path::Path;

use super::ShellSettings;

pub(super) type FileSig = Option<(Option<std::time::SystemTime>, u64, u64)>;

pub(super) fn file_sig(path: &Path) -> FileSig {
    use std::os::unix::fs::MetadataExt as _;
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.ino(), meta.len()))
}

/// One parsed settings file (and its friend-profile file), keyed by the
/// signatures of both. Any change to either file invalidates the entry.
#[derive(Default)]
pub(super) struct SettingsCache(Option<((FileSig, FileSig), ShellSettings)>);

pub(super) type SettingsCacheHandle = std::sync::Mutex<SettingsCache>;

impl SettingsCache {
    pub(super) fn get(&self, sigs: (FileSig, FileSig)) -> Option<ShellSettings> {
        match &self.0 {
            Some((cached_sigs, cached)) if *cached_sigs == sigs => Some(cached.clone()),
            _ => None,
        }
    }

    pub(super) fn store(&mut self, sigs: (FileSig, FileSig), settings: ShellSettings) {
        self.0 = Some((sigs, settings));
    }

    pub(super) fn clear(&mut self) {
        self.0 = None;
    }
}

pub(super) fn settings_cache() -> &'static SettingsCacheHandle {
    static CACHE: std::sync::OnceLock<SettingsCacheHandle> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| SettingsCacheHandle::new(SettingsCache::default()))
}

pub(super) fn invalidate_settings_cache() {
    lock_cache(settings_cache()).clear();
}

/// A poisoned lock still holds a usable cache, so recover the guard rather than
/// silently skipping the cache (and re-reading the files forever).
pub(super) fn lock_cache(cache: &SettingsCacheHandle) -> std::sync::MutexGuard<'_, SettingsCache> {
    cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
