//! Mailing address to coordinates, with OpenStreetMap's Nominatim.
//!
//! Nominatim needs no key. Its use policy asks for a User-Agent that names the
//! application and for at most one request a second, so the suggestion list and
//! the Enter lookup share one gate that keeps a full second between requests.

use serde::Deserialize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const SEARCH_URL: &str = "https://nominatim.openstreetmap.org/search";
/// The use policy asks every client to name itself.
const USER_AGENT: &str = "moonbeauty/0.1 (weather address lookup)";
/// Places a suggestion list may offer.
const SUGGEST_LIMIT: u8 = 5;
/// The policy's limit: at most one request a second.
const MIN_GAP: Duration = Duration::from_millis(1000);

/// A place that matched a typed address.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    /// What to call the place, for the confirmation line.
    pub label: String,
}

#[derive(Deserialize)]
struct Hit {
    lat: String,
    lon: String,
    #[serde(default)]
    display_name: String,
}

/// The nearest place that matches `query`.
///
/// Every failure says what went wrong in plain words: the caller shows that
/// line, and a wrong place is worse than no place.
pub async fn lookup(query: String) -> Result<Place, String> {
    let hits = search(&query, 1).await?;
    hits.into_iter()
        .next()
        .ok_or_else(|| "no place matches that address".to_string())
}

/// Up to [`SUGGEST_LIMIT`] places that match what the user has typed so far,
/// best match first.
pub async fn suggest(query: String) -> Result<Vec<Place>, String> {
    let text = query.trim();
    if text.chars().count() < 3 {
        return Ok(Vec::new());
    }
    search(text, SUGGEST_LIMIT).await
}

/// One search request. Callers never wait less than [`MIN_GAP`] apart, and a
/// failed request still counts as a request.
async fn search(text: &str, limit: u8) -> Result<Vec<Place>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type an address or a place.".into());
    }
    wait_for_slot().await;
    let url = format!(
        "{SEARCH_URL}?format=jsonv2&limit={limit}&q={}",
        encode(text)
    );
    let out = tokio::process::Command::new("curl")
        .args(["-s", "--max-time", "8", "-A", USER_AGENT, &url])
        .output()
        .await
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !out.status.success() {
        return Err("the address service did not answer".into());
    }
    // A server error or a redirect gives a body that does not parse, and the
    // parse error below is the sign of it.
    let hits: Vec<Hit> = serde_json::from_slice(&out.stdout)
        .map_err(|_| "the address service sent a bad answer".to_string())?;
    let mut places = Vec::with_capacity(hits.len());
    for hit in hits {
        let lat: f64 = hit
            .lat
            .parse()
            .map_err(|_| "the address service sent no latitude".to_string())?;
        let lon: f64 = hit
            .lon
            .parse()
            .map_err(|_| "the address service sent no longitude".to_string())?;
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err("the address service sent a place outside the world".into());
        }
        let label = if hit.display_name.is_empty() {
            text.to_string()
        } else {
            hit.display_name
        };
        places.push(Place { lat, lon, label });
    }
    Ok(places)
}

/// Wait until a request is allowed, then claim that slot.
///
/// The claim happens before the wait, so two callers never both think the gate
/// is free: the second one waits for the first one's slot to pass.
async fn wait_for_slot() {
    static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    let gate = LAST.get_or_init(|| Mutex::new(None));
    let wait = {
        let mut last = gate.lock().unwrap();
        let now = Instant::now();
        let wait = last
            .map(|at| MIN_GAP.saturating_sub(now.saturating_duration_since(at)))
            .unwrap_or_default();
        *last = Some(now + wait);
        wait
    };
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

/// Percent-encode a query. A space becomes `+`, which Nominatim accepts.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::encode;

    #[test]
    fn a_query_keeps_its_letters_and_escapes_the_rest() {
        assert_eq!(encode("Laredo"), "Laredo");
        assert_eq!(encode("Convent St 12"), "Convent+St+12");
        assert_eq!(encode("a&b=c"), "a%26b%3Dc");
        // Every byte of a letter outside ASCII is escaped, so the URL stays
        // valid whatever the user types.
        assert_eq!(encode("é"), "%C3%A9");
    }
}
