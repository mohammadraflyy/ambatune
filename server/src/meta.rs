use std::time::Duration;

use serde::Deserialize;
use shared::SongMeta;

use crate::lyrics::{channel_artist, clean};

/// Music videos run longer than the album cut (intros, outros); beyond this it is another recording.
const DURATION_SLACK: f64 = 60.0;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub artist_name: String,
    pub track_name: String,
    pub collection_name: Option<String>,
    pub track_time_millis: Option<u64>,
    pub artwork_url100: Option<String>,
}

#[derive(Deserialize)]
struct SearchReply {
    results: Vec<Hit>,
}

/// Lowercase letters and digits only, so punctuation and spacing differences don't matter.
pub(crate) fn normalize(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Best catalogue hit whose artist appears in the title or channel and whose song appears in the title.
pub fn pick(hits: &[Hit], title: &str, channel: &str, duration: Option<f64>) -> Option<SongMeta> {
    let in_title = normalize(title);
    let in_either = normalize(&format!("{title} {channel}"));
    hits.iter()
        .filter(|h| {
            let artist = normalize(&h.artist_name);
            let song = normalize(&clean(&h.track_name));
            !artist.is_empty() && !song.is_empty() && in_either.contains(&artist) && in_title.contains(&song)
        })
        .filter_map(|h| {
            let off = match (duration, h.track_time_millis) {
                (Some(d), Some(ms)) => (ms as f64 / 1000.0 - d).abs(),
                _ => DURATION_SLACK,
            };
            (off <= DURATION_SLACK).then_some((off, h))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, h)| SongMeta {
            song: h.track_name.clone(),
            artist: h.artist_name.clone(),
            album: h.collection_name.clone(),
            artwork: h.artwork_url100.as_ref().map(|u| u.replace("100x100", "512x512")),
        })
}

async fn search(http: &reqwest::Client, term: &str) -> Result<Vec<Hit>, String> {
    let url = reqwest::Url::parse_with_params(
        "https://itunes.apple.com/search",
        &[("entity", "song"), ("limit", "5"), ("country", "id"), ("term", term)],
    )
    .map_err(|e| e.to_string())?;
    let resp = http
        .get(url)
        .header(reqwest::header::USER_AGENT, "ambatune/0.1 (personal music player)")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("itunes: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("itunes returned {}", resp.status()));
    }
    let body = resp.bytes().await.map_err(|e| format!("itunes: {e}"))?;
    serde_json::from_slice::<SearchReply>(&body)
        .map(|r| r.results)
        .map_err(|e| format!("itunes: {e}"))
}

/// Tries the whole title first, then each side of "A - B" with the channel, since either side may be the artist.
pub async fn fetch(
    http: &reqwest::Client,
    title: &str,
    channel: &str,
    duration: Option<f64>,
) -> Result<Option<SongMeta>, String> {
    let cleaned = clean(title);
    let by_channel = channel_artist(channel);
    let mut terms = vec![cleaned.replace([' ', '-', '–', '—'], " ")];
    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = title.split_once(sep) {
            terms.push(format!("{} {by_channel}", clean(left)));
            terms.push(format!("{} {by_channel}", clean(right)));
            break;
        }
    }
    for term in terms {
        let term = term.split_whitespace().collect::<Vec<_>>().join(" ");
        if term.is_empty() {
            continue;
        }
        if let Some(found) = pick(&search(http, &term).await?, title, channel, duration) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(artist: &str, track: &str, secs: u64) -> Hit {
        Hit {
            artist_name: artist.into(),
            track_name: track.into(),
            collection_name: Some("Album".into()),
            track_time_millis: Some(secs * 1000),
            artwork_url100: Some("https://x/100x100bb.jpg".into()),
        }
    }

    #[test]
    fn matches_artist_first_title() {
        let hits = [hit("Tulus", "Hati-Hati di Jalan", 242)];
        let m = pick(&hits, "TULUS - Hati-Hati di Jalan (Official Music Video)", "Tulus", Some(262.0)).unwrap();
        assert_eq!((m.artist.as_str(), m.song.as_str()), ("Tulus", "Hati-Hati di Jalan"));
        assert_eq!(m.artwork.as_deref(), Some("https://x/512x512bb.jpg"));
    }

    #[test]
    fn matches_song_first_title_via_channel() {
        let hits = [hit("Raim Laode", "Lesung Pipi", 226)];
        let m = pick(&hits, "Lesung Pipi - Rhyme Loud (Video Lyrics)", "Raim Laode", Some(226.0)).unwrap();
        assert_eq!((m.artist.as_str(), m.song.as_str()), ("Raim Laode", "Lesung Pipi"));
    }

    #[test]
    fn rejects_wrong_artist_and_far_durations() {
        let hits = [hit("Someone Else", "Hati-Hati di Jalan", 243), hit("Tulus", "Hati-Hati di Jalan", 400)];
        assert!(pick(&hits, "Hati-Hati di Jalan - Tulus | Lirik Lagu", "Indolirik", Some(243.0)).is_none());
    }

    #[test]
    fn prefers_closest_duration() {
        let hits = [hit("Tulus", "Monokrom", 300), hit("Tulus", "Monokrom (Live)", 250)];
        let m = pick(&hits, "TULUS - Monokrom (Official Lyric Video)", "Tulus", Some(245.0)).unwrap();
        assert_eq!(m.song, "Monokrom (Live)");
    }
}
