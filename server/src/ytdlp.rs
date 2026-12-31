use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use shared::{ChannelResult, PlaylistResult, Track};
use tokio::process::Command;

pub fn valid_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(id_byte)
}

pub fn valid_channel_id(id: &str) -> bool {
    id.len() == 24 && id.starts_with("UC") && id.bytes().all(id_byte)
}

pub fn valid_playlist_id(id: &str) -> bool {
    (10..=64).contains(&id.len()) && id.bytes().all(id_byte)
}

fn id_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// A bundled yt-dlp (packaged builds ship their own; `None` takes it from PATH) and the JS
/// runtime yt-dlp uses; set once by `configure`.
static TOOLS: OnceLock<(Option<String>, String)> = OnceLock::new();

pub fn configure(ytdlp: Option<String>, js_runtime: String) {
    TOOLS.set((ytdlp, js_runtime)).ok();
}

fn tools() -> &'static (Option<String>, String) {
    TOOLS.get_or_init(|| (None, "node".to_string()))
}

fn program() -> &'static str {
    tools().0.as_deref().unwrap_or("yt-dlp")
}

/// A yt-dlp command that opens no console window (the app has none to share). On Linux it leads its
/// own process group and is told to stop when this process dies. That signal really follows the
/// thread that started it, so only the runtime's worker threads, which last as long, may spawn it.
fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "linux")]
    {
        let parent = std::process::id();
        cmd.process_group(0);
        // SAFETY: the closure only makes async-signal-safe calls.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // The parent may have died before the signal was asked for.
                if libc::getppid() as u32 != parent {
                    return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

/// Puts a just-started yt-dlp in a job that the OS kills when this process exits or crashes, so
/// no yt-dlp or deno outlives the server, which runs inside the app.
// ponytail: the child is assigned right after it starts, not created suspended; yt-dlp's onefile
// launcher unpacks for a while before starting its worker, which then joins the job too.
#[cfg(windows)]
fn add_to_job(child: &tokio::process::Child) {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    // The handle stays open for the life of the process; the OS closes it on exit.
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| {
        // SAFETY: plain Win32 calls on a zero-initialised POD struct with one flag set.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if job.is_null()
                || SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
            {
                eprintln!("yt-dlp job object could not be created");
                return 0;
            }
            job as usize
        }
    });
    if let (true, Some(handle)) = (job != 0, child.raw_handle()) {
        // SAFETY: both handles are valid; the child's stays open while `child` lives.
        if unsafe { AssignProcessToJobObject(job as HANDLE, handle as HANDLE) } == 0 {
            eprintln!("could not put yt-dlp in the job object");
        }
    }
}

#[cfg(not(windows))]
fn add_to_job(_: &tokio::process::Child) {}

async fn run(args: &[&str]) -> Result<Vec<u8>, String> {
    run_for(args, Duration::from_secs(60)).await
}

/// Runs yt-dlp and returns stdout, or the last non-empty stderr line on failure.
async fn run_for(args: &[&str], limit: Duration) -> Result<Vec<u8>, String> {
    let child = command(program())
        // Without a JS runtime googlevideo returns 403 for ranges past ~1MB.
        .args(["--js-runtimes", tools().1.as_str()])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // A dropped request (client gone, timeout, cancelled download) must not leave
        // yt-dlp running; KillTree also ends its children, and on Windows does all of it.
        .kill_on_drop(!cfg!(windows))
        .spawn()
        .map_err(|e| format!("failed to run yt-dlp: {e}"))?;
    add_to_job(&child);
    let mut tree = KillTree(child.id());
    let out = tokio::time::timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| format!("yt-dlp timed out after {}s", limit.as_secs()))?;
    tree.0 = None;
    let out = out.map_err(|e| format!("failed to run yt-dlp: {e}"))?;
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

/// Kills a still-running yt-dlp and its children when dropped. The standalone
/// build is a launcher whose child keeps running if only the launcher is killed.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
struct KillTree(Option<u32>);

impl Drop for KillTree {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(pid) = self.0 {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            // Waited for, so the caller can delete files the child had open.
            if let Err(e) = std::process::Command::new("taskkill")
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                eprintln!("taskkill {pid} failed: {e}");
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(pid) = self.0 {
            // SAFETY: a plain call; the group is the one `command` made for this child.
            if unsafe { libc::kill(-(pid as i32), libc::SIGKILL) } != 0 {
                let e = std::io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::ESRCH) {
                    eprintln!("kill yt-dlp group {pid} failed: {e}");
                }
            }
        }
    }
}

pub async fn version() -> Result<String, String> {
    let out = run(&["--version"]).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Updates a bundled standalone yt-dlp in the background; PATH installs (winget, pip)
/// cannot self-update, so they are left alone.
pub fn spawn_self_update() {
    // Once per process: the app restarts the server when it switches accounts.
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Some(path) = tools().0.clone() else {
        return;
    };
    if STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    tokio::spawn(async move {
        // Each yt-dlp run unpacks itself first; held back so startup's Home fetches get the CPU.
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        let child = command(&path)
            .arg("-U")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        if let Ok(child) = &child {
            add_to_job(child);
        }
        match async { child?.wait_with_output().await }.await {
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
    title: Option<String>,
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
    channel_is_verified: Option<bool>,
}

/// Channels seen with YouTube's verified badge. Flat listings carry the badge but `Track` does
/// not, so it is kept here for source verification.
// ponytail: process-wide and never pruned; a few bytes per channel seen.
static BADGED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(Default::default);

pub fn badged(channel_id: &str) -> bool {
    BADGED.lock().unwrap().contains(channel_id)
}

pub fn parse_listing(json: &[u8]) -> serde_json::Result<Vec<Track>> {
    parse_titled_listing(json).map(|(_, tracks)| tracks)
}

/// The listing's own title (a playlist name) and its playable tracks.
fn parse_titled_listing(json: &[u8]) -> serde_json::Result<(Option<String>, Vec<Track>)> {
    let listing: Listing = serde_json::from_slice(json)?;
    let tracks = listing
        .entries
        .into_iter()
        .filter(|e| e.live_status.as_deref() != Some("is_live"))
        .inspect(|e| {
            if let (Some(true), Some(id)) = (e.channel_is_verified, &e.channel_id) {
                BADGED.lock().unwrap().insert(id.clone());
            }
        })
        .filter_map(|e| {
            Some(Track {
                id: e.id?,
                title: e.title?,
                channel: e.channel.or_else(|| listing.channel.clone())?,
                channel_id: e.channel_id.or_else(|| listing.channel_id.clone())?,
                duration: e.duration? as u32,
            })
        })
        .collect();
    Ok((listing.title, tracks))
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

/// Albums and singles on a channel's Releases tab, newest first; empty for channels without one.
pub async fn releases(channel_id: &str) -> Result<Vec<PlaylistResult>, String> {
    let url = format!("https://www.youtube.com/channel/{channel_id}/releases");
    let out = run(&[&url, "--flat-playlist", "--playlist-end", "30", "-J"]).await?;
    parse_playlists(&out).map_err(|e| format!("bad yt-dlp output: {e}"))
}

/// Title and tracks of a YouTube playlist; private, deleted and live entries are skipped.
pub async fn playlist(id: &str) -> Result<(Option<String>, Vec<Track>), String> {
    let url = format!("https://www.youtube.com/playlist?list={id}");
    let out = run(&[&url, "--flat-playlist", "--playlist-end", "500", "-J"]).await?;
    parse_titled_listing(&out).map_err(|e| format!("bad yt-dlp output: {e}"))
}

/// Fields shared by channel and playlist search results.
#[derive(Deserialize)]
struct ResultEntry {
    id: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    playlist_count: Option<u32>,
    #[serde(default)]
    thumbnails: Vec<Thumbnail>,
}

#[derive(Deserialize)]
struct Thumbnail {
    url: String,
}

impl ResultEntry {
    /// Thumbnails are listed smallest first; channel avatars may be protocol-relative.
    fn thumbnail(&self) -> Option<String> {
        let url = &self.thumbnails.last()?.url;
        Some(match url.strip_prefix("//") {
            Some(rest) => format!("https://{rest}"),
            None => url.clone(),
        })
    }
}

/// Entries are parsed one by one so a result YouTube shapes differently is dropped
/// instead of failing the whole search.
fn result_entries(json: &[u8]) -> serde_json::Result<Vec<ResultEntry>> {
    #[derive(Deserialize)]
    struct Results {
        #[serde(default)]
        entries: Vec<serde_json::Value>,
    }
    let results: Results = serde_json::from_slice(json)?;
    Ok(results
        .entries
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect())
}

pub fn parse_channels(json: &[u8]) -> serde_json::Result<Vec<ChannelResult>> {
    Ok(result_entries(json)?
        .into_iter()
        .filter_map(|e| {
            let thumbnail = e.thumbnail();
            Some(ChannelResult {
                id: e.id.filter(|id| valid_channel_id(id))?,
                name: e.title.or(e.channel)?,
                thumbnail,
            })
        })
        .collect())
}

pub fn parse_playlists(json: &[u8]) -> serde_json::Result<Vec<PlaylistResult>> {
    Ok(result_entries(json)?
        .into_iter()
        .filter_map(|e| {
            let thumbnail = e.thumbnail();
            Some(PlaylistResult {
                id: e.id.filter(|id| valid_playlist_id(id))?,
                title: e.title?,
                channel: e.channel.unwrap_or_default(),
                count: e.playlist_count,
                thumbnail,
            })
        })
        .collect())
}

/// Raw yt-dlp output for a YouTube results page; `filter` is the `sp` value for one result type.
async fn search_results(q: &str, filter: &str) -> Result<Vec<u8>, String> {
    let mut url = reqwest::Url::parse("https://www.youtube.com/results").expect("static URL");
    url.query_pairs_mut()
        .append_pair("search_query", q)
        .append_pair("sp", filter);
    run(&[
        url.as_str(),
        "--flat-playlist",
        "-J",
        "--playlist-end",
        "20",
    ])
    .await
}

pub async fn search_channels(q: &str) -> Result<Vec<ChannelResult>, String> {
    let out = search_results(q, "EgIQAg==").await?;
    parse_channels(&out).map_err(|e| format!("bad yt-dlp output: {e}"))
}

pub async fn search_playlists(q: &str) -> Result<Vec<PlaylistResult>, String> {
    let out = search_results(q, "EgIQAw==").await?;
    parse_playlists(&out).map_err(|e| format!("bad yt-dlp output: {e}"))
}

/// Downloads the best audio of `id` to `<dir>/<id>.part.<ext>` and returns its format;
/// slow connections need far longer than a lookup.
pub async fn download(id: &str, dir: &Path) -> Result<AudioFormat, String> {
    // `-o` is an output template, so a literal % in the data dir must be doubled.
    // Not `<id>.<ext>.part`: yt-dlp strips a trailing `.part` and would write the final name.
    let template = format!(
        "{}.part.%(ext)s",
        dir.join(id).to_string_lossy().replace('%', "%%")
    );
    let args = [
        "-f",
        Quality::High.selector(),
        "-j",
        "--no-simulate",
        "--no-playlist",
        "--no-part",
        "--no-progress",
        "-o",
        &template,
        "--",
        id,
    ];
    let out = run_for(&args, Duration::from_secs(30 * 60)).await?;
    let f: Format = serde_json::from_slice(&out).map_err(|e| format!("bad yt-dlp output: {e}"))?;
    Ok(f.audio_format())
}

/// YouTube's auto-generated radio for a video; the first entry is usually the seed itself.
pub async fn mix(seed_id: &str) -> Result<Vec<Track>, String> {
    let url = format!("https://www.youtube.com/watch?v={seed_id}&list=RD{seed_id}");
    listing(&[&url, "--flat-playlist", "--playlist-end", "25", "-J"]).await
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    High,
    Saver,
}

impl Quality {
    /// Opus first: the webview plays webm natively and YouTube's 251 (~140k opus) beats 140 (~128k AAC).
    pub fn selector(self) -> &'static str {
        match self {
            Quality::High => "bestaudio[acodec=opus]/bestaudio[ext=m4a]/bestaudio",
            // Aims at the ~70k opus (250), skipping the ~50k one where both exist.
            Quality::Saver => {
                "worstaudio[acodec=opus][abr>=60]/bestaudio[acodec=opus][abr<=80]/bestaudio[ext=m4a][abr<=70]/worstaudio"
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Quality::High => "high",
            Quality::Saver => "saver",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AudioFormat {
    /// "opus", "aac", or yt-dlp's acodec as-is for anything else.
    pub codec: String,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    /// File extension: "webm" or "m4a".
    pub container: String,
}

impl AudioFormat {
    /// What downloads made before format tracking were: `bestaudio[ext=m4a]`.
    pub fn legacy_m4a() -> Self {
        AudioFormat {
            codec: "aac".to_string(),
            bitrate_kbps: None,
            sample_rate: None,
            container: "m4a".to_string(),
        }
    }

    pub fn content_type(&self) -> &'static str {
        if self.container == "webm" {
            "audio/webm"
        } else {
            "audio/mp4"
        }
    }
}

#[derive(Clone)]
pub struct Resolved {
    pub url: String,
    pub headers: HashMap<String, String>,
    pub format: AudioFormat,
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
    ext: String,
    acodec: Option<String>,
    abr: Option<f64>,
    asr: Option<u32>,
}

impl Format {
    fn audio_format(&self) -> AudioFormat {
        let acodec = self.acodec.as_deref().unwrap_or("");
        let codec = if acodec.starts_with("mp4a") {
            "aac"
        } else {
            acodec
        };
        AudioFormat {
            codec: codec.to_string(),
            bitrate_kbps: self.abr.map(|b| b.round() as u32),
            sample_rate: self.asr,
            container: self.ext.clone(),
        }
    }
}

pub async fn resolve(id: &str, quality: Quality) -> Result<Resolved, String> {
    let out = run(&["-f", quality.selector(), "-j", "--", id]).await?;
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
        format: f.audio_format(),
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
    fn parses_channel_and_playlist_results() {
        let channels = parse_channels(include_bytes!("../tests/fixtures/channels.json")).unwrap();
        assert_eq!(channels.len(), 3);
        assert_eq!(channels[0].id, "UCRggxhdYIz0zSvUgJmCWMGg");
        assert_eq!(channels[0].name, "Tulus");
        assert!(
            channels[2]
                .thumbnail
                .as_deref()
                .unwrap()
                .starts_with("https://yt3.")
        );

        let playlists =
            parse_playlists(include_bytes!("../tests/fixtures/playlists.json")).unwrap();
        assert_eq!(playlists.len(), 3);
        assert_eq!(playlists[2].id, "PLzgVPDDV8B8dWJbuhdUcxgW0yLYTJ9-IQ");
        assert_eq!(playlists[2].title, "TULUS - Official Music Videos");
        assert_eq!(playlists[2].channel, "Tulus");

        let odd = br#"{"entries": [7, {"id": "UCSJ4gkVC6NrvII8umztf0Ow", "title": "ok"},
            {"id": "bad id", "title": "x"},
            {"id": "UCSJ4gkVC6NrvII8umztf0Ow", "title": "y", "playlist_count": "x"}]}"#;
        assert_eq!(parse_channels(odd).unwrap().len(), 1);
    }

    #[test]
    fn quality_picks_selector_and_parses_format() {
        assert!(
            Quality::High
                .selector()
                .starts_with("bestaudio[acodec=opus]/")
        );
        assert!(
            Quality::Saver
                .selector()
                .starts_with("worstaudio[acodec=opus][abr>=60]/")
        );
        assert_eq!(Quality::default(), Quality::High);

        let opus: Format = serde_json::from_str(
            r#"{"url": "u", "ext": "webm", "acodec": "opus", "abr": 141.557, "asr": 48000}"#,
        )
        .unwrap();
        let f = opus.audio_format();
        assert_eq!(
            (
                f.codec.as_str(),
                f.bitrate_kbps,
                f.sample_rate,
                f.content_type()
            ),
            ("opus", Some(142), Some(48000), "audio/webm")
        );
        let aac: Format = serde_json::from_str(
            r#"{"url": "u", "ext": "m4a", "acodec": "mp4a.40.2", "abr": 129.5, "asr": 44100}"#,
        )
        .unwrap();
        let f = aac.audio_format();
        assert_eq!(
            (f.codec.as_str(), f.bitrate_kbps, f.content_type()),
            ("aac", Some(130), "audio/mp4")
        );
        assert_eq!(AudioFormat::legacy_m4a().content_type(), "audio/mp4");
    }

    /// yt-dlp's launcher starts the real yt-dlp, which starts deno: all of them have to go.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn dropping_the_guard_kills_grandchildren() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut child = command("sh")
            .args(["-c", "sleep 60 & echo $!; wait"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .await
            .unwrap();
        // Gone, or a zombie nobody has collected yet.
        let running = |pid: &str| {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .is_ok_and(|s| !s.rsplit(')').next().unwrap().starts_with(" Z"))
        };
        let sleep = line.trim();
        assert!(running(sleep));
        drop(KillTree(child.id()));
        assert!(!child.wait().await.unwrap().success());
        for _ in 0..50 {
            if !running(sleep) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("sleep {sleep} outlived its group");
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
        assert!(valid_playlist_id("PLzgVPDDV8B8dWJbuhdUcxgW0yLYTJ9-IQ"));
        for bad in ["PLshort", "PL&list=x0000", &"a".repeat(65)] {
            assert!(!valid_playlist_id(bad), "{bad}");
        }
    }
}
