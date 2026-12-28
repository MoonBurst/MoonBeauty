//! Music backend: native local player, MPRIS D-Bus client, and the
//! player-cycling state machine that picks between them.

pub mod cycle;
pub mod local;
pub(crate) mod mp4_faststart;
pub mod mpris;

pub use cycle::{press, MusicCycleState, MusicSources, PlayerKind, PressOutcome};
pub use local::LocalMusicBackend;
pub use mpris::{MprisBackend, MprisTrack};

/// True when a local search result batch still belongs to the query in the
/// search field. Case and spaces around the query do not change the search.
pub fn search_query_matches(in_flight: &str, current: &str) -> bool {
    in_flight.trim().to_lowercase() == current.trim().to_lowercase()
}

/// Show a local search result batch, unless the field moved on to another
/// query while the search was running. A selection that is still in range
/// stays; one past the new end goes to the last hit.
pub fn accept_search_results(
    current_query: &str,
    results: &mut Vec<(String, String)>,
    selected_idx: &mut usize,
    query: &str,
    new_results: Vec<(String, String)>,
) -> bool {
    if !search_query_matches(query, current_query) {
        return false;
    }
    *results = new_results;
    *selected_idx = (*selected_idx).min(results.len().saturating_sub(1));
    true
}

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

async fn dispatch_transport(
    local: impl std::future::Future<Output = ()>,
    mpris: impl std::future::Future<Output = ()>,
) {
    let (_, src) = poll_track().await;
    match src {
        TrackSource::Local => local.await,
        TrackSource::Mpris => {
            mpris.await;
            MprisBackend::clear_cache();
        }
        TrackSource::None => {}
    }
}

pub async fn toggle_play_pause() {
    dispatch_transport(
        LocalMusicBackend::toggle_play_pause(),
        MprisBackend::toggle_play_pause(),
    )
    .await;
}

pub async fn next_track() {
    dispatch_transport(LocalMusicBackend::next(), MprisBackend::next()).await;
}

pub async fn previous_track() {
    dispatch_transport(LocalMusicBackend::previous(), MprisBackend::previous()).await;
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

async fn poll_after(action: impl std::future::Future<Output = ()>) -> Option<MprisTrack> {
    action.await;
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    clear_caches_and_poll().await
}

pub async fn seek_and_poll(secs: f64) -> Option<MprisTrack> {
    poll_after(async move {
        let _ = MprisBackend::set_position(secs).await;
        let _ = LocalMusicBackend::seek(secs).await;
    })
    .await
}

pub async fn set_volume_and_poll(vol: u8) -> Option<MprisTrack> {
    poll_after(async move {
        let _ = MprisBackend::set_volume(vol).await;
        let _ = LocalMusicBackend::set_volume(vol).await;
    })
    .await
}

#[cfg(test)]
mod search_result_tests {
    use super::{accept_search_results, search_query_matches};

    fn hits(n: usize) -> Vec<(String, String)> {
        (0..n)
            .map(|i| (format!("Song {i}"), format!("/music/{i}.flac")))
            .collect()
    }

    #[test]
    fn stale_results_are_ignored() {
        let mut results = hits(2);
        let mut selected = 1;
        let applied = accept_search_results("new", &mut results, &mut selected, "old", hits(5));
        assert!(!applied);
        assert_eq!(results.len(), 2);
        assert_eq!(selected, 1);
    }

    #[test]
    fn matching_results_keep_a_valid_selection() {
        let mut results = Vec::new();
        let mut selected = 2;
        let applied = accept_search_results("rock", &mut results, &mut selected, " rock ", hits(5));
        assert!(applied);
        assert_eq!(results.len(), 5);
        assert_eq!(selected, 2);
    }

    #[test]
    fn selection_is_clamped_to_a_shorter_list() {
        let mut results = hits(5);
        let mut selected = 4;
        let applied = accept_search_results("rock", &mut results, &mut selected, "Rock", hits(2));
        assert!(applied);
        assert_eq!(results.len(), 2);
        assert_eq!(selected, 1);
    }

    #[test]
    fn empty_results_reset_selection_to_zero() {
        let mut results = hits(3);
        let mut selected = 2;
        assert!(accept_search_results(
            "x",
            &mut results,
            &mut selected,
            "x",
            Vec::new()
        ));
        assert!(results.is_empty());
        assert_eq!(selected, 0);
    }

    #[test]
    fn query_match_ignores_case_and_outer_spaces() {
        assert!(search_query_matches(" Rock ", "rock"));
        assert!(!search_query_matches("rock", "rocks"));
    }
}
