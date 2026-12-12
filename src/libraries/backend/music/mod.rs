//! Music backend: native local player, MPRIS D-Bus client, and the
//! player-cycling state machine that picks between them.

pub mod cycle;
pub mod local;
pub(crate) mod mp4_faststart;
pub mod mpris;

pub use cycle::{press, MusicCycleState, MusicSources, PlayerKind, PressOutcome};
pub use local::LocalMusicBackend;
pub use mpris::{MprisBackend, MprisTrack};

/// Which backend is currently serving the music capsule's data.
/// Local player is preferred over MPRIS when both report Playing —
/// local playback is dedicated, MPRIS usually means a browser tab.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TrackSource {
    Local,
    Mpris,
    None,
}

/// Poll both the local player and MPRIS, pick a winner.
///
/// Priority:
///   1. Local playing         -> Local
///   2. MPRIS playing         -> Mpris
///   3. Local loaded          -> Local
///   4. MPRIS exists          -> Mpris
///   5. Local idle fallback   -> Local
///   6. Neither               -> None
pub async fn poll_track() -> (Option<MprisTrack>, TrackSource) {
    let local = if MusicSources::load().local {
        LocalMusicBackend::poll().await
    } else {
        None
    };
    let mpris = MprisBackend::poll().await;
    match (local, mpris) {
        (Some(m), _) if m.is_playing => (Some(m), TrackSource::Local),
        (_, Some(m)) if m.is_playing => (Some(m), TrackSource::Mpris),
        (Some(m), _) if m.url.is_some() => (Some(m), TrackSource::Local),
        (_, Some(m)) => (Some(m), TrackSource::Mpris),
        (Some(m), _) => (Some(m), TrackSource::Local),
        (None, None) => (None, TrackSource::None),
    }
}

pub async fn toggle_play_pause() {
    let (_, src) = poll_track().await;
    match src {
        TrackSource::Local => LocalMusicBackend::toggle_play_pause().await,
        TrackSource::Mpris => {
            MprisBackend::toggle_play_pause().await;
            MprisBackend::clear_cache();
        }
        TrackSource::None => {}
    }
}

pub async fn next_track() {
    let (_, src) = poll_track().await;
    match src {
        TrackSource::Local => LocalMusicBackend::next().await,
        TrackSource::Mpris => {
            MprisBackend::next().await;
            MprisBackend::clear_cache();
        }
        TrackSource::None => {}
    }
}

pub async fn previous_track() {
    let (_, src) = poll_track().await;
    match src {
        TrackSource::Local => LocalMusicBackend::previous().await,
        TrackSource::Mpris => {
            MprisBackend::previous().await;
            MprisBackend::clear_cache();
        }
        TrackSource::None => {}
    }
}

pub mod cli;

pub async fn clear_caches_and_poll() -> Option<MprisTrack> {
    MprisBackend::clear_cache();
    LocalMusicBackend::clear_cache();
    poll_track().await.0
}

pub async fn cycle_and_poll() -> Option<MprisTrack> {
    let _ =
        crate::libraries::ipc::send_client_command(crate::libraries::ipc::IpcCommand::MusicCycle)
            .await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    clear_caches_and_poll().await
}

pub async fn seek_and_poll(secs: f64) -> Option<MprisTrack> {
    let _ = MprisBackend::set_position(secs).await;
    let _ = LocalMusicBackend::seek(secs).await;
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    clear_caches_and_poll().await
}

pub async fn set_volume_and_poll(vol: u8) -> Option<MprisTrack> {
    let _ = MprisBackend::set_volume(vol).await;
    let _ = LocalMusicBackend::set_volume(vol).await;
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    clear_caches_and_poll().await
}
