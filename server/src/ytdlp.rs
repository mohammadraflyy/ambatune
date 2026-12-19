use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use shared::Track;
use tokio::process::Command;

pub fn valid_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(id_byte)
}

pub fn valid_channel_id(id: &str) -> bool {
    id.len() == 24 && id.starts_with("UC") && id.bytes().all(id_byte)
}

fn id_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Set by packaged builds, which ship their own yt-dlp; otherwise it comes from PATH.
static BUNDLED: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("AMBATUNE_YTDLP").ok());
static JS_RUNTIME: LazyLock<String> =
    LazyLock::new(|| std::env::var("AMBATUNE_JS_RUNTIME").unwrap_or_else(|_| "node".to_string()));

fn program() -> &'static str {
    BUNDLED.as_deref().unwrap_or("yt-dlp")
}

/// Runs yt-dlp and returns stdout, or the last non-empty stderr line on failure.
async fn run(args: &[&str]) -> Result<Vec<u8>, String> {
    let child = Command::new(program())
        // Without a JS runtime googlevideo returns 403 for ranges past ~1MB.
        .args(["--js-runtimes", JS_RUNTIME.as_str()])
        .args(args)
        // A dropped request (client gone, timeout) must not leave yt-dlp running.
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(60), child)
        .await
        .map_err(|_| "yt-dlp timed out after 60s".to_string())?
        .map_err(|e| format!("failed to run yt-dlp: {e}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    Err(stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("yt-dlp failed")
        .trim()
        .to_string())
}

pub async fn version() -> Result<String, String> {
    let out = run(&["--version"]).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Updates a bundled standalone yt-dlp in the background; PATH installs (winget, pip)
/// cannot self-update, so they are left alone.
pub fn spawn_self_update() {
    let Some(path) = BUNDLED.clone() else {
        return;
    };
    tokio::spawn(async move {
        match Command::new(&path).arg("-U").output().await {
            Ok(out) if out.status.success() => {}
            Ok(out) => eprintln!(
                "yt-dlp -U failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
            Err(e) => eprintln!("yt-dlp -U failed to start: {e}"),
        }
    });
}

#[derive(Deserialize)]
struct Listing {
    entries: Vec<Entry>,
    // Channel listings put the channel only on the top-level object, not on each entry.
    channel: Option<String>,
    channel_id: Option<String>,
}

#[derive(Deserialize)]
struct Entry {
    id: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    channel_id: Option<String>,
    duration: Option<f64>,
    live_status: Option<String>,
}

pub fn parse_listing(json: &[u8]) -> serde_json::Result<Vec<Track>> {
    let listing: Listing = serde_json::from_slice(json)?;
    Ok(listing
        .entries
        .into_iter()
        .filter(|e| e.live_status.as_deref() != Some("is_live"))
        .filter_map(|e| {
            Some(Track {
                id: e.id?,
                title: e.title?,
                channel: e.channel.or_else(|| listing.channel.clone())?,
                channel_id: e.channel_id.or_else(|| listing.channel_id.clone())?,
                duration: e.duration? as u32,
            })
        })
        .collect())
}

async fn listing(args: &[&str]) -> Result<Vec<Track>, String> {
    let out = run(args).await?;
    parse_listing(&out).map_err(|e| format!("bad yt-dlp output: {e}"))
}

pub async fn search(q: &str, count: u32) -> Result<Vec<Track>, String> {
    listing(&[&format!("ytsearch{count}:{q}"), "--flat-playlist", "-J"]).await
}

pub async fn channel_tracks(channel_id: &str) -> Result<Vec<Track>, String> {
    let url = format!("https://www.youtube.com/channel/{channel_id}/videos");
    listing(&[&url, "--flat-playlist", "--playlist-end", "50", "-J"]).await
}

/// YouTube's auto-generated radio for a video; the first entry is usually the seed itself.
pub async fn mix(seed_id: &str) -> Result<Vec<Track>, String> {
    let url = format!("https://www.youtube.com/watch?v={seed_id}&list=RD{seed_id}");
    listing(&[&url, "--flat-playlist", "--playlist-end", "25", "-J"]).await
}

#[derive(Clone)]
pub struct Resolved {
    pub url: String,
    pub headers: HashMap<String, String>,
    /// Unix seconds after which the URL should not be reused.
    pub valid_until: u64,
}

impl Resolved {
    pub fn is_fresh(&self) -> bool {
        now_secs() < self.valid_until
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Deserialize)]
struct Format {
    url: String,
    #[serde(default)]
    http_headers: HashMap<String, String>,
}

pub async fn resolve(id: &str) -> Result<Resolved, String> {
    let out = run(&["-f", "bestaudio[ext=m4a]", "-j", "--", id]).await?;
    let f: Format = serde_json::from_slice(&out).map_err(|e| format!("bad yt-dlp output: {e}"))?;
    let expire = reqwest::Url::parse(&f.url)
        .ok()
        .and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "expire")
                .and_then(|(_, v)| v.parse::<u64>().ok())
        })
        .unwrap_or(0);
    Ok(Resolved {
        url: f.url,
        headers: f.http_headers,
        valid_until: expire.saturating_sub(300),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture_dropping_live() {
        let tracks = parse_listing(include_bytes!("../tests/fixtures/search.json")).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].id, "n61ULEU7CO0");
        assert_eq!(tracks[0].duration, 22258);
        assert_eq!(tracks[1].id, "CLeZyIID9Bo");
    }

    #[test]
    fn channel_listing_takes_channel_from_top_level() {
        let tracks = parse_listing(include_bytes!("../tests/fixtures/channel.json")).unwrap();
        assert_eq!(tracks.len(), 3);
        assert!(
            tracks
                .iter()
                .all(|t| t.channel == "Lofi Girl" && t.channel_id == "UCSJ4gkVC6NrvII8umztf0Ow")
        );
    }

    #[test]
    fn parses_mix_fixture() {
        let tracks = parse_listing(include_bytes!("../tests/fixtures/mix.json")).unwrap();
        // 25 entries, one without duration/channel_id.
        assert_eq!(tracks.len(), 24);
        assert_eq!(tracks[0].id, "9II3OGZETo4");
        assert_eq!(tracks[0].channel_id, "UCRggxhdYIz0zSvUgJmCWMGg");
    }

    #[test]
    fn validates_ids() {
        assert!(valid_video_id("n61ULEU7CO0"));
        for bad in ["abc", "n61ULEU7CO0x", "n61ULEU7C;0", "--exec=ls"] {
            assert!(!valid_video_id(bad), "{bad}");
        }
        assert!(valid_channel_id("UCSJ4gkVC6NrvII8umztf0Ow"));
        for bad in [
            "UCSJ4gkVC6NrvII8umztf0O",
            "UCSJ4gkVC6NrvII8umztf0Owx",
            "XXSJ4gkVC6NrvII8umztf0Ow",
            "UCSJ4gkVC6NrvII8umztf0O;",
            "n61ULEU7CO0",
        ] {
            assert!(!valid_channel_id(bad), "{bad}");
        }
    }
}
