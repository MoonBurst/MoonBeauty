//! UnifiedTelemetry — aggregate snapshot for the bar's status capsules.
//!
//! Every field here is what the bar renders + what the unified capsule
//! tooltip displays. The struct is rebuilt on each hardware poll and
//! cloned into the render path.

use crate::bar::weather::WeatherData;
use crate::libraries::backend::audio::AudioStatus;
use crate::libraries::backend::music::MprisTrack;
use crate::libraries::backend::system::{
    BatteryMetrics, CpuMetrics, GpuMetrics, NetMetrics, RamMetrics,
};
use crate::libraries::backend::unified::{borg::BorgStatus, checks::UnifiedItemStatus};

#[derive(Debug, Clone, Default)]
pub struct UnifiedTelemetry {
    pub cpu: CpuMetrics,
    pub gpu: GpuMetrics,
    pub gpu_selected_idx: usize,
    pub ram: RamMetrics,
    pub net: NetMetrics,
    pub battery: BatteryMetrics,
    pub audio: AudioStatus,
    pub mic: AudioStatus,
    pub mpris: Option<MprisTrack>,
    pub weather: Option<WeatherData>,
    /// True after a weather fetch failed. The capsule shows a warning so the
    /// user can tell "no data yet" from "the fetch is failing".
    pub weather_failed: bool,
    pub borg: BorgStatus,
    pub unified_items: Vec<UnifiedItemStatus>,
    pub bar_time: String,
    pub next_alarm_epoch: Option<i64>,
    pub notify_paused: bool,
    pub notify_count: usize,
    pub custom_modules:
        std::collections::HashMap<String, crate::libraries::backend::custom::CustomModuleStatus>,
}
