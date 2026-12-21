//! Cross-device sync through a hidden Drive folder (appDataFolder). Every device writes only its
//! own files and merges everyone else's, so no device can overwrite another's changes:
//!
//! - `device-<id>.json.gz`: the merged library with change times and tombstones (the server's
//!   `/sync/library`) and the synced settings, each with the time it last changed.
//! - `events-<id>-<yyyymm>.json.gz`: plays and listens recorded on that device in one UTC month,
//!   so a long history is uploaded once and only the current months change.
//!
//! - `bg-<sha256>.jpg`: a background image, named by its content so it never changes; the synced
//!   `look.bgImage` says which one to show.
//!
//! Settings merge per key, newest change wins. The library merge happens in the server crate
//! (server/src/sync.rs). Device-specific settings (window, volume, server, updates, the queue)
//! and downloaded audio never sync; the auto-download choice does.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use shared::{SyncEvents, SyncLibrary};

use crate::api::Api;
use crate::google::{Account, OAuth};
use crate::settings::Settings;

/// Settings that follow the user to every device (their keys in settings.json).
pub const SYNCED: [&str; 16] = [
    "theme", "accent", "accentCustom", "lang", "look", "fx", "crossfade", "autoplay", "quality", "autoDownload", "genres",
    "motion", "resume", "closeToTray", "discord", "searchHistory",
];

#[derive(Debug)]
pub enum SyncError {
    Offline,
    /// Google no longer accepts the saved sign-in (revoked, expired, or a password change).
    SignedOut,
    /// Google kept asking to slow down.
    RateLimited,
    Failed(String),
}

pub struct RemoteFile {
    pub id: String,
    pub name: String,
    pub md5: String,
}

/// Where the sync files live: Google Drive's appDataFolder, or a folder in tests.
pub trait Drive {
    fn list(&self) -> Result<Vec<RemoteFile>, SyncError>;
    fn download(&self, id: &str) -> Result<Vec<u8>, SyncError>;
    /// Creates `name`, or replaces the file `id` when given.
    fn upload(&self, name: &str, id: Option<&str>, data: Vec<u8>) -> Result<(), SyncError>;
}

/// This device's sync bookkeeping (sync.json next to settings.json).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct State {
    pub device: String,
    /// The computer the id was made on: a data folder copied to another PC gets a new id, or the
    /// two would write the same files.
    machine: String,
    /// Synced settings as last seen here: (changed at, value).
    settings: BTreeMap<String, (i64, Value)>,
    /// Hash of what was last uploaded per own file name.
    uploaded: BTreeMap<String, String>,
    /// md5 of the other devices' event files already imported, by Drive file id.
    imported: BTreeMap<String, String>,
    /// Own events since this (unix seconds) are re-read each sync; older months are uploaded.
    events_since: i64,
    pub last_sync: Option<i64>,
    /// Set when a run finished as the account was left (a switch or quitting), so everything
    /// in its library is in Drive; cleared when the account is opened again.
    pub clean: bool,
}

impl State {
    pub fn load(path: &Path) -> State {
        let mut s: State = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let machine = std::env::var("COMPUTERNAME").unwrap_or_default();
        if s.device.is_empty() || s.machine != machine {
            s = State { device: crate::google::random_bytes::<16>().iter().map(|b| format!("{b:02x}")).collect(), machine, ..State::default() };
        }
        s
    }

    pub fn save(&self, path: &Path) {
        let Ok(json) = serde_json::to_string_pretty(self) else { return };
        let tmp = path.with_extension("json.tmp");
        if let Err(e) = std::fs::write(&tmp, json).and_then(|()| std::fs::rename(&tmp, path)) {
            eprintln!("sync.json: {e}");
        }
    }
}

#[derive(Serialize, Deserialize)]
struct DeviceFile {
    v: u32,
    device: String,
    /// The computer's name, to tell devices apart when looking at the files.
    name: String,
    library: SyncLibrary,
    settings: BTreeMap<String, (i64, Value)>,
}

/// The synced settings as JSON values, keyed like settings.json.
pub fn synced_settings(s: &Settings) -> BTreeMap<String, Value> {
    let Ok(Value::Object(all)) = serde_json::to_value(s) else { return BTreeMap::new() };
    all.into_iter().filter(|(k, _)| SYNCED.contains(&k.as_str())).collect()
}

/// `s` with `values` written over it; values that don't parse leave `s` as it was.
pub fn with_synced(s: &Settings, values: &BTreeMap<String, Value>) -> Settings {
    let Ok(Value::Object(mut all)) = serde_json::to_value(s) else { return s.clone() };
    for (k, v) in values {
        all.insert(k.clone(), v.clone());
    }
    serde_json::from_value(Value::Object(all)).unwrap_or_else(|_| s.clone())
}

pub struct Outcome {
    pub library_changed: bool,
    pub events_added: usize,
    /// Synced settings that another device changed, to apply here.
    pub settings: BTreeMap<String, Value>,
    /// The background image file was replaced with another device's.
    pub background: bool,
}

fn gzip(json: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(json).expect("writing to memory");
    e.finish().expect("writing to memory")
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>, SyncError> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(data).read_to_end(&mut out).map_err(|e| SyncError::Failed(format!("unreadable sync file: {e}")))?;
    Ok(out)
}

pub fn hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn local(e: String) -> SyncError {
    SyncError::Failed(format!("library: {e}"))
}

/// "202612" for a time in December 2026 (UTC).
fn month(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0).map_or_else(|| "000000".into(), |t| t.format("%Y%m").to_string())
}

/// Start of the month before the one holding `secs` (UTC), in unix seconds.
fn previous_month_start(secs: i64) -> i64 {
    use chrono::Datelike;
    let Some(t) = chrono::DateTime::from_timestamp(secs, 0) else { return 0 };
    let (y, m) = if t.month() == 1 { (t.year() - 1, 12) } else { (t.year(), t.month() - 1) };
    chrono::NaiveDate::from_ymd_opt(y, m, 1).and_then(|d| d.and_hms_opt(0, 0, 0)).map_or(0, |d| d.and_utc().timestamp())
}

/// One full sync: merge the other devices' files into the local library and settings, then
/// upload this device's files where they changed. `settings` is the current synced settings;
/// `bg` is where the background image is kept.
pub fn run(api: &Api, drive: &dyn Drive, state: &mut State, settings: &BTreeMap<String, Value>, bg: &Path, now_ms: i64) -> Result<Outcome, SyncError> {
    // Settings changed here since the last sync get a change time. Ones never seen count as
    // older than any real change, defaults oldest, so a fresh install takes the user's settings.
    let defaults = synced_settings(&Settings::default());
    for (k, v) in settings {
        match state.settings.get(k) {
            Some((_, seen)) if seen == v => {}
            Some(_) => {
                state.settings.insert(k.clone(), (now_ms, v.clone()));
            }
            None => {
                state.settings.insert(k.clone(), (i64::from(defaults.get(k) != Some(v)), v.clone()));
            }
        }
    }

    let files = drive.list()?;
    let me = state.device.clone();
    let own_device = format!("device-{me}.json.gz");
    let mut libraries = Vec::new();
    for f in files.iter().filter(|f| f.name.starts_with("device-") && f.name != own_device) {
        let Ok(d) = serde_json::from_slice::<DeviceFile>(&gunzip(&drive.download(&f.id)?)?) else {
            eprintln!("sync: skipped unreadable {}", f.name);
            continue;
        };
        for (k, (at, v)) in d.settings.into_iter().filter(|(k, _)| SYNCED.contains(&k.as_str())) {
            let newer = state.settings.get(&k).is_none_or(|(l_at, l_v)| (at, v.to_string()) > (*l_at, l_v.to_string()));
            if newer {
                state.settings.insert(k, (at, v));
            }
        }
        libraries.push(d.library);
    }
    let library_changed = !libraries.is_empty() && api.post::<_, bool>("/sync/library", &libraries).map_err(local)?;

    let mut events_added = 0;
    for f in &files {
        let Some(device) = f.name.strip_prefix("events-").and_then(|n| n.strip_suffix(".json.gz")).and_then(|n| n.rsplit_once('-')).map(|(d, _)| d) else { continue };
        if device == me || state.imported.get(&f.id) == Some(&f.md5) {
            continue;
        }
        let Ok(ev) = serde_json::from_slice::<SyncEvents>(&gunzip(&drive.download(&f.id)?)?) else {
            eprintln!("sync: skipped unreadable {}", f.name);
            continue;
        };
        events_added += api.post::<_, usize>(&format!("/sync/events/{device}"), &ev).map_err(local)?;
        state.imported.insert(f.id.clone(), f.md5.clone());
    }

    // Before the device file, so no device sees a bgImage whose file is not in Drive yet.
    // ponytail: replaced images stay in Drive; delete unused bg-*.jpg if the space matters.
    let want = state.settings.get("look").and_then(|(_, v)| v.get("bgImage")?.as_str()).unwrap_or_default().to_string();
    let name = format!("bg-{want}.jpg");
    let have = std::fs::read(bg).ok();
    let mut background = false;
    if !want.is_empty() && have.as_deref().map(hash).as_deref() != Some(want.as_str()) {
        if let Some(f) = files.iter().find(|f| f.name == name) {
            let data = drive.download(&f.id)?;
            if hash(&data) == want {
                let tmp = bg.with_extension("jpg.tmp");
                std::fs::write(&tmp, &data).and_then(|()| std::fs::rename(&tmp, bg)).map_err(|e| SyncError::Failed(format!("background: {e}")))?;
                background = true;
            }
        }
    } else if let Some(data) = have.filter(|_| !want.is_empty() && !files.iter().any(|f| f.name == name)) {
        drive.upload(&name, None, data)?;
    }

    let mut uploads: Vec<(String, Vec<u8>)> = Vec::new();
    let device_file = DeviceFile {
        v: 1,
        device: me.clone(),
        name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        library: api.get("/sync/library").map_err(local)?,
        settings: state.settings.iter().filter(|(k, _)| SYNCED.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect(),
    };
    uploads.push((own_device, serde_json::to_vec(&device_file).map_err(|e| SyncError::Failed(e.to_string()))?));
    let own: SyncEvents = api.get(&format!("/sync/events?since={}", state.events_since)).map_err(local)?;
    let mut months: BTreeMap<String, SyncEvents> = BTreeMap::new();
    for p in own.plays {
        months.entry(month(p.played_at)).or_default().plays.push(p);
    }
    for l in own.listens {
        months.entry(month(l.started_at)).or_default().listens.push(l);
    }
    for (m, ev) in months {
        uploads.push((format!("events-{me}-{m}.json.gz"), serde_json::to_vec(&ev).map_err(|e| SyncError::Failed(e.to_string()))?));
    }
    for (name, json) in uploads {
        let h = hash(&json);
        let existing = files.iter().find(|f| f.name == name).map(|f| f.id.as_str());
        if existing.is_some() && state.uploaded.get(&name) == Some(&h) {
            continue;
        }
        drive.upload(&name, existing, gzip(&json))?;
        state.uploaded.insert(name, h);
    }
    state.events_since = previous_month_start(now_ms / 1000);
    state.last_sync = Some(now_ms);

    let changed = state.settings.iter().filter(|(k, (_, v))| settings.get(*k).is_some_and(|cur| cur != v)).map(|(k, (_, v))| (k.clone(), v.clone())).collect();
    Ok(Outcome { library_changed, events_added, settings: changed, background })
}

/// Google Drive's appDataFolder: only this app can see the files, and it sees nothing else.
pub struct GoogleDrive {
    pub oauth: Arc<OAuth>,
    pub account: Arc<Account>,
    pub http: Client,
}

const FILES: &str = "https://www.googleapis.com/drive/v3/files";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files";

impl GoogleDrive {
    pub fn new(oauth: Arc<OAuth>, account: Arc<Account>, timeout: Duration) -> GoogleDrive {
        let http = Client::builder().connect_timeout(Duration::from_secs(15)).timeout(timeout).build().expect("HTTP client");
        GoogleDrive { oauth, account, http }
    }

    /// Sends with a fresh token: refreshes once on 401 and backs off on 429, 5xx and rate-limit
    /// 403s.
    fn send(&self, req: impl Fn(&Client) -> RequestBuilder) -> Result<Response, SyncError> {
        let mut refreshed = false;
        let mut wait = Duration::from_secs(1);
        for _ in 0..5 {
            let token = self.account.access_token(&self.oauth, &self.http)?;
            let res = req(&self.http).bearer_auth(token).send().map_err(|e| if e.is_timeout() || e.is_connect() { SyncError::Offline } else { SyncError::Failed(e.to_string()) })?;
            let status = res.status().as_u16();
            if res.status().is_success() {
                return Ok(res);
            }
            let body = res.text().unwrap_or_default();
            let rate_limited = status == 429 || status >= 500 || (status == 403 && body.contains("ateLimitExceeded"));
            match status {
                401 if !refreshed => {
                    self.account.invalidate();
                    refreshed = true;
                }
                401 => return Err(SyncError::SignedOut),
                _ if rate_limited => {
                    std::thread::sleep(wait + Duration::from_millis(u64::from(crate::google::random_bytes::<1>()[0]) * 4));
                    wait *= 2;
                }
                _ if body.contains("accessNotConfigured") || body.contains("SERVICE_DISABLED") => {
                    return Err(SyncError::Failed("The Google Drive API is not turned on for this app's Google Cloud project.".into()));
                }
                _ => {
                    let msg = serde_json::from_str::<Value>(&body).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_default();
                    return Err(SyncError::Failed(format!("Google Drive answered {status}: {msg}")));
                }
            }
        }
        Err(SyncError::RateLimited)
    }
}

impl Drive for GoogleDrive {
    fn list(&self) -> Result<Vec<RemoteFile>, SyncError> {
        let mut out = Vec::new();
        let mut page = String::new();
        loop {
            let res = self.send(|c| {
                let mut q = vec![("spaces", "appDataFolder"), ("fields", "nextPageToken,files(id,name,md5Checksum)"), ("pageSize", "1000")];
                if !page.is_empty() {
                    q.push(("pageToken", &page));
                }
                c.get(FILES).query(&q)
            })?;
            let v: Value = res.json().map_err(|e| SyncError::Failed(e.to_string()))?;
            for f in v["files"].as_array().into_iter().flatten() {
                let s = |k: &str| f[k].as_str().unwrap_or_default().to_string();
                out.push(RemoteFile { id: s("id"), name: s("name"), md5: s("md5Checksum") });
            }
            match v["nextPageToken"].as_str() {
                Some(t) => page = t.to_string(),
                None => return Ok(out),
            }
        }
    }

    fn download(&self, id: &str) -> Result<Vec<u8>, SyncError> {
        let res = self.send(|c| c.get(format!("{FILES}/{id}")).query(&[("alt", "media")]))?;
        res.bytes().map(|b| b.to_vec()).map_err(|e| SyncError::Failed(e.to_string()))
    }

    fn upload(&self, name: &str, id: Option<&str>, data: Vec<u8>) -> Result<(), SyncError> {
        match id {
            Some(id) => self.send(|c| c.patch(format!("{UPLOAD}/{id}")).query(&[("uploadType", "media")]).header("Content-Type", "application/gzip").body(data.clone()))?,
            None => {
                let boundary = format!("ambatune{}", crate::google::random_bytes::<8>().iter().map(|b| format!("{b:02x}")).collect::<String>());
                let meta = serde_json::json!({ "name": name, "parents": ["appDataFolder"] });
                let mut body = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: application/gzip\r\n\r\n").into_bytes();
                body.extend_from_slice(&data);
                body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
                self.send(|c| c.post(UPLOAD).query(&[("uploadType", "multipart")]).header("Content-Type", format!("multipart/related; boundary={boundary}")).body(body.clone()))?
            }
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use shared::{NewPlaylist, Playlist, Track};

    /// A shared folder standing in for appDataFolder; the file name is its id.
    struct FolderDrive {
        dir: PathBuf,
        uploads: Mutex<Vec<String>>,
    }

    impl Drive for FolderDrive {
        fn list(&self) -> Result<Vec<RemoteFile>, SyncError> {
            let mut out = Vec::new();
            for e in std::fs::read_dir(&self.dir).map_err(|e| SyncError::Failed(e.to_string()))? {
                let e = e.unwrap();
                let name = e.file_name().to_string_lossy().into_owned();
                let md5 = hash(&std::fs::read(e.path()).unwrap());
                out.push(RemoteFile { id: name.clone(), name, md5 });
            }
            Ok(out)
        }

        fn download(&self, id: &str) -> Result<Vec<u8>, SyncError> {
            std::fs::read(self.dir.join(id)).map_err(|e| SyncError::Failed(e.to_string()))
        }

        fn upload(&self, name: &str, id: Option<&str>, data: Vec<u8>) -> Result<(), SyncError> {
            assert_eq!(id.is_some(), self.dir.join(name).exists(), "update only existing files");
            self.uploads.lock().unwrap().push(name.to_string());
            std::fs::write(self.dir.join(name), data).map_err(|e| SyncError::Failed(e.to_string()))
        }
    }

    /// One Ambatune install: its own data folder and in-process server, like the real app.
    struct Device {
        api: Api,
        state: State,
        settings: Settings,
        bg: PathBuf,
    }

    fn device(root: &Path, name: &str) -> Device {
        let data_dir = root.join(name);
        std::fs::create_dir_all(&data_dir).unwrap();
        let bg = data_dir.join("background.jpg");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let config = server::Config { data_dir, ytdlp: None, js_runtime: "node".into() };
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async { server::serve(tokio::net::TcpListener::from_std(listener).unwrap(), config).await.unwrap() });
        });
        let api = Api::new(format!("http://127.0.0.1:{port}"));
        for _ in 0..100 {
            if api.get::<Vec<Playlist>>("/playlists").is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let state = State { device: format!("{name}0000"), ..State::default() };
        Device { api, state, settings: Settings::default(), bg }
    }

    impl Device {
        fn sync(&mut self, drive: &FolderDrive) -> Outcome {
            let synced = synced_settings(&self.settings);
            let out = run(&self.api, drive, &mut self.state, &synced, &self.bg, crate::now_ms()).unwrap();
            self.settings = with_synced(&self.settings, &out.settings);
            out
        }

        fn playlist(&self, name: &str) -> Vec<String> {
            let ps: Vec<Playlist> = self.api.get("/playlists").unwrap();
            let Some(p) = ps.iter().find(|p| p.name == name) else { return Vec::new() };
            let tracks: Vec<Track> = self.api.get(&format!("/playlists/{}/tracks", p.id)).unwrap();
            tracks.into_iter().map(|t| t.title).collect()
        }

        fn add(&self, playlist: &str, title: &str) {
            let ps: Vec<Playlist> = self.api.get("/playlists").unwrap();
            let p = ps.iter().find(|p| p.name == playlist).unwrap();
            self.api.post::<_, Value>(&format!("/playlists/{}/tracks", p.id), &track(title)).unwrap();
        }

        fn count(&self, what: &str) -> usize {
            self.api.get::<Vec<Value>>(what).unwrap().len()
        }
    }

    fn track(title: &str) -> Track {
        Track { id: format!("{title:x<11}")[..11].to_string(), title: title.into(), channel: "c".into(), channel_id: "UCSJ4gkVC6NrvII8umztf0Ow".into(), duration: 180 }
    }

    #[test]
    fn the_background_image_follows_the_account() {
        let root = std::env::temp_dir().join(format!("ambatune-sync-bg-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let drive = FolderDrive { dir: root.join("drive"), uploads: Mutex::new(Vec::new()) };
        std::fs::create_dir_all(&drive.dir).unwrap();
        let (mut a, mut b) = (device(&root, "a"), device(&root, "b"));

        let image = b"not really a jpeg".to_vec();
        std::fs::write(&a.bg, &image).unwrap();
        a.settings.look.bg_type = "image".into();
        a.settings.look.bg_image = hash(&image);
        a.sync(&drive);
        assert!(b.sync(&drive).background);
        assert_eq!(std::fs::read(&b.bg).unwrap(), image);
        assert_eq!(b.settings.look.bg_image, hash(&image));
        assert!(!b.sync(&drive).background, "an image already here is not fetched again");

        // A newer image on B replaces A's.
        let newer = b"another image".to_vec();
        std::fs::write(&b.bg, &newer).unwrap();
        b.settings.look.bg_image = hash(&newer);
        b.sync(&drive);
        assert!(a.sync(&drive).background);
        assert_eq!(std::fs::read(&a.bg).unwrap(), newer);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn two_devices_merge_through_a_shared_folder() {
        let root = std::env::temp_dir().join(format!("ambatune-sync-e2e-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let drive = FolderDrive { dir: root.join("drive"), uploads: Mutex::new(Vec::new()) };
        std::fs::create_dir_all(&drive.dir).unwrap();
        let (mut a, mut b) = (device(&root, "a"), device(&root, "b"));

        // A has a library and its own settings; B is a fresh install.
        a.api.post::<_, Playlist>("/playlists", &NewPlaylist { name: "Road trip".into(), description: None }).unwrap();
        a.add("Road trip", "one");
        a.add("Road trip", "two");
        a.api.put(&format!("/likes/{}", track("liked").id), &track("liked")).unwrap();
        a.api.post::<_, Value>("/history", &track("one")).unwrap();
        a.settings.theme = "light".into();
        a.settings.volume = 0.2;
        a.sync(&drive);
        let first = b.sync(&drive);
        assert!(first.library_changed);
        assert_eq!(first.events_added, 1);
        assert_eq!(b.playlist("Road trip"), ["one", "two"]);
        assert_eq!(b.count("/likes"), 1);
        assert_eq!(b.count("/history"), 1);
        assert_eq!(b.settings.theme, "light", "a fresh install takes the user's settings");
        assert_eq!(b.settings.volume, 1.0, "volume stays per device");

        // Both change things while apart.
        a.add("Road trip", "three");
        b.add("Road trip", "four");
        b.api.delete(&format!("/likes/{}", track("liked").id)).unwrap();
        b.settings.accent = "blue".into();
        a.api.post::<_, Value>("/history", &track("two")).unwrap();
        for _ in 0..2 {
            a.sync(&drive);
            b.sync(&drive);
        }
        let mut got = a.playlist("Road trip");
        assert_eq!(got, b.playlist("Road trip"));
        got.sort();
        assert_eq!(got, ["four", "one", "three", "two"]);
        assert_eq!((a.count("/likes"), b.count("/likes")), (0, 0));
        assert_eq!((a.count("/history"), b.count("/history")), (2, 2));
        assert_eq!(a.settings.accent, "blue");
        assert_eq!(a.settings.theme, "light");

        // Nothing new: nothing is uploaded again.
        drive.uploads.lock().unwrap().clear();
        let quiet = a.sync(&drive);
        assert!(!quiet.library_changed && quiet.events_added == 0 && quiet.settings.is_empty());
        assert!(drive.uploads.lock().unwrap().is_empty(), "{:?}", drive.uploads.lock().unwrap());
        let mut names: Vec<_> = drive.list().unwrap().into_iter().map(|f| f.name).collect();
        names.sort();
        let m = month(crate::now_ms() / 1000);
        assert_eq!(names, ["device-a0000.json.gz".to_string(), "device-b0000.json.gz".into(), format!("events-a0000-{m}.json.gz")]);
        std::fs::remove_dir_all(&root).ok();
    }

    fn playlists(api: &Api) -> Vec<String> {
        api.get::<Vec<Playlist>>("/playlists").unwrap().into_iter().map(|p| p.name).collect()
    }

    /// What one account's Drive holds, as text.
    fn drive_text(drive: &FolderDrive) -> String {
        drive.list().unwrap().iter().map(|f| String::from_utf8(gunzip(&drive.download(&f.id).unwrap()).unwrap()).unwrap()).collect()
    }

    /// Two Google accounts and the library without one on one PC. Each library gets its own
    /// server on its own folder (a switch stops one and starts the next), its own sync state and
    /// its own Drive, and none of them sees another's playlists, likes or history.
    #[test]
    fn accounts_keep_their_libraries_apart() {
        let root = std::env::temp_dir().join(format!("ambatune-accounts-e2e-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root).unwrap();
        let tools = root.join("no-tools");
        let start = |p: Option<&str>| {
            let s = crate::backend::start(&crate::profiles::dir(&root, p), &tools, false).unwrap();
            let api = Api::new(s.url.clone());
            (s, api)
        };
        let drive = |name: &str| {
            let d = FolderDrive { dir: root.join(name), uploads: Mutex::new(Vec::new()) };
            std::fs::create_dir_all(&d.dir).unwrap();
            d
        };
        let sync = |api: &Api, drive: &FolderDrive, sub: &str| {
            let path = crate::profiles::dir(&root, Some(sub)).join("sync.json");
            let mut state = State::load(&path);
            run(api, drive, &mut state, &synced_settings(&Settings::default()), &path.with_file_name("background.jpg"), crate::now_ms()).unwrap();
            state.save(&path);
            state.device
        };
        let likes = |api: &Api| api.get::<Vec<Value>>("/likes").unwrap().len();
        let history = |api: &Api| api.get::<Vec<Value>>("/history").unwrap().len();

        // Used offline before any sign-in: nothing here needs Google.
        let (local, api) = start(None);
        api.post::<_, Playlist>("/playlists", &NewPlaylist { name: "Mine".into(), description: None }).unwrap();
        api.put(&format!("/likes/{}", track("liked").id), &track("liked")).unwrap();
        api.post::<_, Value>("/history", &track("one")).unwrap();
        local.stop();

        // First sign-in, "Use your current library": the stopped server let go of the database.
        crate::profiles::adopt_root_library(&root, "1", false).unwrap();
        let (a, api_a) = start(Some("1"));
        assert!(playlists(&api_a).contains(&"Mine".to_string()));
        assert_eq!((likes(&api_a), history(&api_a)), (1, 1));
        let (drive_a, drive_b) = (drive("drive-a"), drive("drive-b"));
        let device_a = sync(&api_a, &drive_a, "1");
        a.stop();

        // A second account starts fresh and syncs to its own Drive.
        let (b, api_b) = start(Some("2"));
        assert!(!playlists(&api_b).contains(&"Mine".to_string()));
        assert_eq!((likes(&api_b), history(&api_b)), (0, 0));
        api_b.post::<_, Playlist>("/playlists", &NewPlaylist { name: "Theirs".into(), description: None }).unwrap();
        sync(&api_b, &drive_b, "2");
        b.stop();

        // The library without an account was moved out, so it is empty now.
        let (local, api) = start(None);
        let names = playlists(&api);
        assert!(!names.contains(&"Mine".to_string()) && !names.contains(&"Theirs".to_string()));
        assert_eq!((likes(&api), history(&api)), (0, 0));
        local.stop();

        // Back to the first account: its library and sync state are as it was left.
        let (a, api_a) = start(Some("1"));
        let names = playlists(&api_a);
        assert!(names.contains(&"Mine".to_string()) && !names.contains(&"Theirs".to_string()));
        assert_eq!(likes(&api_a), 1);
        assert_eq!(sync(&api_a, &drive_a, "1"), device_a, "same device in the same account");
        a.stop();

        let (text_a, text_b) = (drive_text(&drive_a), drive_text(&drive_b));
        assert!(text_a.contains("Mine") && !text_a.contains("Theirs"));
        assert!(text_b.contains("Theirs") && !text_b.contains("Mine"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn months_and_settings_helpers() {
        assert_eq!(month(1_766_000_000), "202512");
        assert_eq!(previous_month_start(1_767_225_600 + 5), 1_764_547_200, "Jan 2026 -> Dec 2025");
        let s = Settings { crossfade: 4.0, close_to_tray: "0".into(), ..Settings::default() };
        let synced = synced_settings(&s);
        assert_eq!(synced.len(), SYNCED.len());
        assert!(synced.contains_key("closeToTray") && !synced.contains_key("volume") && !synced.contains_key("session"));
        let mut other = BTreeMap::new();
        other.insert("crossfade".to_string(), Value::from(7.0));
        other.insert("theme".to_string(), Value::from(5));
        let merged = with_synced(&s, &other);
        assert_eq!((merged.crossfade, merged.theme.as_str()), (4.0, "dark"), "a bad value changes nothing");
        other.remove("theme");
        assert_eq!(with_synced(&s, &other).crossfade, 7.0);
    }

    #[test]
    fn a_copied_data_folder_gets_its_own_device_id() {
        let path = std::env::temp_dir().join(format!("ambatune-sync-state-{}.json", std::process::id()));
        let mut s = State::load(&path);
        assert_eq!(s.device.len(), 32);
        s.last_sync = Some(5);
        s.save(&path);
        assert_eq!(State::load(&path).device, s.device);
        s.machine = "OTHER-PC".into();
        s.save(&path);
        assert_ne!(State::load(&path).device, s.device);
        std::fs::remove_file(&path).ok();
    }
}
