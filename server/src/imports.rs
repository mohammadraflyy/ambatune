use std::sync::LazyLock;
use std::time::Duration;

use reqwest::Url;
use serde_json::Value;
use shared::{ImportSource, Track};

use crate::lyrics::{channel_artist, clean};
use crate::meta::normalize;
use crate::ytdlp;

/// Same cap as the pasted-text line limit, so one import can't run for hours.
pub const MAX_SONGS: usize = 2000;
/// Spotify embeds list at most this many tracks.
const SPOTIFY_EMBED_CAP: usize = 100;
/// Candidates scoring below this are left unmatched.
const MATCH_SCORE: i32 = 7;
/// Words marking another version of a song; penalised unless the source title has them too.
const VARIANTS: [&str; 9] = [
    "live",
    "cover",
    "karaoke",
    "remix",
    "sped up",
    "slowed",
    "8d",
    "nightcore",
    "reverb",
];
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Safari/537.36";
const MAX_PAGE_BYTES: usize = 8 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
    /// "A - B" text lines: either side may be the artist.
    pub either_way: bool,
}

#[derive(Debug, PartialEq)]
pub enum Source {
    Spotify { kind: &'static str, id: String },
    Apple(Url),
    Deezer { kind: &'static str, id: String },
    Youtube(String),
    Text(Vec<Song>),
}

impl Source {
    pub fn kind(&self) -> ImportSource {
        match self {
            Source::Spotify { .. } => ImportSource::Spotify,
            Source::Apple(_) => ImportSource::Apple,
            Source::Deezer { .. } => ImportSource::Deezer,
            Source::Youtube(_) => ImportSource::Youtube,
            Source::Text(_) => ImportSource::Text,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Reject {
    /// Not a link this server will fetch at all.
    Invalid(&'static str),
    /// A known service, but a link shape that can't be imported.
    Unsupported(&'static str),
}

pub struct Listing {
    pub title: String,
    pub songs: Vec<Song>,
    pub truncated: bool,
}

/// Only these hosts are ever fetched, including on redirects.
fn fetchable(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("open.spotify.com" | "music.apple.com" | "api.deezer.com")
        )
}

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 5 && fetchable(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .timeout(Duration::from_secs(20))
        .build()
        .expect("build import HTTP client")
});

const UNSUPPORTED_SHORT: &str =
    "short share links can't be imported; open the link and copy the full playlist or album URL";

pub fn parse_url(input: &str) -> Result<Source, Reject> {
    let input = input.trim();
    if input.len() > 2048 {
        return Err(Reject::Invalid("url must be at most 2048 characters"));
    }
    let url = Url::parse(input).map_err(|_| Reject::Invalid("url is not a valid link"))?;
    if url.scheme() != "https" {
        return Err(Reject::Invalid("url must start with https://"));
    }
    let segs: Vec<&str> = url
        .path_segments()
        .map(|s| s.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let host = url.host_str().unwrap_or("");
    match host {
        "open.spotify.com" => {
            let segs: Vec<&str> = segs
                .into_iter()
                .skip_while(|s| s.starts_with("intl-") || *s == "embed")
                .collect();
            let [kind, id, ..] = segs[..] else {
                return Err(Reject::Unsupported(
                    "not a Spotify playlist, album, artist or track link",
                ));
            };
            let kind = match kind {
                "playlist" => "playlist",
                "album" => "album",
                "track" => "track",
                // The artist's embed lists their top 10 songs.
                "artist" => "artist",
                _ => {
                    return Err(Reject::Unsupported(
                        "only Spotify playlists, albums, artists and tracks can be imported",
                    ));
                }
            };
            if !(10..=40).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(Reject::Invalid("not a valid Spotify link"));
            }
            Ok(Source::Spotify {
                kind,
                id: id.to_string(),
            })
        }
        "spotify.link" | "link.deezer.com" | "deezer.page.link" => {
            Err(Reject::Unsupported(UNSUPPORTED_SHORT))
        }
        "music.apple.com" => {
            let (Some(kind), Some(id)) = (segs.get(1), segs.last()) else {
                return Err(Reject::Unsupported(
                    "not an Apple Music album or playlist link",
                ));
            };
            let ok = match *kind {
                "album" => id.bytes().all(|b| b.is_ascii_digit()),
                "playlist" => {
                    id.starts_with("pl.")
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
                }
                _ => {
                    return Err(Reject::Unsupported(
                        "only Apple Music albums and public playlists can be imported",
                    ));
                }
            };
            if !ok || segs.len() < 3 || segs[0].len() != 2 {
                return Err(Reject::Invalid("not a valid Apple Music link"));
            }
            let mut url = url.clone();
            url.set_query(None);
            url.set_fragment(None);
            Ok(Source::Apple(url))
        }
        "deezer.com" | "www.deezer.com" => {
            let segs = if segs.first().is_some_and(|s| s.len() == 2) {
                &segs[1..]
            } else {
                &segs[..]
            };
            let [kind, id, ..] = segs[..] else {
                return Err(Reject::Unsupported(
                    "not a Deezer playlist, album or track link",
                ));
            };
            let kind = match kind {
                "playlist" => "playlist",
                "album" => "album",
                "track" => "track",
                _ => {
                    return Err(Reject::Unsupported(
                        "only Deezer playlists, albums and tracks can be imported",
                    ));
                }
            };
            if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Reject::Invalid("not a valid Deezer link"));
            }
            Ok(Source::Deezer {
                kind,
                id: id.to_string(),
            })
        }
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be" => {
            crate::playlist_ref(input)
                .map(Source::Youtube)
                .ok_or(Reject::Unsupported(
                    "only YouTube playlist links (with list=) can be imported",
                ))
        }
        _ => Err(Reject::Invalid(
            "url must be a Spotify, Apple Music, Deezer or YouTube link",
        )),
    }
}

async fn get(url: &str, ua: &str) -> Result<Vec<u8>, String> {
    let url = Url::parse(url).map_err(|e| e.to_string())?;
    if !fetchable(&url) {
        return Err(format!("refusing to fetch {url}"));
    }
    let resp = HTTP
        .get(url)
        .header(reqwest::header::USER_AGENT, ua)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("the page returned {}", resp.status()));
    }
    if resp
        .content_length()
        .is_some_and(|n| n as usize > MAX_PAGE_BYTES)
    {
        return Err("the page is too large".to_string());
    }
    let body = resp.bytes().await.map_err(|e| e.to_string())?;
    if body.len() > MAX_PAGE_BYTES {
        return Err("the page is too large".to_string());
    }
    Ok(body.to_vec())
}

/// The JSON inside `<script ... id="{id}">`.
fn script_json(html: &str, id: &str) -> Option<Value> {
    let at = html.find(&format!("id=\"{id}\""))?;
    let start = at + html[at..].find('>')? + 1;
    let end = start + html[start..].find("</script>")?;
    serde_json::from_str(&html[start..end]).ok()
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn millis(v: &Value, key: &str) -> Option<f64> {
    v.get(key)
        .and_then(Value::as_f64)
        .filter(|ms| *ms > 0.0)
        .map(|ms| ms / 1000.0)
}

/// Title and songs from a Spotify embed page.
pub fn parse_spotify(html: &str) -> Option<(String, Vec<Song>)> {
    let v = script_json(html, "__NEXT_DATA__")?;
    let e = v.pointer("/props/pageProps/state/data/entity")?;
    let title = text(e, "name");
    let songs = if e.get("type").and_then(Value::as_str) == Some("track") {
        let artists: Vec<&str> = e
            .get("artists")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|a| a.get("name")?.as_str())
            .collect();
        vec![Song {
            title: title.clone(),
            artist: artists.join(", "),
            duration: millis(e, "duration"),
            either_way: false,
        }]
    } else {
        e.get("trackList")?
            .as_array()?
            .iter()
            .filter(|t| {
                t.get("entityType")
                    .and_then(Value::as_str)
                    .is_none_or(|k| k == "track")
            })
            .map(|t| Song {
                title: text(t, "title"),
                artist: text(t, "subtitle"),
                duration: millis(t, "duration"),
                either_way: false,
            })
            .collect()
    };
    Some((title, songs))
}

/// The `music:song_count` meta tag Spotify serves to link-preview crawlers.
fn spotify_song_count(html: &str) -> Option<usize> {
    let tag = "music:song_count\" content=\"";
    let rest = &html[html.find(tag)? + tag.len()..];
    rest[..rest.find('"')?].parse().ok()
}

/// Title, songs and listed track count from an Apple Music album or playlist page.
pub fn parse_apple(html: &str) -> Option<(String, Vec<Song>, Option<usize>)> {
    let v = script_json(html, "serialized-server-data")?;
    let sections = v.pointer("/data/0/data/sections")?.as_array()?;
    let kind = |s: &&Value| {
        s.get("itemKind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let items = |s: &Value| {
        s.get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let header = sections
        .iter()
        .find(|s| kind(s) == "containerDetailHeaderLockup")
        .and_then(|s| items(s).into_iter().next());
    let title = header
        .as_ref()
        .map(|h| text(h, "title"))
        .unwrap_or_default();
    let count = header
        .as_ref()
        .and_then(|h| h.get("trackCount")?.as_u64())
        .map(|n| n as usize);
    let songs = sections
        .iter()
        .filter(|s| kind(s) == "trackLockup")
        .flat_map(items)
        .map(|t| Song {
            title: text(&t, "title"),
            artist: text(&t, "artistName"),
            duration: millis(&t, "duration"),
            either_way: false,
        })
        .collect();
    Some((title, songs, count))
}

/// Songs of one Deezer API tracks list (an album's embedded list or a `/tracks` page).
pub fn deezer_songs(list: &Value) -> Vec<Song> {
    list.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(deezer_song)
        .collect()
}

fn deezer_song(t: &Value) -> Song {
    Song {
        title: text(t, "title"),
        artist: t.get("artist").map(|a| text(a, "name")).unwrap_or_default(),
        duration: t
            .get("duration")
            .and_then(Value::as_f64)
            .filter(|d| *d > 0.0),
        either_way: false,
    }
}

async fn deezer_json(url: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(&get(url, BROWSER_UA).await?)
        .map_err(|e| format!("unexpected reply: {e}"))?;
    if let Some(err) = v.get("error") {
        return Err(err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("the playlist was not found")
            .to_string());
    }
    Ok(v)
}

async fn fetch_deezer(kind: &str, id: &str) -> Result<Listing, String> {
    let base = format!("https://api.deezer.com/{kind}/{id}");
    let head = deezer_json(&base).await?;
    let title = text(&head, "title");
    if kind == "track" {
        return Ok(Listing {
            title: title.clone(),
            songs: vec![deezer_song(&head)],
            truncated: false,
        });
    }
    let listed = head
        .get("nb_tracks")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    let mut songs = Vec::new();
    loop {
        let page = deezer_json(&format!("{base}/tracks?index={}&limit=100", songs.len())).await?;
        let got = deezer_songs(&page);
        let more = page.get("next").is_some() && !got.is_empty();
        songs.extend(got);
        if !more || songs.len() >= MAX_SONGS || listed.is_some_and(|n| songs.len() >= n) {
            break;
        }
    }
    songs.truncate(MAX_SONGS);
    let truncated = listed.is_some_and(|n| n > songs.len());
    Ok(Listing {
        title,
        songs,
        truncated,
    })
}

/// Title and songs of a Spotify, Apple Music or Deezer link; errors read as a sentence tail.
pub async fn fetch(src: &Source) -> Result<Listing, String> {
    let mut listing = match src {
        Source::Spotify { kind, id } => {
            let html = get(
                &format!("https://open.spotify.com/embed/{kind}/{id}"),
                BROWSER_UA,
            )
            .await
            .map_err(|e| format!("Spotify: {e}"))?;
            let (title, songs) = parse_spotify(&String::from_utf8_lossy(&html))
                .ok_or("Spotify: the page had no readable track list")?;
            let mut truncated = false;
            if songs.len() >= SPOTIFY_EMBED_CAP && *kind != "track" {
                // ponytail: no count found means "probably capped", since the embed stops at 100.
                let full = get(
                    &format!("https://open.spotify.com/{kind}/{id}"),
                    "facebookexternalhit/1.1",
                )
                .await;
                let count = full
                    .ok()
                    .and_then(|h| spotify_song_count(&String::from_utf8_lossy(&h)));
                truncated = count.is_none_or(|n| n > songs.len());
            }
            Listing {
                title,
                songs,
                truncated,
            }
        }
        Source::Apple(url) => {
            let html = get(url.as_str(), BROWSER_UA)
                .await
                .map_err(|e| format!("Apple Music: {e}"))?;
            let (title, songs, count) = parse_apple(&String::from_utf8_lossy(&html))
                .ok_or("Apple Music: the page had no readable track list")?;
            let truncated = count.is_some_and(|n| n > songs.len());
            Listing {
                title,
                songs,
                truncated,
            }
        }
        Source::Deezer { kind, id } => fetch_deezer(kind, id)
            .await
            .map_err(|e| format!("Deezer: {e}"))?,
        Source::Youtube(_) | Source::Text(_) => unreachable!("not fetched from a web page"),
    };
    listing.songs.retain(|s| !s.title.is_empty());
    if listing.songs.len() > MAX_SONGS {
        listing.songs.truncate(MAX_SONGS);
        listing.truncated = true;
    }
    Ok(listing)
}

fn csv_fields(line: &str, delim: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == delim && !quoted => out.push(std::mem::take(&mut cur).trim().to_string()),
            c => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}

/// "3:45", seconds, or milliseconds (anything over an hour's worth of seconds).
fn parse_duration(s: &str, ms: bool) -> Option<f64> {
    let d = match s.split_once(':') {
        Some((m, s)) => m.trim().parse::<f64>().ok()? * 60.0 + s.trim().parse::<f64>().ok()?,
        None => {
            let n = s.trim().parse::<f64>().ok()?;
            if ms || n > 3600.0 { n / 1000.0 } else { n }
        }
    };
    (d.is_finite() && d > 0.0).then_some(d)
}

/// Songs from a CSV export (Exportify, TuneMyMusic) when the first line is a recognised header.
fn parse_csv(lines: &[&str]) -> Option<Vec<Song>> {
    let head = lines.first()?;
    let delim = [',', ';', '\t']
        .into_iter()
        .max_by_key(|d| head.matches(*d).count())?;
    let cols: Vec<String> = csv_fields(head, delim)
        .iter()
        .map(|c| c.to_lowercase())
        .collect();
    let find = |names: &[&str]| cols.iter().position(|c| names.contains(&c.as_str()));
    let title = find(&[
        "track name",
        "track title",
        "title",
        "song",
        "song name",
        "track",
        "name",
    ])?;
    let artist = find(&[
        "artist name(s)",
        "artist name",
        "artist names",
        "artist",
        "artists",
        "artist(s)",
    ])?;
    let duration = find(&["duration (ms)", "duration_ms", "duration"]);
    let ms = duration.is_some_and(|i| cols[i].contains("ms"));
    Some(
        lines[1..]
            .iter()
            .filter_map(|line| {
                let f = csv_fields(line, delim);
                let title = f.get(title)?.clone();
                Some(Song {
                    title,
                    artist: f.get(artist).cloned().unwrap_or_default(),
                    duration: duration.and_then(|i| parse_duration(f.get(i)?, ms)),
                    either_way: false,
                })
            })
            .filter(|s| !s.title.is_empty())
            .collect(),
    )
}

fn parse_line(line: &str) -> Song {
    // "1. Song" and "01) Song" list numbering.
    let line = match line.split_once(['.', ')']) {
        Some((n, rest))
            if !n.is_empty()
                && n.len() <= 4
                && n.bytes().all(|b| b.is_ascii_digit())
                && rest.starts_with(' ') =>
        {
            rest.trim()
        }
        _ => line,
    };
    for sep in [" - ", " – ", " — "] {
        if let Some((a, b)) = line.split_once(sep) {
            return Song {
                title: b.trim().to_string(),
                artist: a.trim().to_string(),
                duration: None,
                either_way: true,
            };
        }
    }
    let lower = line.to_lowercase();
    if let Some(at) = lower.rfind(" by ").filter(|_| lower.len() == line.len()) {
        return Song {
            title: line[..at].trim().to_string(),
            artist: line[at + 4..].trim().to_string(),
            duration: None,
            either_way: false,
        };
    }
    Song {
        title: line.to_string(),
        artist: String::new(),
        duration: None,
        either_way: false,
    }
}

/// Songs from pasted text: a CSV with a header row, or one "Artist - Title",
/// "Title - Artist" or "Title by Artist" per line. Blank and `#` lines are skipped.
pub fn parse_text(text: &str) -> Vec<Song> {
    let lines: Vec<&str> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let mut songs = parse_csv(&lines).unwrap_or_else(|| {
        lines
            .iter()
            .map(|l| parse_line(l))
            .filter(|s| !s.title.is_empty())
            .collect()
    });
    for s in &mut songs {
        s.title.retain(|c| !c.is_control());
        s.artist.retain(|c| !c.is_control());
    }
    songs
}

/// The song name without brackets, upload noise or a catalogue " - Remastered 2011" tail.
fn core_title(title: &str) -> String {
    clean(title.split(" - ").next().unwrap_or(title))
}

/// The first credited artist: "Queen, David Bowie" and "Drake feat. X" both give the lead.
fn lead_artist(artist: &str) -> &str {
    let a = artist.split([',', ';']).next().unwrap_or(artist);
    let lower = a.to_ascii_lowercase();
    let cut = [" feat", " ft."]
        .iter()
        .filter_map(|p| lower.find(p))
        .min()
        .unwrap_or(a.len());
    a[..cut].trim()
}

/// Lowercase words padded with spaces, for whole-word checks like " live ".
fn words(s: &str) -> String {
    let w: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    format!(" {} ", w.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// How well a YouTube result fits a song; None when the title isn't in it at all.
fn score_as(title: &str, artist: &str, duration: Option<f64>, cand: &Track) -> Option<i32> {
    let core = normalize(&core_title(title));
    if core.is_empty() || !normalize(&cand.title).contains(&core) {
        return None;
    }
    let mut score = 4;
    let lead = normalize(lead_artist(artist));
    if !lead.is_empty() {
        let channel = normalize(&channel_artist(&cand.channel));
        if channel == lead {
            score += if cand.channel.ends_with(" - Topic") {
                6
            } else {
                5
            };
        } else if normalize(&format!("{} {}", cand.title, cand.channel)).contains(&lead) {
            score += 3;
        }
    }
    if let Some(d) = duration {
        score += match (f64::from(cand.duration) - d).abs() {
            off if off <= 15.0 => 3,
            off if off <= 45.0 => 0,
            _ => -3,
        };
    }
    let (have, want) = (words(&cand.title), words(title));
    for v in VARIANTS {
        let v = format!(" {v} ");
        if have.contains(&v) && !want.contains(&v) {
            score -= 4;
        }
    }
    Some(score)
}

fn score(song: &Song, cand: &Track) -> Option<i32> {
    let straight = score_as(&song.title, &song.artist, song.duration, cand);
    if !song.either_way {
        return straight;
    }
    straight.max(score_as(&song.artist, &song.title, song.duration, cand))
}

/// The best-scoring candidate above the threshold; ties go to the closer duration, then to
/// the higher-ranked result.
pub fn best<'a>(song: &Song, cands: &'a [Track]) -> Option<&'a Track> {
    // A bare title has no artist to confirm, so the title alone has to do.
    let needed = if song.artist.is_empty() {
        4
    } else {
        MATCH_SCORE
    };
    let off = |c: &Track| {
        song.duration
            .map_or(0.0, |d| (f64::from(c.duration) - d).abs())
    };
    let mut top: Option<(i32, f64, &Track)> = None;
    for c in cands {
        if let Some(s) = score(song, c).filter(|s| *s >= needed)
            && top.is_none_or(|(t, o, _)| s > t || (s == t && off(c) < o))
        {
            top = Some((s, off(c), c));
        }
    }
    top.map(|(_, _, c)| c)
}

pub async fn match_song(song: &Song) -> Result<Option<Track>, String> {
    let strip = |s: &str| s.replace('"', "");
    let title = if song.either_way {
        song.title.clone()
    } else {
        core_title(&song.title)
    };
    let q = if song.artist.is_empty() {
        format!("\"{}\"", strip(&title))
    } else {
        format!("\"{} - {}\"", strip(&song.artist), strip(&title))
    };
    let mut cands = ytdlp::search(&q, 5).await?;
    cands.retain(|t| crate::valid_track(t).is_ok());
    Ok(best(song, &cands).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, secs: Option<f64>) -> Song {
        Song {
            title: title.into(),
            artist: artist.into(),
            duration: secs,
            either_way: false,
        }
    }

    fn candidates(key: &str) -> Vec<Track> {
        let all: Value =
            serde_json::from_slice(include_bytes!("../tests/fixtures/match_candidates.json"))
                .unwrap();
        ytdlp::parse_listing(all[key].to_string().as_bytes()).unwrap()
    }

    #[test]
    fn urls_are_classified() {
        let sp = |kind, id: &str| {
            Ok(Source::Spotify {
                kind,
                id: id.into(),
            })
        };
        assert_eq!(
            parse_url("https://open.spotify.com/album/2noRn2Aes5aoNVsU6iWThc"),
            sp("album", "2noRn2Aes5aoNVsU6iWThc")
        );
        assert_eq!(
            parse_url("https://open.spotify.com/intl-id/playlist/37i9dQZF1DWXRqgorJj26U?si=abc"),
            sp("playlist", "37i9dQZF1DWXRqgorJj26U")
        );
        assert_eq!(
            parse_url("https://open.spotify.com/track/0DiWol3AO6WpXZgp0goxAV"),
            sp("track", "0DiWol3AO6WpXZgp0goxAV")
        );
        assert_eq!(
            parse_url("https://open.spotify.com/artist/4tZwfgrHOc3mvqYlEYSvVi?si=abc"),
            sp("artist", "4tZwfgrHOc3mvqYlEYSvVi")
        );
        assert_eq!(
            parse_url("https://www.deezer.com/en/album/302127?utm=x"),
            Ok(Source::Deezer {
                kind: "album",
                id: "302127".into()
            })
        );
        assert_eq!(
            parse_url("https://www.deezer.com/playlist/908622995"),
            Ok(Source::Deezer {
                kind: "playlist",
                id: "908622995".into()
            })
        );
        assert_eq!(
            parse_url("https://music.apple.com/us/album/discovery/697194953?i=697195462"),
            Ok(Source::Apple(
                Url::parse("https://music.apple.com/us/album/discovery/697194953").unwrap()
            ))
        );
        assert!(matches!(
            parse_url(
                "https://music.apple.com/us/playlist/todays-hits/pl.f4d106fed2bd41149aaacabb233eb5eb"
            ),
            Ok(Source::Apple(_))
        ));
        assert_eq!(
            parse_url("https://music.youtube.com/playlist?list=PLzgVPDDV8B8dWJbuhdUcxgW0yLYTJ9-IQ"),
            Ok(Source::Youtube("PLzgVPDDV8B8dWJbuhdUcxgW0yLYTJ9-IQ".into()))
        );
        for unsupported in [
            "https://open.spotify.com/show/4rOoJ6Egrf8K2IrywzwOMk",
            "https://spotify.link/abc",
            "https://music.apple.com/us/song/one-more-time/697195462",
            "https://link.deezer.com/s/abc",
            "https://www.youtube.com/watch?v=z-eSwXoTSjk",
        ] {
            assert!(
                matches!(parse_url(unsupported), Err(Reject::Unsupported(_))),
                "{unsupported}"
            );
        }
        for invalid in [
            "http://open.spotify.com/album/2noRn2Aes5aoNVsU6iWThc",
            "https://open.spotify.com.evil.com/album/2noRn2Aes5aoNVsU6iWThc",
            "https://evil.com/album/2noRn2Aes5aoNVsU6iWThc",
            "https://api.deezer.com/album/302127",
            "https://127.0.0.1/playlist/1",
            "https://www.deezer.com/album/30x",
            "https://open.spotify.com/album/..%2F..",
            "not a url",
        ] {
            assert!(
                matches!(parse_url(invalid), Err(Reject::Invalid(_))),
                "{invalid}"
            );
        }
        let long = format!(
            "https://open.spotify.com/album/2noRn2Aes5aoNVsU6iWThc?x={}",
            "a".repeat(2048)
        );
        assert!(matches!(parse_url(&long), Err(Reject::Invalid(_))));
    }

    #[test]
    fn spotify_embed_is_parsed() {
        let (title, songs) =
            parse_spotify(include_str!("../tests/fixtures/spotify_album.html")).unwrap();
        assert_eq!(title, "Discovery");
        assert_eq!(songs.len(), 3);
        assert_eq!(songs[0], song("One More Time", "Daft Punk", Some(320.357)));
        let (_, songs) =
            parse_spotify(include_str!("../tests/fixtures/spotify_track.html")).unwrap();
        assert_eq!(songs, [song("One More Time", "Daft Punk", Some(320.357))]);
        assert!(parse_spotify("<html>no data</html>").is_none());
        assert_eq!(
            spotify_song_count(r#"<meta name="music:song_count" content="200"/>"#),
            Some(200)
        );
    }

    #[test]
    fn apple_page_is_parsed() {
        let (title, songs, count) =
            parse_apple(include_str!("../tests/fixtures/apple_album.html")).unwrap();
        assert_eq!((title.as_str(), count), ("Discovery", Some(14)));
        assert_eq!(songs.len(), 3);
        assert_eq!(songs[1], song("Aerodynamic", "Daft Punk", Some(212.547)));
    }

    #[test]
    fn deezer_lists_are_parsed() {
        let album: Value =
            serde_json::from_str(include_str!("../tests/fixtures/deezer_album.json")).unwrap();
        let songs = deezer_songs(&album["tracks"]);
        assert_eq!(songs[0], song("One More Time", "Daft Punk", Some(320.0)));
        let page: Value =
            serde_json::from_str(include_str!("../tests/fixtures/deezer_tracks.json")).unwrap();
        let songs = deezer_songs(&page);
        assert_eq!(songs.len(), 3);
        assert_eq!(songs[0].artist, "The Beatles");
    }

    #[test]
    fn text_lines_are_parsed() {
        let songs = parse_text(
            "\u{feff}# my list\nDaft Punk - Aerodynamic\n\n2. Dreams – Fleetwood Mac\nStand by Me by Ben E. King\nBohemian Rhapsody\n",
        );
        assert_eq!(songs.len(), 4);
        assert_eq!(
            (
                songs[0].artist.as_str(),
                songs[0].title.as_str(),
                songs[0].either_way
            ),
            ("Daft Punk", "Aerodynamic", true)
        );
        assert_eq!(
            (songs[1].artist.as_str(), songs[1].title.as_str()),
            ("Dreams", "Fleetwood Mac")
        );
        assert_eq!(songs[2], song("Stand by Me", "Ben E. King", None));
        assert_eq!(songs[3], song("Bohemian Rhapsody", "", None));
    }

    #[test]
    fn csv_exports_are_parsed() {
        let exportify = "\"Track URI\",\"Track Name\",\"Album Name\",\"Artist Name(s)\",\"Duration (ms)\"\n\
            \"spotify:track:1\",\"Under Pressure - Remastered 2011\",\"Hot Space\",\"Queen,David Bowie\",\"248440\"\n\
            \"spotify:track:2\",\"Say \"\"Hello\"\"\",\"X\",\"Someone\",\"\"\n";
        let songs = parse_text(exportify);
        assert_eq!(
            songs[0],
            song(
                "Under Pressure - Remastered 2011",
                "Queen,David Bowie",
                Some(248.44)
            )
        );
        assert_eq!(songs[1], song("Say \"Hello\"", "Someone", None));
        let tmm = "Track name;Artist name;Album;Playlist name\nDreams;Fleetwood Mac;Rumours;Mine\n";
        assert_eq!(parse_text(tmm), [song("Dreams", "Fleetwood Mac", None)]);
        assert_eq!(parse_duration("4:17", false), Some(257.0));
    }

    #[test]
    fn scorer_picks_the_right_upload() {
        let pick = |key, s: Song| best(&s, &candidates(key)).map(|t| t.title.clone());
        assert_eq!(
            pick(
                "DaftPunkAerodynamic",
                song("Aerodynamic", "Daft Punk", Some(212.5))
            )
            .as_deref(),
            Some("Daft Punk - Aerodynamic (Official Audio)")
        );
        assert_eq!(
            pick(
                "FleetwoodMacDreams",
                song("Dreams - 2004 Remaster", "Fleetwood Mac", Some(257.8))
            )
            .as_deref(),
            Some("Fleetwood Mac - Dreams (Official Audio)")
        );
        assert_eq!(
            pick(
                "QueenBohemianRhapsody",
                song("Bohemian Rhapsody - Remastered 2011", "Queen", Some(354.3))
            )
            .as_deref(),
            Some("Queen – Bohemian Rhapsody (Official Video Remastered)")
        );
        // Asking for a live version lifts the penalty.
        assert_eq!(
            pick(
                "QueenBohemianRhapsody",
                song("Bohemian Rhapsody - Live", "Queen", Some(316.0))
            )
            .as_deref(),
            Some("Queen - Bohemian Rhapsody 1981 Live Video Full HD")
        );
        assert_eq!(
            pick(
                "DaftPunkAerodynamic",
                song("Harder Better Faster Stronger", "Daft Punk", Some(224.0))
            ),
            None
        );
        assert_eq!(
            pick(
                "DaftPunkAerodynamic",
                song("Aerodynamic", "Someone Else", Some(400.0))
            ),
            None
        );
        let either = Song {
            either_way: true,
            ..song("Fleetwood Mac", "Dreams", None)
        };
        assert!(best(&either, &candidates("FleetwoodMacDreams")).is_some());
    }

    #[test]
    fn variant_words_are_whole_words() {
        let t = |title: &str, channel: &str, duration| Track {
            id: "n61ULEU7CO0".into(),
            title: title.into(),
            channel: channel.into(),
            channel_id: "UCSJ4gkVC6NrvII8umztf0Ow".into(),
            duration,
        };
        let s = song("Alive", "Pearl Jam", Some(340.0));
        assert_eq!(
            score(&s, &t("Alive", "Pearl Jam - Topic", 341)),
            Some(4 + 6 + 3)
        );
        assert_eq!(
            score(&s, &t("Pearl Jam - Alive (Live)", "fan", 341)),
            Some(4 + 3 + 3 - 4)
        );
        assert_eq!(
            score(&s, &t("Pearl Jam - Alive (sped up + reverb)", "fan", 300)),
            Some(4 + 3 - 8)
        );
    }
}
