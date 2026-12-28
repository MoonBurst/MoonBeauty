pub mod audio;
pub mod clock;
pub mod custom;
pub mod email;
pub mod music;
pub mod system;

pub use audio::{
    play_alarm_sound, resolve_alarm_sound_path, stop_alarm_sound, AudioBackend, AudioStatus,
};
pub use clock::{CalendarViewData, ClockBackend, WorldZoneColumn};
pub use custom::CustomModuleStatus;
pub use music::{
    poll_track, press, LocalMusicBackend, MprisBackend, MprisTrack, MusicCycleState, MusicSources,
    PlayerKind, PressOutcome, TrackSource,
};
pub use system::{
    BatteryMetrics, CpuMetrics, GpuInfo, GpuMetrics, NetMetrics, RamMetrics, SystemCollector,
};

pub mod telemetry;
pub use telemetry::UnifiedTelemetry;
pub mod unified;
