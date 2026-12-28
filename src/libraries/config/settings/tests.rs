//! Settings parsing, defaults and cache behaviour.

use super::cache::{SettingsCache, SettingsCacheHandle};
use super::friends::{default_profile_color, migrate_friend_profiles};
use super::*;

/// `ShellSettings::default()` still reads `friend_profiles` from disk, so it
/// is cleared before comparing; everything else must be identical to a
/// machine with no config file.
fn parsed(json: &str) -> ShellSettings {
    let mut settings: ShellSettings = serde_json::from_str(json).expect("parse settings");
    settings.friend_profiles.clear();
    settings
}

fn defaults() -> ShellSettings {
    let mut settings = ShellSettings::default();
    settings.friend_profiles.clear();
    settings
}

fn value(settings: &ShellSettings) -> serde_json::Value {
    serde_json::to_value(settings).expect("serialize settings")
}

#[test]
fn empty_config_behaves_like_a_missing_config() {
    assert_eq!(value(&parsed("{}")), value(&defaults()));
}

#[test]
fn flattened_groups_keep_flat_json_keys() {
    let v = value(&ShellSettings::default());
    assert!(v.get("bar_height").is_some());
    assert!(v.get("notif_corner").is_some());
    assert!(v.get("bar").is_none());
    assert!(v.get("notifications").is_none());
}

#[test]
fn notification_excluded_list_matches_app_and_desktop_entry() {
    let settings = parsed(r#"{"notif_excluded": "greenclip, copyq, org.gnome.Nautilus"}"#);
    let notifications = &settings.notifications;
    assert!(notifications.is_app_excluded("greenclip", None));
    assert!(notifications.is_app_excluded("CopyQ", None));
    assert!(notifications.is_app_excluded("Some App", Some("ORG.GNOME.NAUTILUS")));
    assert!(!notifications.is_app_excluded("firefox", None));
    assert!(!notifications.is_app_excluded("", None));
}

#[test]
fn an_empty_excluded_list_does_not_filter_anything() {
    let settings = parsed(r#"{"notif_excluded": " , "}"#);
    assert!(!settings.notifications.is_app_excluded("greenclip", None));
    assert!(defaults().notifications.is_app_excluded("copyq", None));
}

#[test]
fn unknown_keys_are_ignored() {
    assert_eq!(
        value(&parsed(r#"{"a_field_from_the_future": 3}"#)),
        value(&defaults())
    );
}

#[test]
fn partial_config_keeps_bar_and_second_gpu_defaults() {
    let settings = parsed(r#"{"bar_height": 46}"#);
    assert_eq!(settings.bar.bar_height, 46);
    assert_eq!(settings.modules.bar_left, default_bar_left());
    assert_eq!(settings.modules.bar_center, default_bar_center());
    assert_eq!(settings.modules.bar_right, default_bar_right());
    // The second GPU's thresholds are deliberately tighter than gpu0's,
    // and a file without a "gpu1" block must still get them.
    assert_eq!(settings.hardware.gpu1.temp_warn, 65);
    assert_eq!(settings.hardware.gpu1.temp_danger, 75);
    assert_eq!(settings.hardware.gpu1.vram_warn, 1);
    assert_eq!(settings.hardware.gpu1.vram_danger, 0);
    assert!(settings.is_capsule_active("clock"));
}

#[test]
fn legacy_camel_case_keys_still_load() {
    let settings = parsed(
        r#"{"barHeight": 46, "globalFontSize": 21, "notifCorner": "bottom-left", "visibleCapsules": {"clock": false}}"#,
    );
    assert_eq!(settings.bar.bar_height, 46);
    assert_eq!(settings.bar.global_font_size, 21);
    assert_eq!(settings.notifications.notif_corner, "bottom-left");
    assert!(!settings.is_capsule_active("clock"));
    assert!(settings.is_capsule_active("cpu"));
}

#[test]
fn a_saved_file_loads_back_unchanged() {
    let original = value(&defaults());
    let reloaded: ShellSettings =
        serde_json::from_value(original.clone()).expect("reload serialized settings");
    assert_eq!(value(&reloaded), original);
}

#[test]
fn custom_test_cycle_splits_text_and_image_items() {
    let items = parse_test_cycle(" Hello | image:~/pics/a.png | img:/tmp/b.svg |  | world ");
    assert_eq!(
        items,
        vec![
            CustomTestItem::Text("Hello".into()),
            CustomTestItem::Image("~/pics/a.png".into()),
            CustomTestItem::Image("/tmp/b.svg".into()),
            CustomTestItem::Text("world".into()),
        ]
    );
    assert!(parse_test_cycle("  |  ").is_empty());
    assert!(parse_test_cycle("image:   ").is_empty());
}

#[test]
fn old_custom_modules_load_without_a_test_cycle() {
    let settings = parsed(r#"{"custom_modules":[{"id":"custom:x","name":"X"}]}"#);
    let module = &settings.modules.custom_modules[0];
    assert_eq!(module.test_cycle, "");
    assert!(!module.span_rows);
    assert!(module.test_cycle_items().is_empty());
}

#[test]
fn builtin_modules_default_to_one_row_and_can_span_both() {
    let mut settings = parsed(
        r#"{"bar_bottom":["clock"],"bar_bottom_align":{"clock":"left"}}"#,
    );
    assert!(!settings.module_spans_rows("clock"));
    settings.set_module_spans_rows("clock", true);
    assert!(settings.module_spans_rows("clock"));
    let round: ShellSettings = serde_json::from_value(value(&settings)).expect("reload");
    assert!(round.module_spans_rows("clock"));
    settings.set_module_spans_rows("clock", false);
    assert!(!settings.module_spans_rows("clock"));
}

fn profile(readout: Option<&str>, rules: &[&str]) -> FriendProfile {
    FriendProfile {
        name: "Ana".into(),
        summary: "Ana".into(),
        color: default_profile_color(),
        sound: false,
        sound_path: None,
        tts: false,
        read_body: false,
        default_readout: readout.map(str::to_string),
        content_rules: rules
            .iter()
            .map(|pattern| ContentRule {
                pattern: (*pattern).into(),
                readout: "{name} pinged".into(),
                sound_path: None,
            })
            .collect(),
    }
}

#[test]
fn saved_settings_do_not_embed_friend_profiles() {
    let mut settings = defaults();
    settings.friend_profiles = vec![profile(None, &[])];
    assert!(value(&settings).get("friend_profiles").is_none());
}

#[test]
fn migration_repairs_leaked_readout_placeholders() {
    let mut profiles = vec![
        profile(Some("a new voice message from {sender}"), &[]),
        profile(Some("{summary}: {body}"), &[]),
    ];
    migrate_friend_profiles(&mut profiles);
    assert_eq!(
        profiles[0].default_readout.as_deref(),
        Some("Message from {name}")
    );
    assert_eq!(
        profiles[1].default_readout.as_deref(),
        Some("Message from {name}")
    );
}

#[test]
fn migration_adds_the_logged_in_rule_exactly_once() {
    let mut profiles = vec![profile(None, &["hello"])];
    migrate_friend_profiles(&mut profiles);
    migrate_friend_profiles(&mut profiles);
    let logged_in: Vec<&ContentRule> = profiles[0]
        .content_rules
        .iter()
        .filter(|rule| rule.pattern.to_lowercase().contains("logged in"))
        .collect();
    assert_eq!(
        logged_in.len(),
        1,
        "the rule must not accumulate on every load"
    );
    assert_eq!(logged_in[0].readout, "{name} has logged in");
    assert!(profiles[0]
        .content_rules
        .iter()
        .any(|rule| rule.pattern == "hello"));
}

#[test]
fn migration_keeps_a_readout_that_is_already_right() {
    let mut profiles = vec![profile(Some("Message from {name}"), &["logged in"])];
    migrate_friend_profiles(&mut profiles);
    assert_eq!(
        profiles[0].default_readout.as_deref(),
        Some("Message from {name}")
    );
    assert_eq!(profiles[0].content_rules.len(), 1);
}

/// Scratch directory standing in for the config and data dirs, so the real
/// `load_from_paths` file path can be exercised without touching either.
struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "mbs-settings-test-{tag}-{}",
            crate::libraries::process::random_token()
        ));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        Self { dir }
    }

    fn settings(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    fn profiles(&self) -> PathBuf {
        self.dir.join("friend_profiles.json")
    }

    fn write(&self, path: &Path, contents: &str) {
        std::fs::write(path, contents).expect("write scratch file");
    }

    fn load(&self) -> ShellSettings {
        ShellSettings::load_from_paths(&self.settings(), &self.profiles())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn missing_files_load_as_defaults() {
    let scratch = Scratch::new("missing");
    let loaded = scratch.load();
    assert!(loaded.friend_profiles.is_empty());
    assert_eq!(value(&loaded), value(&defaults()));
    // Nothing to quarantine: a fresh install must not leave a backup behind.
    assert!(!scratch.dir.join("settings.json.corrupt").exists());
}

#[test]
fn unreadable_settings_are_moved_aside_instead_of_overwritten() {
    let scratch = Scratch::new("corrupt");
    scratch.write(&scratch.settings(), "{ not json");

    let loaded = scratch.load();
    assert_eq!(value(&loaded), value(&defaults()));
    assert!(
        !scratch.settings().exists(),
        "the unreadable file must be out of the way of the next save"
    );
    let backup = scratch.dir.join("settings.json.corrupt");
    assert_eq!(
        std::fs::read_to_string(&backup).expect("quarantined settings content"),
        "{ not json"
    );
}

#[test]
fn settings_that_only_exceed_the_size_cap_are_also_quarantined() {
    let scratch = Scratch::new("oversized");
    // A valid document, but past the 2 MB read cap.
    let mut padding = String::from("{\"bar_height\": 46, \"pad\": \"");
    padding.push_str(&"x".repeat(2 * 1024 * 1024 + 64));
    padding.push_str("\"}");
    scratch.write(&scratch.settings(), &padding);

    let loaded = scratch.load();
    assert_eq!(value(&loaded), value(&defaults()));
    assert!(scratch.dir.join("settings.json.corrupt").exists());
}

#[test]
fn settings_values_win_and_disk_profiles_replace_embedded_ones() {
    let scratch = Scratch::new("precedence");
    scratch.write(
        &scratch.settings(),
        r#"{"bar_height": 46, "friend_profiles": [{"name": "Embedded"}]}"#,
    );
    scratch.write(
        &scratch.profiles(),
        r#"[{"name": "Disk", "default_readout": "a new voice message from {sender}"}]"#,
    );
    let loaded = scratch.load();
    assert_eq!(loaded.bar.bar_height, 46);
    assert_eq!(loaded.friend_profiles.len(), 1);
    assert_eq!(loaded.friend_profiles[0].name, "Disk");
    // Loaded through the same path, so the migration must have run.
    assert_eq!(
        loaded.friend_profiles[0].default_readout.as_deref(),
        Some("Message from {name}")
    );
    assert!(loaded.friend_profiles[0]
        .content_rules
        .iter()
        .any(|rule| rule.pattern.contains("logged in")));
}

#[test]
fn empty_profiles_file_keeps_the_profiles_embedded_in_settings() {
    let scratch = Scratch::new("embedded");
    scratch.write(
        &scratch.settings(),
        r#"{"friend_profiles": [{"name": "Embedded"}]}"#,
    );
    scratch.write(&scratch.profiles(), "[]");
    let loaded = scratch.load();
    assert_eq!(loaded.friend_profiles.len(), 1);
    assert_eq!(loaded.friend_profiles[0].name, "Embedded");
}

#[test]
fn profiles_are_migrated_without_a_settings_file() {
    let scratch = Scratch::new("no-settings");
    scratch.write(
        &scratch.profiles(),
        r#"[{"name": "Ana", "default_readout": "{summary}: {body}"}]"#,
    );
    let loaded = scratch.load();
    assert_eq!(loaded.modules.bar_left, default_bar_left());
    assert_eq!(
        loaded.friend_profiles[0].default_readout.as_deref(),
        Some("Message from {name}")
    );
    assert_eq!(loaded.friend_profiles[0].content_rules.len(), 1);
}

#[test]
fn unreadable_settings_file_falls_back_to_defaults() {
    let scratch = Scratch::new("corrupt");
    scratch.write(&scratch.settings(), "{ this is not json");
    scratch.write(&scratch.profiles(), r#"[{"name": "Ana"}]"#);
    let loaded = scratch.load();
    assert_eq!(loaded.bar.bar_height, default_bar_height());
    assert_eq!(loaded.hardware.gpu1.temp_warn, 65);
    assert_eq!(loaded.friend_profiles.len(), 1);
    assert_eq!(loaded.friend_profiles[0].name, "Ana");
}

fn scratch_cache() -> SettingsCacheHandle {
    SettingsCacheHandle::new(SettingsCache::default())
}

fn load_cached(cache: &SettingsCacheHandle, scratch: &Scratch) -> ShellSettings {
    ShellSettings::load_with_cache(cache, &scratch.settings(), &scratch.profiles())
}

/// Replace a file's contents without changing its signature (mtime, inode,
/// length), to prove a load came from the cache rather than the disk.
fn overwrite_keeping_sig(path: &Path, contents: &str) {
    let mtime = std::fs::metadata(path)
        .expect("stat before overwrite")
        .modified()
        .expect("mtime before overwrite");
    std::fs::write(path, contents).expect("overwrite scratch file");
    std::fs::File::options()
        .write(true)
        .open(path)
        .expect("reopen scratch file")
        .set_modified(mtime)
        .expect("restore mtime");
}

#[test]
fn cache_serves_the_previous_load_while_the_signature_is_unchanged() {
    let scratch = Scratch::new("cache-hit");
    let cache = scratch_cache();
    scratch.write(&scratch.settings(), r#"{"bar_height": 44}"#);
    assert_eq!(load_cached(&cache, &scratch).bar.bar_height, 44);

    overwrite_keeping_sig(&scratch.settings(), r#"{"bar_height": 46}"#);
    assert_eq!(
        load_cached(&cache, &scratch).bar.bar_height,
        44,
        "an unchanged signature must be answered from the cache"
    );
}

#[test]
fn cache_rereads_when_the_settings_file_changes() {
    let scratch = Scratch::new("cache-miss");
    let cache = scratch_cache();
    scratch.write(&scratch.settings(), r#"{"bar_height": 44}"#);
    assert_eq!(load_cached(&cache, &scratch).bar.bar_height, 44);

    scratch.write(&scratch.settings(), r#"{"bar_height": 460}"#);
    assert_eq!(load_cached(&cache, &scratch).bar.bar_height, 460);
}

#[test]
fn cache_rereads_when_the_profiles_file_changes() {
    let scratch = Scratch::new("cache-profiles");
    let cache = scratch_cache();
    scratch.write(
        &scratch.settings(),
        r#"{"friend_profiles": [{"name": "Embedded"}]}"#,
    );
    assert_eq!(
        load_cached(&cache, &scratch).friend_profiles[0].name,
        "Embedded"
    );

    // Creating friend_profiles.json alone must invalidate the entry.
    scratch.write(&scratch.profiles(), r#"[{"name": "Added"}]"#);
    assert_eq!(
        load_cached(&cache, &scratch).friend_profiles[0].name,
        "Added"
    );
}

#[test]
fn clearing_the_cache_forces_a_reread() {
    let scratch = Scratch::new("cache-clear");
    let cache = scratch_cache();
    scratch.write(&scratch.settings(), r#"{"bar_height": 44}"#);
    assert_eq!(load_cached(&cache, &scratch).bar.bar_height, 44);

    overwrite_keeping_sig(&scratch.settings(), r#"{"bar_height": 46}"#);
    // What `save` does after writing.
    lock_cache(&cache).clear();
    assert_eq!(load_cached(&cache, &scratch).bar.bar_height, 46);
}

#[test]
fn cpu_thresholds_warn_below_danger() {
    let settings = ShellSettings::default();
    assert!(settings.hardware.cpu_temp_warn < settings.hardware.cpu_temp_danger);
    assert!(settings.hardware.cpu_usage_warn < settings.hardware.cpu_usage_danger);
    // RAM thresholds are both free-GiB floors (danger is the lower bound).
    assert!(settings.hardware.ram_warn_gib > 0 && settings.hardware.ram_danger_gib > 0);
    assert!(settings.bar.bar_height > 0 && settings.bar.global_font_size > 0);
}
