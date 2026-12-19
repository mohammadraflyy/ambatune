use std::time::Duration;

use serde::Deserialize;
use shared::{LyricLine, Lyrics};

use crate::radio::NOISE;

/// Versions within this many seconds of the video count as the same cut.
const DURATION_SLACK: f64 = 20.0;

/// Removes bracketed groups, a "| ..." tail and trailing upload noise, keeping case.
pub(crate) fn clean(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in title.split('|').next().unwrap_or("").chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            c => out.push(c),
        }
    }
    let mut s = out.trim();
    'strip: loop {
        let lower = s.to_ascii_lowercase();
        for noise in NOISE {
            let Some(rest) = lower.strip_suffix(noise) else {
                continue;
            };
            let rest = &s[..rest.len()];
            if rest.ends_with(|c: char| !c.is_alphanumeric()) {
                let trimmed = rest.trim_end_matches(|c: char| !c.is_alphanumeric());
                if !trimmed.is_empty() {
                    s = trimmed;
                    continue 'strip;
                }
            }
        }
        break;
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// (artist, track) guessed from a YouTube title, falling back to the channel as artist.
pub fn split_title(title: &str, channel: &str) -> (String, String) {
    for sep in [" - ", " – ", " — "] {
        if let Some((artist, track)) = title.split_once(sep) {
            return (clean(artist), clean(track));
        }
    }
    (channel_artist(channel), clean(title))
}

pub(crate) fn channel_artist(channel: &str) -> String {
    let mut artist = channel.trim();
    for suffix in [" - Topic", "VEVO", "Official"] {
        artist = artist.strip_suffix(suffix).unwrap_or(artist).trim();
    }
    artist.to_string()
}

fn timestamp(tag: &str) -> Option<f64> {
    let (m, s) = tag.split_once(':')?;
    if m.is_empty() || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    Some(m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?)
}

/// Parses LRC text into lines sorted by time; metadata tags are dropped. A timestamped blank
/// line becomes an empty `line` marking an instrumental break, but only when the next lyric is
/// at least `MIN_BREAK` seconds away: many files put a blank between every line for short pauses.
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(tag) = rest.strip_prefix('[') {
            let Some((tag, after)) = tag.split_once(']') else {
                break;
            };
            let Some(t) = timestamp(tag) else {
                break;
            };
            times.push(t);
            rest = after;
        }
        let line = rest.trim();
        out.extend(times.into_iter().map(|t| LyricLine {
            t,
            line: line.to_string(),
        }));
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    let next_lyric: Vec<Option<f64>> = (0..out.len())
        .map(|i| {
            out[i + 1..]
                .iter()
                .find(|l| !l.line.is_empty())
                .map(|l| l.t)
        })
        .collect();
    let mut kept: Vec<LyricLine> = Vec::with_capacity(out.len());
    for (l, next) in out.into_iter().zip(next_lyric) {
        let short_pause = next.is_some_and(|n| n - l.t < MIN_BREAK);
        let repeated_break = kept.last().is_some_and(|p| p.line.is_empty());
        if l.line.is_empty() && (short_pause || repeated_break) {
            continue;
        }
        kept.push(l);
    }
    kept
}

const MIN_BREAK: f64 = 5.0;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    duration: Option<f64>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

/// Picks the synced version closest to the video's duration, else the first plain lyrics.
pub fn pick(hits: &[Hit], duration: Option<f64>) -> Option<Lyrics> {
    let gap = |h: &Hit| match (h.duration, duration) {
        (Some(a), Some(b)) => (a - b).abs(),
        _ => f64::INFINITY,
    };
    let synced: Vec<(&Hit, Vec<LyricLine>)> = hits
        .iter()
        .filter_map(|h| {
            let lines = parse_lrc(h.synced_lyrics.as_deref()?);
            (!lines.is_empty()).then_some((h, lines))
        })
        .collect();
    let close = synced
        .iter()
        .filter(|(h, _)| gap(h) <= DURATION_SLACK)
        .min_by(|a, b| gap(a.0).total_cmp(&gap(b.0)));
    let best = close.or_else(|| synced.iter().min_by(|a, b| gap(a.0).total_cmp(&gap(b.0))));
    if let Some((h, lines)) = best {
        return Some(Lyrics {
            synced: Some(lines.clone()),
            plain: h.plain_lyrics.clone(),
        });
    }
    hits.iter()
        .filter_map(|h| h.plain_lyrics.as_deref())
        .find(|p| !p.trim().is_empty())
        .map(|p| Lyrics {
            synced: None,
            plain: Some(p.to_string()),
        })
}

async fn search(http: &reqwest::Client, params: &[(&str, &str)]) -> Result<Vec<Hit>, String> {
    let url = reqwest::Url::parse_with_params("https://lrclib.net/api/search", params)
        .map_err(|e| e.to_string())?;
    let resp = http
        .get(url)
        .header(
            reqwest::header::USER_AGENT,
            "ambatune/0.1 (personal music player)",
        )
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("lrclib: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("lrclib returned {}", resp.status()));
    }
    let body = resp.bytes().await.map_err(|e| format!("lrclib: {e}"))?;
    serde_json::from_slice(&body).map_err(|e| format!("lrclib: {e}"))
}

/// Looks the song up on LRCLIB, loosening the query until something usable turns up.
pub async fn fetch(
    http: &reqwest::Client,
    title: &str,
    channel: &str,
    duration: Option<f64>,
) -> Result<Option<Lyrics>, String> {
    let (artist, track) = split_title(title, channel);
    let both = format!("{artist} {track}");
    let cleaned = clean(title);
    // Titles like "Lesung Pipi - Rhyme Loud" put the song first and the uploader is the artist.
    let by_channel = channel_artist(channel);
    let left_with_channel = format!("{artist} {by_channel}");
    let queries: [&[(&str, &str)]; 5] = [
        &[("track_name", &track), ("artist_name", &artist)],
        &[("track_name", &artist), ("artist_name", &by_channel)],
        &[("q", both.trim())],
        &[("q", left_with_channel.trim())],
        &[("q", &cleaned)],
    ];
    for params in queries {
        if params.iter().any(|(_, v)| v.is_empty()) {
            continue;
        }
        if let Some(found) = pick(&search(http, params).await?, duration) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_with_multi_timestamps_and_metadata() {
        let lrc = "[ar:Tulus]\n[ti:Hati-Hati di Jalan]\n[length:04:02]\n\
                   [00:13.24] Perjalanan membawamu\n[00:20]\n\
                   [01:02.500][00:05.1]Chorus\n[00:30.00] Akhir";
        let lines = parse_lrc(lrc);
        let got: Vec<(f64, &str)> = lines.iter().map(|l| (l.t, l.line.as_str())).collect();
        assert_eq!(
            got,
            [
                (5.1, "Chorus"),
                (13.24, "Perjalanan membawamu"),
                (20.0, ""),
                (30.0, "Akhir"),
                (62.5, "Chorus"),
            ]
        );
    }

    #[test]
    fn drops_blank_markers_for_short_pauses() {
        let lrc = "[00:21.4]Bun
[00:29.4]
[00:31.8]Landak
[00:40]
[00:41]
[00:52.5]Pangeran
[03:00]";
        // (time, is_break): the 2.4 s pause and the duplicate break go, the long ones stay.
        let got: Vec<(f64, bool)> = parse_lrc(lrc)
            .iter()
            .map(|l| (l.t, l.line.is_empty()))
            .collect();
        assert_eq!(
            got,
            [
                (21.4, false),
                (31.8, false),
                (40.0, true),
                (52.5, false),
                (180.0, true)
            ]
        );
    }

    #[test]
    fn splits_titles_into_artist_and_track() {
        let pair = |a: &str, t: &str| (a.to_string(), t.to_string());
        assert_eq!(
            split_title("TULUS - Hati-Hati di Jalan (Official Music Video)", "Tulus"),
            pair("TULUS", "Hati-Hati di Jalan")
        );
        assert_eq!(
            split_title("Joji - Glimpse of Us", "88rising"),
            pair("Joji", "Glimpse of Us")
        );
        assert_eq!(
            split_title("Bedtime Lofi 8 hours", "Lofi Girl"),
            pair("Lofi Girl", "Bedtime Lofi 8 hours")
        );
        assert_eq!(
            split_title("Monokrom | Official Lyric Video", "TULUS - Topic"),
            pair("TULUS", "Monokrom")
        );
        assert_eq!(
            split_title("Some Song lyrics", "ArtistVEVO"),
            pair("Artist", "Some Song")
        );
    }

    #[test]
    fn picks_duration_closest_synced_version() {
        let hits: Vec<Hit> = serde_json::from_str(
            r#"[
                {"id":1,"duration":242.0,"syncedLyrics":null,"plainLyrics":"plain only"},
                {"id":2,"duration":242.0,"syncedLyrics":"[00:13.24] audio cut","plainLyrics":"a"},
                {"id":3,"duration":261.0,"syncedLyrics":"[00:31.00] video cut","plainLyrics":"v"},
                {"id":4,"duration":400.0,"syncedLyrics":"[00:01.00] live","plainLyrics":"l"}
            ]"#,
        )
        .unwrap();
        let first = |d| pick(&hits, d).unwrap().synced.unwrap()[0].line.clone();
        assert_eq!(first(Some(262.0)), "video cut");
        assert_eq!(first(Some(240.0)), "audio cut");
        assert_eq!(first(Some(380.0)), "live");

        let plain: Vec<Hit> =
            serde_json::from_str(r#"[{"duration":1.0,"syncedLyrics":null,"plainLyrics":"p"}]"#)
                .unwrap();
        assert_eq!(
            pick(&plain, Some(5.0)),
            Some(Lyrics {
                synced: None,
                plain: Some("p".into())
            })
        );
        assert_eq!(pick(&[], None), None);
    }
}
