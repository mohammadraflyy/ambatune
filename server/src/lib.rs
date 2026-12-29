mod daily;
mod db;
mod discover;
mod imports;
mod lyrics;
mod meta;
mod radio;
mod source;
mod stats;
mod sync;
mod taste;
mod ytdlp;

use std::collections::{HashMap, HashSet};
use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use rusqlite::Connection;
use serde::Deserialize;
use shared::{
    ApiError, ChannelSource, Download, DownloadStatus, Health, HiddenItem, HiddenKind, Home, ImportJob,
    ImportPlaylist, ImportStarted, ImportStatus, Lyrics, Mix, MoveTrack, NewHidden, NewImport,
    NewListen, NewPlaylist, Playlist, SearchKind, SongMeta, Stats, StatsRange, Track,
    UnmatchedSong,
};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::{OnceCell, Semaphore};
use tokio::task::JoinHandle;
use tower_http::cors::{AllowOrigin, CorsLayer};

/// Shared slots for work in progress, keyed by id, so concurrent callers await one run.
type InFlight<T> = Mutex<HashMap<String, Arc<OnceCell<T>>>>;

struct AppState {
    db: Mutex<Connection>,
    http: reqwest::Client,
    /// Resolved stream URLs by `stream_key`, with whether googlevideo has already served a
    /// range for them.
    streams: Mutex<HashMap<String, (ytdlp::Resolved, bool)>>,
    resolving: InFlight<Result<ytdlp::Resolved, String>>,
    /// The one background yt-dlp allowed at a time; searches and playback never wait on it.
    background: Semaphore,
    /// Prepares and home sections each queue here first, so at most one of either is ahead of
    /// anything else waiting for `background`.
    prepares: Semaphore,
    sections: Semaphore,
    /// yt-dlp-backed home sections by key ("mix:<id>", "pl:<key>"), with fetch time.
    lists: Mutex<HashMap<String, (Instant, Vec<Track>)>>,
    /// Section fetches under way, so a /home asked again while one runs waits for it.
    fetching: InFlight<Result<Vec<Track>, String>>,
    ytdlp_version: OnceCell<String>,
    data_dir: PathBuf,
    /// Waiting or running downloads by video id, so a delete can cancel them.
    download_tasks: Mutex<HashMap<String, JoinHandle<()>>>,
    download_slots: Semaphore,
    /// Daily mixes and the local date they were built for.
    daily: Mutex<Option<(chrono::NaiveDate, Vec<Mix>)>>,
    /// Import jobs by id; finished ones are dropped after IMPORT_KEEP.
    imports: Mutex<HashMap<String, ImportEntry>>,
}

struct ImportEntry {
    job: ImportJob,
    finished: Option<Instant>,
    task: Option<JoinHandle<()>>,
}

impl AppState {
    fn download_path(&self, id: &str, ext: &str) -> PathBuf {
        self.data_dir.join("downloads").join(format!("{id}.{ext}"))
    }
    /// Where yt-dlp writes until the download completes (see `ytdlp::download`).
    fn part_path(&self, id: &str, ext: &str) -> PathBuf {
        self.data_dir
            .join("downloads")
            .join(format!("{id}.part.{ext}"))
    }
    /// The finished download of `id` and its format, if its file is on disk.
    fn downloaded(&self, id: &str) -> Option<(PathBuf, ytdlp::AudioFormat)> {
        let format = match db::download_format(&self.db.lock().unwrap(), id) {
            Ok(f) => f?,
            Err(e) => {
                eprintln!("download {id}: db error: {e}");
                return None;
            }
        };
        let path = self.download_path(id, &format.container);
        path.is_file().then_some((path, format))
    }
    fn cover_path(&self, id: i64, ext: &str) -> PathBuf {
        self.data_dir.join("covers").join(format!("{id}.{ext}"))
    }
}

type Shared = State<Arc<AppState>>;

struct AppError(StatusCode, String);

impl AppError {
    fn bad_request(msg: &str) -> Self {
        AppError(StatusCode::BAD_REQUEST, msg.to_string())
    }
    fn not_found() -> Self {
        AppError(StatusCode::NOT_FOUND, "not found".to_string())
    }
    fn bad_gateway(msg: String) -> Self {
        eprintln!("upstream error: {msg}");
        AppError(StatusCode::BAD_GATEWAY, msg)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("db error: {e}");
        AppError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "database error".to_string(),
        )
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        eprintln!("file error: {e}");
        AppError(StatusCode::INTERNAL_SERVER_ERROR, "file error".to_string())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.0, Json(ApiError { error: self.1 })).into_response()
    }
}

type ApiResult<T> = Result<T, AppError>;

pub struct Config {
    /// Holds ambatune.db, downloads/ and covers/.
    pub data_dir: PathBuf,
    /// A bundled yt-dlp; `None` uses yt-dlp from PATH.
    pub ytdlp: Option<String>,
    /// yt-dlp's `--js-runtimes` value, e.g. `node` or `deno:<path>`.
    pub js_runtime: String,
}

/// Serves the API on `listener` until the runtime shuts down; errors only while setting up.
pub async fn serve(listener: tokio::net::TcpListener, config: Config) -> Result<(), String> {
    serve_until(listener, config, std::future::pending()).await
}

/// Like `serve`, but stops taking connections once `shutdown` resolves and returns when the
/// requests already running have finished.
pub async fn serve_until(
    listener: tokio::net::TcpListener,
    config: Config,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    let data_dir = config.data_dir;
    for sub in ["downloads", "covers"] {
        std::fs::create_dir_all(data_dir.join(sub))
            .map_err(|e| format!("create {}: {e}", data_dir.join(sub).display()))?;
    }
    let db_path = data_dir.join("ambatune.db");
    let conn = db::open(&db_path.to_string_lossy())
        .map_err(|e| format!("open {}: {e}", db_path.display()))?;
    ytdlp::configure(config.ytdlp, config.js_runtime);
    ytdlp::spawn_self_update();
    let state = Arc::new(AppState {
        db: Mutex::new(conn),
        http: reqwest::Client::new(),
        streams: Mutex::new(HashMap::new()),
        resolving: Mutex::new(HashMap::new()),
        background: Semaphore::new(1),
        prepares: Semaphore::new(1),
        sections: Semaphore::new(1),
        lists: Mutex::new(HashMap::new()),
        fetching: Mutex::new(HashMap::new()),
        ytdlp_version: OnceCell::new(),
        data_dir,
        download_tasks: Mutex::new(HashMap::new()),
        download_slots: Semaphore::new(2),
        daily: Mutex::new(None),
        imports: Mutex::new(HashMap::new()),
    });
    let unfinished = db::requeue_unfinished(&state.db.lock().unwrap())
        .map_err(|e| format!("read downloads: {e}"))?;
    for id in unfinished {
        spawn_download(&state, id);
    }
    let app = Router::new()
        .route("/search", get(search))
        .route("/channels/{channel_id}/tracks", get(channel_tracks))
        .route("/channels/{channel_id}/source", put(set_channel_source))
        .route("/channels/{channel_id}/radio", get(channel_radio))
        .route("/tracks/{id}/stream", get(stream))
        .route("/tracks/{id}/prepare", post(prepare_track))
        .route("/tracks/{id}/format", get(track_format))
        .route("/tracks/{id}/radio", get(radio))
        .route("/tracks/{id}/alternative", get(alternative))
        .route("/tracks/{id}/lyrics", get(track_lyrics))
        .route("/tracks/{id}/meta", get(track_meta))
        .route("/yt-playlists/{id}/tracks", get(yt_playlist_tracks))
        .route("/playlists", get(list_playlists).post(create_playlist))
        .route("/playlists/import", post(import_playlist))
        .route("/imports", post(start_import))
        .route(
            "/imports/{job_id}",
            get(import_status).delete(cancel_import),
        )
        .route(
            "/playlists/{id}",
            put(update_playlist).delete(delete_playlist),
        )
        .route(
            "/playlists/{id}/cover",
            get(playlist_cover).put(set_cover).delete(delete_cover),
        )
        .route(
            "/playlists/{id}/tracks",
            get(playlist_tracks).post(add_track),
        )
        .route("/playlists/{id}/tracks/order", put(move_track))
        .route("/playlists/{id}/tracks/bulk", post(add_tracks))
        .route("/playlists/{id}/tracks/{position}", delete(remove_track))
        .route("/likes", get(likes))
        .route("/likes/ids", get(like_ids))
        .route("/likes/{id}", put(like).delete(unlike))
        .route("/hidden", get(list_hidden))
        .route("/hidden/{kind}/{id}", put(hide).delete(unhide))
        .route("/downloads", get(list_downloads))
        .route(
            "/downloads/{id}",
            post(start_download).delete(cancel_download),
        )
        .route("/history", get(history).post(record_play))
        .route("/home", get(home))
        .route("/listens", post(record_listen))
        .route("/stats", get(stats))
        .route("/health", get(health))
        // Sync bodies hold the whole library or a month of history.
        .route(
            "/sync/library",
            get(sync_library)
                .post(apply_library)
                .layer(DefaultBodyLimit::max(SYNC_BODY_LIMIT)),
        )
        .route("/sync/events", get(sync_events))
        .route(
            "/sync/events/{device}",
            post(add_events).layer(DefaultBodyLimit::max(SYNC_BODY_LIMIT)),
        )
        .layer(cors())
        .with_state(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(|e| format!("server error: {e}"))
}

const AUDIO_CODEC: HeaderName = HeaderName::from_static("x-audio-codec");
const AUDIO_BITRATE: HeaderName = HeaderName::from_static("x-audio-bitrate");
const AUDIO_SAMPLERATE: HeaderName = HeaderName::from_static("x-audio-samplerate");

fn cors() -> CorsLayer {
    CorsLayer::new()
        // Only the Tauri webview and local pages: any other site the user visits must not
        // be able to drive this unauthenticated server from their browser.
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            trusted_origin(origin.as_bytes())
        }))
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE])
        .expose_headers([
            header::CONTENT_RANGE,
            header::CONTENT_LENGTH,
            header::ACCEPT_RANGES,
            AUDIO_CODEC,
            AUDIO_BITRATE,
            AUDIO_SAMPLERATE,
        ])
}

/// Content-Type and X-Audio-* headers describing the audio a stream serves.
fn audio_headers(
    out: axum::http::response::Builder,
    f: &ytdlp::AudioFormat,
) -> axum::http::response::Builder {
    let mut out = out
        .header(header::CONTENT_TYPE, f.content_type())
        .header(AUDIO_CODEC, &f.codec);
    if let Some(b) = f.bitrate_kbps {
        out = out.header(AUDIO_BITRATE, b);
    }
    if let Some(r) = f.sample_rate {
        out = out.header(AUDIO_SAMPLERATE, r);
    }
    out
}

fn trusted_origin(origin: &[u8]) -> bool {
    let Ok(origin) = std::str::from_utf8(origin) else {
        return false;
    };
    if origin == "tauri://localhost" || origin == "http://tauri.localhost" {
        return true;
    }
    let host = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or("");
    let host = host.rsplit_once(':').map_or(host, |(h, port)| {
        if port.bytes().all(|b| b.is_ascii_digit()) {
            h
        } else {
            ""
        }
    });
    host == "localhost" || host == "127.0.0.1"
}

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    q: String,
    #[serde(default)]
    kind: SearchKind,
}

async fn search(State(s): Shared, Query(p): Query<SearchParams>) -> ApiResult<Response> {
    if p.q.trim().is_empty() || p.q.chars().count() > 200 {
        return Err(AppError::bad_request("q must be 1-200 characters"));
    }
    Ok(match p.kind {
        SearchKind::Tracks => {
            let tracks = ytdlp::search(&p.q, 20)
                .await
                .map_err(AppError::bad_gateway)?;
            let registry = channel_registry(&s, &tracks);
            let tracks = authentic_first(tracks, &p.q, &registry);
            prefetch(&s, tracks.iter().take(4));
            Json(tracks).into_response()
        }
        SearchKind::Channels => Json(
            ytdlp::search_channels(&p.q)
                .await
                .map_err(AppError::bad_gateway)?,
        )
        .into_response(),
        SearchKind::Playlists => Json(
            ytdlp::search_playlists(&p.q)
                .await
                .map_err(AppError::bad_gateway)?,
        )
        .into_response(),
    })
}

async fn yt_playlist_tracks(
    State(s): Shared,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<Track>>> {
    if !ytdlp::valid_playlist_id(&id) {
        return Err(AppError::bad_request("invalid playlist id"));
    }
    let (_, tracks) = ytdlp::playlist(&id).await.map_err(AppError::bad_gateway)?;
    prefetch(&s, tracks.iter().take(4));
    Ok(Json(tracks))
}

async fn channel_tracks(
    State(s): Shared,
    Path(channel_id): Path<String>,
) -> ApiResult<Json<Vec<Track>>> {
    if !ytdlp::valid_channel_id(&channel_id) {
        return Err(AppError::bad_request("invalid channel id"));
    }
    let tracks = ytdlp::channel_tracks(&channel_id)
        .await
        .map_err(AppError::bad_gateway)?;
    prefetch(&s, tracks.iter().take(4));
    // Warms the catalog so the page's play button starts artist radio without the album fetches.
    let warm = s.clone();
    tokio::spawn(async move {
        artist_catalog(&warm, &channel_id).await;
    });
    Ok(Json(tracks))
}

async fn set_channel_source(
    State(s): Shared,
    Path(channel_id): Path<String>,
    Json(body): Json<ChannelSource>,
) -> ApiResult<StatusCode> {
    if !ytdlp::valid_channel_id(&channel_id) {
        return Err(AppError::bad_request("invalid channel id"));
    }
    let kind = match source::Kind::parse(&body.kind) {
        Some(kind @ (source::Kind::Official | source::Kind::Rejected)) => kind,
        _ => return Err(AppError::bad_request("kind must be official or rejected")),
    };
    let artist = source::channel_artist(&body.channel);
    let now = ytdlp::now_secs() as i64;
    db::set_channel_source(&s.db.lock().unwrap(), &channel_id, &artist, kind, now)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Runs `fut` unless a call for the same key is already running, in which case its result is shared.
async fn dedup<T: Clone>(map: &InFlight<T>, key: &str, fut: impl Future<Output = T>) -> T {
    let cell = map
        .lock()
        .unwrap()
        .entry(key.to_string())
        .or_default()
        .clone();
    let out = cell.get_or_init(|| fut).await.clone();
    let mut map = map.lock().unwrap();
    if map.get(key).is_some_and(|c| Arc::ptr_eq(c, &cell)) {
        map.remove(key);
    }
    out
}

#[derive(Deserialize)]
struct QualityParams {
    #[serde(default)]
    quality: ytdlp::Quality,
}

/// Key for `streams` and `resolving`: each quality resolves to its own URL.
fn stream_key(id: &str, q: ytdlp::Quality) -> String {
    format!("{id}:{}", q.as_str())
}

async fn resolve_shared(
    s: &AppState,
    id: &str,
    q: ytdlp::Quality,
) -> Result<ytdlp::Resolved, String> {
    let key = stream_key(id, q);
    dedup(&s.resolving, &key, async {
        let r = ytdlp::resolve(id, q).await?;
        s.streams
            .lock()
            .unwrap()
            .insert(key.clone(), (r.clone(), false));
        Ok(r)
    })
    .await
}

fn cached_stream(s: &AppState, key: &str) -> Option<(ytdlp::Resolved, bool)> {
    s.streams
        .lock()
        .unwrap()
        .get(key)
        .filter(|(r, _)| r.is_fresh())
        .cloned()
}

fn mark_warm(s: &AppState, key: &str, url: &str) {
    if let Some(entry) = s.streams.lock().unwrap().get_mut(key)
        && entry.0.url == url
    {
        entry.1 = true;
    }
}

fn needs_prepare(s: &AppState, id: &str, q: ytdlp::Quality) -> bool {
    let key = stream_key(id, q);
    cached_stream(s, &key).is_none()
        && !s.resolving.lock().unwrap().contains_key(&key)
        && s.downloaded(id).is_none()
}

/// Resolves and warms `id` in the background so a later `stream` starts without waiting.
fn prepare(s: &Arc<AppState>, id: String, q: ytdlp::Quality) {
    if !needs_prepare(s, &id, q) {
        return;
    }
    let s = s.clone();
    tokio::spawn(async move {
        let Ok(_permit) = s.prepares.acquire().await else {
            return;
        };
        let background = s.background.acquire().await;
        // The user may have played it while this waited.
        if !needs_prepare(&s, &id, q) {
            return;
        }
        let r = match resolve_shared(&s, &id, q).await {
            Ok(r) => r,
            Err(e) => {
                eprintln!("prepare {id} failed: {e}");
                return;
            }
        };
        drop(background);
        for attempt in 0..4 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            let mut rb = s.http.get(&r.url).header(header::RANGE, "bytes=0-0");
            for (k, v) in &r.headers {
                rb = rb.header(k, v);
            }
            if rb
                .send()
                .await
                .is_ok_and(|resp| resp.status() == StatusCode::PARTIAL_CONTENT)
            {
                mark_warm(&s, &stream_key(&id, q), &r.url);
                return;
            }
        }
    });
}

fn prefetch<'a>(s: &Arc<AppState>, tracks: impl Iterator<Item = &'a Track>) {
    let hidden = match db::hidden(&s.db.lock().unwrap()) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("prefetch skipped, db error: {e}");
            return;
        }
    };
    for t in tracks.filter(|t| !hidden.hides(t)).take(6) {
        prepare(s, t.id.clone(), ytdlp::Quality::High);
    }
}

async fn prepare_track(
    State(s): Shared,
    Path(id): Path<String>,
    Query(p): Query<QualityParams>,
) -> ApiResult<StatusCode> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    prepare(&s, id, p.quality);
    Ok(StatusCode::ACCEPTED)
}

/// The format `stream` serves for this quality: the download if there is one, else the resolve.
async fn track_format(
    State(s): Shared,
    Path(id): Path<String>,
    Query(p): Query<QualityParams>,
) -> ApiResult<Json<ytdlp::AudioFormat>> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    if let Some((_, f)) = s.downloaded(&id) {
        return Ok(Json(f));
    }
    let r = match cached_stream(&s, &stream_key(&id, p.quality)) {
        Some((r, _)) => r,
        None => resolve_shared(&s, &id, p.quality)
            .await
            .map_err(AppError::bad_gateway)?,
    };
    Ok(Json(r.format))
}

async fn stream(
    State(s): Shared,
    Path(id): Path<String>,
    Query(p): Query<QualityParams>,
    req: HeaderMap,
) -> ApiResult<Response> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    let range = req.get(header::RANGE).map(|v| v.to_str().unwrap_or(""));
    if let Some((path, format)) = s.downloaded(&id) {
        return serve_file(&path, &format, range).await;
    }
    let (start, end) =
        upstream_range(range).ok_or_else(|| AppError::bad_request("unsupported Range header"))?;
    let key = stream_key(&id, p.quality);
    let cached = cached_stream(&s, &key);
    // A URL that has not served a range yet may still be in its initial 403 window.
    let mut current = cached.map(|(r, warm)| (r, !warm));
    let mut attempts = 0;
    let (upstream, resolved) = loop {
        let (resolved, just_resolved) = match current.take() {
            Some(c) => c,
            None => (
                resolve_shared(&s, &id, p.quality)
                    .await
                    .map_err(AppError::bad_gateway)?,
                true,
            ),
        };
        let mut rb = s.http.get(&resolved.url);
        for (k, v) in &resolved.headers {
            rb = rb.header(k, v);
        }
        rb = rb.header(header::RANGE, format!("bytes={start}-{end}"));
        let resp = rb
            .send()
            .await
            .map_err(|e| AppError::bad_gateway(e.to_string()))?;
        attempts += 1;
        if resp.status() == StatusCode::FORBIDDEN && attempts < 5 {
            if just_resolved {
                // A freshly resolved URL 403s for its first ~2s, so wait it out.
                tokio::time::sleep(Duration::from_secs(1)).await;
                current = Some((resolved, true));
            } else {
                // googlevideo sometimes 403s a cached URL at random; re-resolve.
                s.streams.lock().unwrap().remove(&key);
            }
            continue;
        }
        break (resp, resolved);
    };
    if upstream.status() == StatusCode::RANGE_NOT_SATISFIABLE {
        let mut resp =
            AppError(upstream.status(), "range not satisfiable".to_string()).into_response();
        if let Some(v) = upstream.headers().get(header::CONTENT_RANGE) {
            resp.headers_mut().insert(header::CONTENT_RANGE, v.clone());
        }
        return Ok(resp);
    }
    if !upstream.status().is_success() {
        return Err(AppError::bad_gateway(format!(
            "upstream returned {}",
            upstream.status()
        )));
    }

    mark_warm(&s, &key, &resolved.url);

    let mut out = audio_headers(
        Response::builder().status(upstream.status()),
        &resolved.format,
    );
    for name in [
        header::CONTENT_RANGE,
        header::CONTENT_LENGTH,
        header::ACCEPT_RANGES,
    ] {
        if let Some(v) = upstream.headers().get(&name) {
            out = out.header(name, v);
        }
    }
    out.body(Body::from_stream(upstream.bytes_stream()))
        .map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

/// Serves a downloaded track: 200 with the whole file, or 206 for one range capped like
/// upstream ranges.
async fn serve_file(
    path: &std::path::Path,
    format: &ytdlp::AudioFormat,
    range: Option<&str>,
) -> ApiResult<Response> {
    let mut file = tokio::fs::File::open(path).await?;
    let len = file.metadata().await?.len();
    let out = audio_headers(Response::builder(), format).header(header::ACCEPT_RANGES, "bytes");
    let out = match range {
        None => {
            let mut data = Vec::new();
            file.read_to_end(&mut data).await?;
            out.header(header::CONTENT_LENGTH, data.len())
                .body(Body::from(data))
        }
        Some(range) => {
            let (start, end) = upstream_range(Some(range))
                .ok_or_else(|| AppError::bad_request("unsupported Range header"))?;
            if start >= len {
                let mut resp = AppError(
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    "range not satisfiable".to_string(),
                )
                .into_response();
                resp.headers_mut().insert(
                    header::CONTENT_RANGE,
                    HeaderValue::from_str(&format!("bytes */{len}")).expect("ASCII header"),
                );
                return Ok(resp);
            }
            let end = end.min(len - 1);
            file.seek(SeekFrom::Start(start)).await?;
            let mut data = vec![0; (end - start + 1) as usize];
            file.read_exact(&mut data).await?;
            out.status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
                .header(header::CONTENT_LENGTH, data.len())
                .body(Body::from(data))
        }
    };
    out.map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

const CHUNK: u64 = 2 * 1024 * 1024;

/// Parses a single `bytes=start-[end]` range (no header = from 0) and caps it to one chunk,
/// because googlevideo stalls on large or open-ended fetches. None = malformed or multi-range.
fn upstream_range(header: Option<&str>) -> Option<(u64, u64)> {
    let Some(header) = header else {
        return Some((0, CHUNK - 1));
    };
    let (start, end) = header.trim().strip_prefix("bytes=")?.split_once('-')?;
    let start: u64 = start.parse().ok()?;
    let cap = start.checked_add(CHUNK - 1)?;
    let end = if end.is_empty() {
        cap
    } else {
        end.parse::<u64>().ok()?.min(cap)
    };
    (end >= start).then_some((start, end))
}

fn valid_track(t: &Track) -> ApiResult<()> {
    if !ytdlp::valid_video_id(&t.id) || !ytdlp::valid_channel_id(&t.channel_id) {
        return Err(AppError::bad_request("invalid track id or channel id"));
    }
    Ok(())
}

fn valid_name(name: &str) -> ApiResult<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::bad_request("name must not be empty"));
    }
    Ok(name)
}

async fn list_playlists(State(s): Shared) -> ApiResult<Json<Vec<Playlist>>> {
    Ok(Json(db::list_playlists(&s.db.lock().unwrap())?))
}

fn valid_description(d: Option<&str>) -> ApiResult<Option<&str>> {
    let d = d.map(str::trim);
    if d.is_some_and(|d| d.chars().count() > 300) {
        return Err(AppError::bad_request(
            "description must be at most 300 characters",
        ));
    }
    Ok(d)
}

async fn create_playlist(
    State(s): Shared,
    Json(p): Json<NewPlaylist>,
) -> ApiResult<Json<Playlist>> {
    let name = valid_name(&p.name)?;
    let description = valid_description(p.description.as_deref())?;
    Ok(Json(db::create_playlist(
        &s.db.lock().unwrap(),
        name,
        description,
    )?))
}

async fn update_playlist(
    State(s): Shared,
    Path(id): Path<i64>,
    Json(p): Json<NewPlaylist>,
) -> ApiResult<StatusCode> {
    let name = valid_name(&p.name)?;
    let description = valid_description(p.description.as_deref())?;
    if !db::update_playlist(&s.db.lock().unwrap(), id, name, description)? {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_playlist(State(s): Shared, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let cover = {
        let db = s.db.lock().unwrap();
        let cover = db::playlist_cover(&db, id)?.ok_or_else(AppError::not_found)?;
        db::delete_playlist(&db, id)?;
        cover
    };
    if let Some(ext) = cover {
        remove_file(&s.cover_path(id, &ext)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes `path`; a file that is already gone counts as deleted.
async fn remove_file(path: &std::path::Path) -> std::io::Result<()> {
    match tokio::fs::remove_file(path).await {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// (file extension, content type) of the cover formats accepted.
const COVER_TYPES: [(&str, &str); 3] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("webp", "image/webp"),
];

/// Cover file extension from the image's magic bytes, whatever the request claims.
fn sniff_image(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// The body is capped by axum's default 2 MiB request limit.
async fn set_cover(State(s): Shared, Path(id): Path<i64>, body: Bytes) -> ApiResult<StatusCode> {
    let ext = sniff_image(&body)
        .ok_or_else(|| AppError::bad_request("cover must be a PNG, JPEG or WebP image"))?;
    let old = db::playlist_cover(&s.db.lock().unwrap(), id)?.ok_or_else(AppError::not_found)?;
    tokio::fs::write(s.cover_path(id, ext), &body).await?;
    db::set_playlist_cover(&s.db.lock().unwrap(), id, Some(ext))?;
    if let Some(old) = old.filter(|old| old != ext) {
        remove_file(&s.cover_path(id, &old)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_cover(State(s): Shared, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let old = db::playlist_cover(&s.db.lock().unwrap(), id)?.ok_or_else(AppError::not_found)?;
    db::set_playlist_cover(&s.db.lock().unwrap(), id, None)?;
    if let Some(old) = old {
        remove_file(&s.cover_path(id, &old)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn playlist_cover(State(s): Shared, Path(id): Path<i64>) -> ApiResult<Response> {
    let ext = db::playlist_cover(&s.db.lock().unwrap(), id)?
        .flatten()
        .ok_or_else(AppError::not_found)?;
    let data = match tokio::fs::read(s.cover_path(id, &ext)).await {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(AppError::not_found()),
        r => r?,
    };
    let content_type = COVER_TYPES
        .iter()
        .find(|(e, _)| *e == ext)
        .map_or("application/octet-stream", |(_, t)| *t);
    // The URL stays the same when the cover changes.
    let headers = [
        (header::CONTENT_TYPE, content_type),
        (header::CACHE_CONTROL, "no-cache"),
    ];
    Ok((headers, data).into_response())
}

/// Playlist id from a YouTube or YouTube Music link with a `list=` param, or a bare id.
fn playlist_ref(input: &str) -> Option<String> {
    let input = input.trim();
    if ytdlp::valid_playlist_id(input) {
        return Some(input.to_string());
    }
    let url = reqwest::Url::parse(input).ok()?;
    let host = url.host_str()?;
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .unwrap_or(host);
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(host, "youtube.com" | "music.youtube.com" | "youtu.be")
    {
        return None;
    }
    url.query_pairs()
        .find(|(k, _)| k == "list")
        .map(|(_, v)| v.into_owned())
        .filter(|id| ytdlp::valid_playlist_id(id))
}

async fn import_playlist(
    State(s): Shared,
    Json(p): Json<ImportPlaylist>,
) -> ApiResult<Json<Playlist>> {
    let id = playlist_ref(&p.url)
        .ok_or_else(|| AppError::bad_request("url must be a YouTube playlist link or id"))?;
    let (title, mut tracks) = ytdlp::playlist(&id).await.map_err(AppError::bad_gateway)?;
    tracks.retain(|t| valid_track(t).is_ok());
    if tracks.is_empty() {
        return Err(AppError::bad_request("playlist has no playable tracks"));
    }
    let name = title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or("Imported playlist");
    Ok(Json(db::import_playlist(
        &s.db.lock().unwrap(),
        name,
        &tracks,
    )?))
}

/// Finished import jobs stay readable this long.
const IMPORT_KEEP: Duration = Duration::from_secs(3600);
const MAX_IMPORT_TEXT: usize = 200 * 1024;

fn prune_imports(jobs: &mut HashMap<String, ImportEntry>) {
    jobs.retain(|_, e| e.finished.is_none_or(|t| t.elapsed() < IMPORT_KEEP));
}

/// Applies `f` to a job still on record; cancelled jobs are gone and ignore updates.
fn update_import(s: &AppState, id: &str, f: impl FnOnce(&mut ImportJob)) {
    if let Some(e) = s.imports.lock().unwrap().get_mut(id) {
        f(&mut e.job);
    }
}

async fn start_import(
    State(s): Shared,
    Json(p): Json<NewImport>,
) -> ApiResult<(StatusCode, Json<ImportStarted>)> {
    let name = p
        .name
        .as_deref()
        .map(valid_name)
        .transpose()?
        .map(str::to_string);
    let url = p.url.as_deref().map(str::trim).filter(|u| !u.is_empty());
    let text = p.text.as_deref().filter(|t| !t.trim().is_empty());
    let source = match (url, text) {
        (Some(url), None) => imports::parse_url(url).map_err(|r| match r {
            imports::Reject::Invalid(m) => AppError::bad_request(m),
            imports::Reject::Unsupported(m) => AppError(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("{m}. You can paste the songs as text or CSV instead."),
            ),
        })?,
        (None, Some(text)) => {
            if text.len() > MAX_IMPORT_TEXT || text.lines().count() > imports::MAX_SONGS {
                return Err(AppError::bad_request(
                    "text must be at most 200 KB and 2000 lines",
                ));
            }
            let songs = imports::parse_text(text);
            if songs.is_empty() {
                return Err(AppError::bad_request("text lists no songs"));
            }
            imports::Source::Text(songs)
        }
        _ => return Err(AppError::bad_request("send either url or text")),
    };
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let job_id = format!("{:x}-{n:x}", ytdlp::now_secs());
    let job = ImportJob {
        status: ImportStatus::Parsing,
        source: source.kind(),
        title: String::new(),
        total: 0,
        matched: 0,
        unmatched: Vec::new(),
        playlist: None,
        truncated: false,
        error: None,
    };
    {
        let mut jobs = s.imports.lock().unwrap();
        prune_imports(&mut jobs);
        jobs.insert(
            job_id.clone(),
            ImportEntry {
                job,
                finished: None,
                task: None,
            },
        );
    }
    let task = tokio::spawn({
        let (s, id) = (s.clone(), job_id.clone());
        async move {
            let result = run_import(&s, &id, source, name).await;
            if let Some(e) = s.imports.lock().unwrap().get_mut(&id) {
                if let Err(err) = result {
                    eprintln!("import {id} failed: {err}");
                    e.job.status = ImportStatus::Error;
                    e.job.error = Some(err);
                }
                e.finished = Some(Instant::now());
            }
        }
    });
    if let Some(e) = s.imports.lock().unwrap().get_mut(&job_id) {
        e.task = Some(task);
    }
    Ok((StatusCode::ACCEPTED, Json(ImportStarted { job_id })))
}

/// Reads the source, matches each song on YouTube three at a time, then creates the
/// playlist from the matches in source order.
async fn run_import(
    s: &AppState,
    id: &str,
    source: imports::Source,
    name: Option<String>,
) -> Result<(), String> {
    let listing = match source {
        imports::Source::Youtube(list) => {
            let (title, mut tracks) = ytdlp::playlist(&list).await?;
            tracks.retain(|t| valid_track(t).is_ok());
            if tracks.is_empty() {
                return Err("playlist has no playable tracks".to_string());
            }
            let title = title.unwrap_or_default();
            let playlist = save_import(s, name, &title, &tracks)?;
            update_import(s, id, |j| {
                j.title = title;
                j.total = tracks.len() as u32;
                j.matched = tracks.len() as u32;
                j.playlist = Some(playlist);
                j.status = ImportStatus::Done;
            });
            return Ok(());
        }
        imports::Source::Text(songs) => imports::Listing {
            title: String::new(),
            songs,
            truncated: false,
        },
        other => imports::fetch(&other)
            .await
            .map_err(|e| format!("{e}. You can paste the songs as text or CSV instead."))?,
    };
    if listing.songs.is_empty() {
        return Err("the source lists no songs".to_string());
    }
    update_import(s, id, |j| {
        j.status = ImportStatus::Matching;
        j.title = listing.title.clone();
        j.total = listing.songs.len() as u32;
        j.truncated = listing.truncated;
    });
    let slots = Arc::new(Semaphore::new(3));
    let mut set = tokio::task::JoinSet::new();
    for (i, song) in listing.songs.iter().cloned().enumerate() {
        let slots = slots.clone();
        set.spawn(async move {
            let _slot = slots.acquire_owned().await;
            (i, imports::match_song(&song).await)
        });
    }
    let mut found: Vec<Option<Track>> = vec![None; listing.songs.len()];
    let mut last_err = None;
    while let Some(done) = set.join_next().await {
        let (i, result) = done.map_err(|e| format!("matching failed: {e}"))?;
        let song = &listing.songs[i];
        let track = result.unwrap_or_else(|e| {
            eprintln!("import {id}: search for {:?} failed: {e}", song.title);
            last_err = Some(e);
            None
        });
        if track.is_some() {
            found[i] = track;
            update_import(s, id, |j| j.matched += 1);
        } else {
            let miss = UnmatchedSong {
                title: song.title.clone(),
                artist: song.artist.clone(),
            };
            update_import(s, id, |j| j.unmatched.push(miss));
        }
    }
    let unmatched: Vec<UnmatchedSong> = listing
        .songs
        .iter()
        .zip(&found)
        .filter(|(_, t)| t.is_none())
        .map(|(song, _)| UnmatchedSong {
            title: song.title.clone(),
            artist: song.artist.clone(),
        })
        .collect();
    update_import(s, id, |j| j.unmatched = unmatched);
    let tracks: Vec<Track> = found.into_iter().flatten().collect();
    if tracks.is_empty() {
        return Err(match last_err {
            Some(e) => format!("YouTube search failed: {e}"),
            None => "none of the songs could be found on YouTube".to_string(),
        });
    }
    let playlist = save_import(s, name, &listing.title, &tracks)?;
    update_import(s, id, |j| {
        j.playlist = Some(playlist);
        j.status = ImportStatus::Done;
    });
    Ok(())
}

fn save_import(
    s: &AppState,
    name: Option<String>,
    title: &str,
    tracks: &[Track],
) -> Result<Playlist, String> {
    let title = title.trim();
    let name = name.unwrap_or_else(|| {
        if title.is_empty() {
            "Imported playlist"
        } else {
            title
        }
        .to_string()
    });
    db::import_playlist(&s.db.lock().unwrap(), &name, tracks).map_err(|e| {
        eprintln!("db error: {e}");
        "could not save the playlist".to_string()
    })
}

async fn import_status(State(s): Shared, Path(id): Path<String>) -> ApiResult<Json<ImportJob>> {
    let mut jobs = s.imports.lock().unwrap();
    prune_imports(&mut jobs);
    jobs.get(&id)
        .map(|e| Json(e.job.clone()))
        .ok_or_else(AppError::not_found)
}

/// Stops a running import (nothing is saved) or forgets a finished one.
async fn cancel_import(State(s): Shared, Path(id): Path<String>) -> ApiResult<StatusCode> {
    let entry = s
        .imports
        .lock()
        .unwrap()
        .remove(&id)
        .ok_or_else(AppError::not_found)?;
    if let Some(task) = entry.task {
        task.abort();
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn move_track(
    State(s): Shared,
    Path(id): Path<i64>,
    Json(m): Json<MoveTrack>,
) -> ApiResult<StatusCode> {
    match db::move_track(&s.db.lock().unwrap(), id, m.from, m.to)? {
        None => Err(AppError::not_found()),
        Some(false) => Err(AppError::bad_request(
            "from and to must be positions in the playlist",
        )),
        Some(true) => Ok(StatusCode::NO_CONTENT),
    }
}

async fn add_tracks(
    State(s): Shared,
    Path(id): Path<i64>,
    Json(tracks): Json<Vec<Track>>,
) -> ApiResult<StatusCode> {
    for t in &tracks {
        valid_track(t)?;
    }
    if !db::add_tracks(&s.db.lock().unwrap(), id, &tracks)? {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn likes(State(s): Shared) -> ApiResult<Json<Vec<Track>>> {
    Ok(Json(db::likes(&s.db.lock().unwrap())?))
}

async fn like_ids(State(s): Shared) -> ApiResult<Json<Vec<String>>> {
    Ok(Json(db::like_ids(&s.db.lock().unwrap())?))
}

/// Checks a track body against the video id in its path.
fn valid_track_at(id: &str, t: &Track) -> ApiResult<()> {
    valid_track(t)?;
    if t.id != id {
        return Err(AppError::bad_request("track id must match the path"));
    }
    Ok(())
}

async fn like(
    State(s): Shared,
    Path(id): Path<String>,
    Json(t): Json<Track>,
) -> ApiResult<StatusCode> {
    valid_track_at(&id, &t)?;
    db::like(&s.db.lock().unwrap(), &t, ytdlp::now_secs() as i64)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unlike(State(s): Shared, Path(id): Path<String>) -> ApiResult<StatusCode> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    db::unlike(&s.db.lock().unwrap(), &id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_hidden(State(s): Shared) -> ApiResult<Json<Vec<HiddenItem>>> {
    Ok(Json(db::list_hidden(&s.db.lock().unwrap())?))
}

fn valid_hidden_id(kind: HiddenKind, id: &str) -> ApiResult<()> {
    let ok = match kind {
        HiddenKind::Track => ytdlp::valid_video_id(id),
        HiddenKind::Channel => ytdlp::valid_channel_id(id),
    };
    if !ok {
        return Err(AppError::bad_request("invalid id for this kind"));
    }
    Ok(())
}

async fn hide(
    State(s): Shared,
    Path((kind, id)): Path<(HiddenKind, String)>,
    Json(h): Json<NewHidden>,
) -> ApiResult<StatusCode> {
    valid_hidden_id(kind, &id)?;
    let label = h.label.trim();
    if label.chars().count() > 300 {
        return Err(AppError::bad_request(
            "label must be at most 300 characters",
        ));
    }
    db::hide(
        &s.db.lock().unwrap(),
        kind,
        &id,
        label,
        ytdlp::now_secs() as i64,
    )?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unhide(
    State(s): Shared,
    Path((kind, id)): Path<(HiddenKind, String)>,
) -> ApiResult<StatusCode> {
    valid_hidden_id(kind, &id)?;
    db::unhide(&s.db.lock().unwrap(), kind, &id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_downloads(State(s): Shared) -> ApiResult<Json<Vec<Download>>> {
    let rows = db::downloads(&s.db.lock().unwrap())?;
    Ok(Json(
        rows.into_iter()
            .map(|(track, status, error)| {
                let bytes = if status == DownloadStatus::Done {
                    s.downloaded(&track.id)
                        .and_then(|(path, _)| std::fs::metadata(path).ok())
                        .map_or(0, |m| m.len())
                } else {
                    DOWNLOAD_EXTS
                        .iter()
                        .filter_map(|ext| std::fs::metadata(s.part_path(&track.id, ext)).ok())
                        .map(|m| m.len())
                        .sum()
                };
                Download {
                    bytes,
                    track,
                    status,
                    error,
                }
            })
            .collect(),
    ))
}

/// Queues `t` unless it is already queued, running or downloaded.
async fn start_download(
    State(s): Shared,
    Path(id): Path<String>,
    Json(t): Json<Track>,
) -> ApiResult<StatusCode> {
    valid_track_at(&id, &t)?;
    let status = db::download_status(&s.db.lock().unwrap(), &id)?;
    let queue = match status {
        None | Some(DownloadStatus::Error) => true,
        Some(DownloadStatus::Done) => s.downloaded(&id).is_none(),
        Some(DownloadStatus::Queued | DownloadStatus::Downloading) => false,
    };
    if queue {
        db::queue_download(&s.db.lock().unwrap(), &t, ytdlp::now_secs() as i64)?;
        spawn_download(&s, id);
    }
    Ok(StatusCode::ACCEPTED)
}

/// Containers YouTube serves audio-only formats in.
const DOWNLOAD_EXTS: [&str; 2] = ["webm", "m4a"];

/// Runs a queued download in the background, at most two at a time, and records the outcome.
fn spawn_download(s: &Arc<AppState>, id: String) {
    // Held across the spawn so the task's own removal below always comes after the insert.
    let mut tasks = s.download_tasks.lock().unwrap();
    let st = s.clone();
    let key = id.clone();
    let task = tokio::spawn(async move {
        let result = run_download(&st, &id).await;
        let error = result.as_ref().err().map(String::as_str);
        if let Some(e) = error {
            eprintln!("download {id} failed: {e}");
        }
        let status = if error.is_some() {
            DownloadStatus::Error
        } else {
            DownloadStatus::Done
        };
        if let Err(e) = db::set_download_status(&st.db.lock().unwrap(), &id, status, error) {
            eprintln!("download {id}: db error: {e}");
        }
        let mut tasks = st.download_tasks.lock().unwrap();
        // A re-queue may already have put a newer task under this id.
        if tasks.get(&id).is_some_and(|t| t.id() == tokio::task::id()) {
            tasks.remove(&id);
        }
    });
    tasks.insert(key, task);
}

async fn run_download(s: &AppState, id: &str) -> Result<(), String> {
    let _permit = s
        .download_slots
        .acquire()
        .await
        .map_err(|e| e.to_string())?;
    db::set_download_status(&s.db.lock().unwrap(), id, DownloadStatus::Downloading, None)
        .map_err(|e| e.to_string())?;
    let format = ytdlp::download(id, &s.data_dir.join("downloads")).await?;
    let ext = format.container.as_str();
    if !DOWNLOAD_EXTS.contains(&ext) {
        return Err(format!("unexpected download format {ext}"));
    }
    tokio::fs::rename(s.part_path(id, ext), s.download_path(id, ext))
        .await
        .map_err(|e| e.to_string())?;
    db::set_download_format(&s.db.lock().unwrap(), id, &format).map_err(|e| e.to_string())
}

async fn cancel_download(State(s): Shared, Path(id): Path<String>) -> ApiResult<StatusCode> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    let task = s.download_tasks.lock().unwrap().remove(&id);
    if let Some(task) = task {
        task.abort();
        // Resolves once the task is dropped, which kills its yt-dlp; the Cancelled error is expected.
        let _ = task.await;
    }
    db::delete_download(&s.db.lock().unwrap(), &id)?;
    for ext in DOWNLOAD_EXTS {
        remove_file(&s.download_path(&id, ext)).await?;
        remove_file(&s.part_path(&id, ext)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn playlist_tracks(State(s): Shared, Path(id): Path<i64>) -> ApiResult<Json<Vec<Track>>> {
    db::playlist_tracks(&s.db.lock().unwrap(), id)?
        .map(Json)
        .ok_or_else(AppError::not_found)
}

async fn add_track(
    State(s): Shared,
    Path(id): Path<i64>,
    Json(t): Json<Track>,
) -> ApiResult<StatusCode> {
    valid_track(&t)?;
    if !db::add_track(&s.db.lock().unwrap(), id, &t)? {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_track(
    State(s): Shared,
    Path((id, position)): Path<(i64, i64)>,
) -> ApiResult<StatusCode> {
    if !db::remove_track(&s.db.lock().unwrap(), id, position)? {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn history(State(s): Shared) -> ApiResult<Json<Vec<Track>>> {
    Ok(Json(db::recent_plays(&s.db.lock().unwrap(), 50)?))
}

async fn record_play(State(s): Shared, Json(t): Json<Track>) -> ApiResult<StatusCode> {
    valid_track(&t)?;
    db::record_play(&s.db.lock().unwrap(), &t, ytdlp::now_secs() as i64)?;
    Ok(StatusCode::NO_CONTENT)
}

fn valid_listen(l: &NewListen) -> ApiResult<()> {
    valid_track(&l.track)?;
    if !(l.seconds > 0.0 && l.seconds <= f64::from(l.track.duration) + 30.0) {
        return Err(AppError::bad_request(
            "seconds must be above 0 and at most the track duration plus 30",
        ));
    }
    Ok(())
}

async fn record_listen(State(s): Shared, Json(l): Json<NewListen>) -> ApiResult<StatusCode> {
    valid_listen(&l)?;
    db::record_listen(&s.db.lock().unwrap(), &l.track, l.started_at, l.seconds)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct StatsParams {
    #[serde(default)]
    range: StatsRange,
}

async fn stats(State(s): Shared, Query(p): Query<StatsParams>) -> ApiResult<Json<Stats>> {
    let now = chrono::Local::now();
    Ok(Json(stats::stats(&s.db.lock().unwrap(), p.range, now)?))
}

const SYNC_BODY_LIMIT: usize = 256 << 20;

async fn sync_library(State(s): Shared) -> ApiResult<Json<shared::SyncLibrary>> {
    Ok(Json(sync::export(&s.db.lock().unwrap())?))
}

/// Merges other devices' libraries; answers whether anything visible changed.
async fn apply_library(
    State(s): Shared,
    Json(remotes): Json<Vec<shared::SyncLibrary>>,
) -> ApiResult<Json<bool>> {
    let changed = sync::apply(&s.db.lock().unwrap(), &remotes, db::now_ms())?;
    Ok(Json(changed))
}

#[derive(Deserialize)]
struct SinceParams {
    /// Unix seconds.
    #[serde(default)]
    since: i64,
}

async fn sync_events(
    State(s): Shared,
    Query(p): Query<SinceParams>,
) -> ApiResult<Json<shared::SyncEvents>> {
    Ok(Json(sync::own_events(&s.db.lock().unwrap(), p.since)?))
}

/// Adds another device's plays and listens; answers how many were new.
async fn add_events(
    State(s): Shared,
    Path(device): Path<String>,
    Json(ev): Json<shared::SyncEvents>,
) -> ApiResult<Json<usize>> {
    if device.is_empty()
        || device.len() > 64
        || !device
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(AppError::bad_request("invalid device id"));
    }
    Ok(Json(sync::add_events(&s.db.lock().unwrap(), &device, &ev)?))
}

async fn health(State(s): Shared) -> Json<Health> {
    // `yt-dlp --version` takes ~2 s (the exe unpacks itself on every run), and the app waits for
    // /health before it loads anything, so the version is looked up in the background and is null
    // until then. Failures are not cached, so a yt-dlp installed after startup shows up later.
    let ytdlp = s.ytdlp_version.get().cloned();
    if ytdlp.is_none() {
        let s = s.clone();
        tokio::spawn(async move {
            s.ytdlp_version.get_or_try_init(ytdlp::version).await.ok();
        });
    }
    let downloads_dir_bytes = std::fs::read_dir(s.data_dir.join("downloads")).map_or(0, |dir| {
        dir.filter_map(|e| e.ok()?.metadata().ok())
            .map(|m| m.len())
            .sum()
    });
    Json(Health {
        version: env!("CARGO_PKG_VERSION").to_string(),
        ytdlp,
        downloads_dir_bytes,
    })
}

/// (key, title, subtitle, search query). Plain genre queries mostly return multi-hour
/// compilations; "official music video/audio" steers results toward single songs.
const CURATED: [(&str, &str, &str, &str); 5] = [
    (
        "top-hits-id",
        "Top Hits Indonesia",
        "The biggest songs in Indonesia right now",
        "lagu indonesia terbaru official music video",
    ),
    (
        "viral",
        "Viral Now",
        "Songs blowing up on TikTok",
        "lagu viral tiktok official music video",
    ),
    (
        "lofi",
        "Lofi & Chill",
        "Mellow beats to relax and focus",
        "chill lofi beats official audio",
    ),
    (
        "galau",
        "Galau",
        "Indonesian heartbreak songs",
        "lagu galau indonesia official music video",
    ),
    (
        "pop",
        "Pop Hits",
        "This year's pop favourites",
        "pop hits 2026 official music video",
    ),
];

/// The channel registry, after learning what `tracks` show about their channels (source.rs).
fn channel_registry(s: &AppState, tracks: &[Track]) -> source::Registry {
    let db = s.db.lock().unwrap();
    let now = ytdlp::now_secs() as i64;
    for t in tracks {
        if let Some(kind) = source::learn(t, ytdlp::badged(&t.channel_id)) {
            let artist = source::channel_artist(&t.channel);
            if let Err(e) = db::learn_channel(&db, &t.channel_id, &artist, kind, now) {
                eprintln!("learning channel {} failed: {e}", t.channel_id);
            }
        }
    }
    // Without the registry, verification still runs on the title and channel alone.
    db::channel_registry(&db).unwrap_or_else(|e| {
        eprintln!("reading the channel registry failed: {e}");
        source::Registry::new()
    })
}

fn source_status(t: &Track, query: &str, registry: &source::Registry) -> source::Status {
    source::verify(t, query, registry, ytdlp::badged(&t.channel_id)).status
}

/// Search results with the artists' own uploads first and each song by an artist once, from
/// its best source. Nothing is removed: the user may be looking for a cover.
fn authentic_first(tracks: Vec<Track>, query: &str, registry: &source::Registry) -> Vec<Track> {
    let mut scored: Vec<_> = tracks
        .into_iter()
        .map(|t| (source_status(&t, query, registry), t))
        .collect();
    scored.sort_by_key(|(status, _)| *status);
    let mut seen = HashSet::new();
    scored
        .into_iter()
        .map(|(_, t)| t)
        .filter(|t| {
            let song = radio::normalize_title(source::song_part(&t.title));
            song.is_empty() || seen.insert((source::artist_key(t), song))
        })
        .collect()
}

/// Drops rejected sources from a Home section and puts verified ones before uncertain ones.
fn keep_authentic(s: &AppState, tracks: &mut Vec<Track>) {
    let registry = channel_registry(s, tracks);
    let mut scored: Vec<_> = tracks
        .drain(..)
        .map(|t| (source_status(&t, "", &registry), t))
        .filter(|(status, _)| *status != source::Status::Rejected)
        .collect();
    scored.sort_by_key(|(status, _)| *status);
    tracks.extend(scored.into_iter().map(|(_, t)| t));
}

/// Days of listens the taste profile reads.
const TASTE_DAYS: i64 = 90;

/// How long /home waits for sections still being fetched.
const HOME_WAIT: Duration = Duration::from_secs(3);

/// Longest track kept in curated lists, so they hold songs rather than multi-hour mixes.
const MAX_SONG_SECS: u32 = 15 * 60;

/// Runs a home section's fetch once it is its turn; see `AppState::background`.
async fn in_turn<T>(s: &AppState, fetch: impl Future<Output = T>) -> T {
    let _section = s.sections.acquire().await;
    let _background = s.background.acquire().await;
    fetch.await
}

/// Returns the list cached under `key` if under an hour old, else fetches and caches it.
/// Lists are also kept in the `meta` table, so after a restart the last copy is served at once
/// and refreshed in the background instead of every section waiting on a cold yt-dlp run.
/// A failed fetch is logged and yields None so one section never breaks /home.
async fn cached_list(
    s: &Arc<AppState>,
    key: &str,
    fetch: impl Future<Output = Result<Vec<Track>, String>> + Send + 'static,
) -> Option<Vec<Track>> {
    if let Some((at, tracks)) = s.lists.lock().unwrap().get(key)
        && at.elapsed() < Duration::from_secs(3600)
    {
        return Some(tracks.clone());
    }
    let stored = db::cached_meta(&s.db.lock().unwrap(), &format!("list:{key}"))
        .ok()
        .flatten()
        .and_then(|(json, at)| Some((serde_json::from_str::<Vec<Track>>(&json).ok()?, at)));
    if let Some((tracks, at)) = stored {
        // Held in memory as fresh so the hour passes before another refresh is started.
        s.lists
            .lock()
            .unwrap()
            .insert(key.to_string(), (Instant::now(), tracks.clone()));
        if ytdlp::now_secs() as i64 - at >= 3600 {
            let s = s.clone();
            let key = key.to_string();
            tokio::spawn(
                async move { store_list(&s, &key, dedup(&s.fetching, &key, fetch).await) },
            );
        }
        return Some(tracks);
    }
    store_list(s, key, dedup(&s.fetching, key, fetch).await)
}

fn store_list(s: &AppState, key: &str, fetched: Result<Vec<Track>, String>) -> Option<Vec<Track>> {
    match fetched {
        Ok(tracks) => {
            let json = serde_json::to_string(&tracks).expect("tracks serialize to JSON");
            let saved = db::cache_meta(
                &s.db.lock().unwrap(),
                &format!("list:{key}"),
                &json,
                ytdlp::now_secs() as i64,
            );
            if let Err(e) = saved {
                eprintln!("caching home section {key} failed: {e}");
            }
            s.lists
                .lock()
                .unwrap()
                .insert(key.to_string(), (Instant::now(), tracks.clone()));
            Some(tracks)
        }
        Err(e) => {
            eprintln!("home section {key} failed: {e}");
            None
        }
    }
}

/// The sections done by `deadline`, and whether any were still loading. Those keep running and
/// land in the cache for the next /home.
async fn join_sections(
    handles: Vec<tokio::task::JoinHandle<Option<Mix>>>,
    deadline: tokio::time::Instant,
) -> (Vec<Mix>, bool) {
    let mut out = Vec::new();
    let mut partial = false;
    for h in handles {
        match tokio::time::timeout_at(deadline, h).await {
            Ok(Ok(Some(mix))) => out.push(mix),
            Ok(Ok(None)) => {}
            Ok(Err(e)) => eprintln!("home section task failed: {e}"),
            Err(_) => partial = true,
        }
    }
    (out, partial)
}

#[derive(Deserialize)]
struct AlternativeParams {
    title: String,
    #[serde(default)]
    channel: String,
}

/// Another verified upload of the same song, for when `id` no longer plays; null when none is found.
async fn alternative(
    State(s): Shared,
    Path(id): Path<String>,
    Query(p): Query<AlternativeParams>,
) -> ApiResult<Json<Option<Track>>> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    if p.title.trim().is_empty() || p.title.chars().count() > 300 || p.channel.chars().count() > 300 {
        return Err(AppError::bad_request("title must be 1-300 characters, channel at most 300"));
    }
    let lost = Track { id, title: p.title, channel: p.channel, channel_id: String::new(), duration: 0 };
    let artist = lost.channel.trim_end_matches(" - Topic").trim_end_matches("VEVO");
    let q = format!("{} {artist}", radio::normalize_title(&lost.title));
    let found = ytdlp::search(&q, 10).await.map_err(AppError::bad_gateway)?;
    let registry = channel_registry(&s, &found);
    Ok(Json(found.into_iter().find(|t| {
        t.id != lost.id
            && source::same_song(t, &lost)
            && source_status(t, "", &registry) == source::Status::Accepted
    })))
}

#[derive(Deserialize)]
struct RadioParams {
    /// Channel id of the artist whose playback the radio continues.
    artist: Option<String>,
}

/// Track radio: the seed's mix, the seed artist's catalog and the user's favourites.
async fn radio(
    State(s): Shared,
    Path(id): Path<String>,
    Query(p): Query<RadioParams>,
) -> ApiResult<Json<Vec<Track>>> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    if p.artist.as_deref().is_some_and(|a| !ytdlp::valid_channel_id(a)) {
        return Err(AppError::bad_request("invalid channel id"));
    }
    let mix = mix_of(&s, &id)
        .await
        .ok_or_else(|| AppError(StatusCode::BAD_GATEWAY, "could not load radio".to_string()))?;
    let registry = channel_registry(&s, &mix);
    // Only a verified upload's channel leads the radio: a re-upload channel's other uploads are
    // not the artist's songs. Mix listings carry no badge, so this also covers artist channels
    // the registry has not learned yet.
    let artist = p.artist.or_else(|| {
        mix.iter()
            .find(|t| t.id == id)
            .filter(|t| source_status(t, "", &registry) == source::Status::Accepted)
            .map(|t| t.channel_id.clone())
    });
    Ok(Json(mixed_radio(&s, &id, mix, artist.as_deref()).await?))
}

/// Artist playback: the artist's albums in turn, with related artists and favourites mixed in.
async fn channel_radio(
    State(s): Shared,
    Path(channel_id): Path<String>,
) -> ApiResult<Json<Vec<Track>>> {
    if !ytdlp::valid_channel_id(&channel_id) {
        return Err(AppError::bad_request("invalid channel id"));
    }
    let catalog = artist_catalog(&s, &channel_id).await;
    if catalog.is_empty() {
        return Err(AppError(StatusCode::BAD_GATEWAY, "could not load this artist".to_string()));
    }
    // A mix seeded by one song is mostly that artist again; three songs from different albums
    // (the catalog takes albums in turn) bring in more related artists. Intros make poor seeds.
    let seeds: Vec<String> = catalog
        .iter()
        .filter(|t| t.duration >= discover::MIN_SEED_SECS)
        .take(discover::ARTIST_SEEDS)
        .map(|t| t.id.clone())
        .collect();
    let fetches: Vec<_> = seeds
        .into_iter()
        .map(|id| {
            let s = s.clone();
            tokio::spawn(async move { mix_of(&s, &id).await.unwrap_or_default() })
        })
        .collect();
    let mut mixes = Vec::new();
    for f in fetches {
        mixes.push(f.await.unwrap_or_default());
    }
    let mix = discover::take_turns(mixes);
    Ok(Json(mixed_radio(&s, "", mix, Some(&channel_id)).await?))
}

async fn mix_of(s: &Arc<AppState>, id: &str) -> Option<Vec<Track>> {
    let seed = id.to_string();
    cached_list(s, &format!("mix:{id}"), async move { ytdlp::mix(&seed).await }).await
}

/// The artist's songs from up to `CATALOG_ALBUMS` studio releases, one album after another in
/// turn; the channel's latest uploads when it has no Releases tab. Empty when nothing loads.
async fn artist_catalog(s: &Arc<AppState>, channel_id: &str) -> Vec<Track> {
    let id = channel_id.to_string();
    let state = s.clone();
    cached_list(s, &format!("catalog:{channel_id}"), async move {
        let _background = state.background.acquire().await;
        let releases = ytdlp::releases(&id).await.unwrap_or_else(|e| {
            eprintln!("releases of {id} failed: {e}");
            Vec::new()
        });
        let albums = discover::studio_releases(releases, discover::CATALOG_ALBUMS);
        if albums.is_empty() {
            return ytdlp::channel_tracks(&id).await;
        }
        let mut lists = Vec::new();
        for album in albums {
            match ytdlp::playlist(&album.id).await {
                Ok((_, tracks)) => lists.push(tracks),
                Err(e) => eprintln!("album {} failed: {e}", album.id),
            }
        }
        Ok(discover::take_turns(lists))
    })
    .await
    .unwrap_or_default()
}

/// Mixes the primary artist (the `artist` channel's catalog, or the seed's artist in the mix),
/// related artists from the mix and the user's favourite songs by `discover::QUEUE`. Each
/// pool is ranked by `radio::rank` first, so rejected sources, hidden items and recent plays
/// never enter; `exclude` is the song already playing.
async fn mixed_radio(
    s: &Arc<AppState>,
    exclude: &str,
    mix: Vec<Track>,
    artist: Option<&str>,
) -> ApiResult<Vec<Track>> {
    let catalog = match artist {
        Some(a) => artist_catalog(s, a).await,
        None => Vec::new(),
    };
    let seed_artist = mix.iter().find(|t| t.id == exclude).map(source::artist_key);
    let is_primary = |t: &Track| match artist {
        Some(a) => t.channel_id == a,
        None => seed_artist.as_ref() == Some(&source::artist_key(t)),
    };
    let (from_artist, related): (Vec<Track>, Vec<Track>) = mix.into_iter().partition(is_primary);
    // The mix's picks from the artist lead: YouTube chose them for this seed.
    let primary: Vec<Track> = from_artist.into_iter().chain(catalog).collect();
    let now = ytdlp::now_secs() as i64;
    let read = || -> rusqlite::Result<_> {
        let db = s.db.lock().unwrap();
        Ok((
            taste::Taste::load(&db, now - TASTE_DAYS * 24 * 3600)?,
            db::played_ids_since(&db, now - discover::RECENT_SECS)?,
            db::hidden(&db)?,
        ))
    };
    let (taste, recent, hidden) = read()?;
    let personal: Vec<Track> =
        taste.favourites(40).into_iter().filter(|t| !is_primary(t)).collect();
    let all: Vec<Track> = primary.iter().chain(&related).chain(&personal).cloned().collect();
    let registry = channel_registry(s, &all);
    let rank = |pool: Vec<Track>| {
        radio::rank(exclude, pool, &taste, &recent, &hidden, |t| {
            source_status(t, "", &registry)
        })
    };
    let pools = [rank(primary), rank(related), rank(personal)];
    let out = discover::interleave(pools, &discover::QUEUE, discover::MAX_RADIO);
    prefetch(s, out.iter().take(4));
    Ok(out)
}

#[derive(Deserialize)]
struct LyricsParams {
    #[serde(default)]
    title: String,
    #[serde(default)]
    channel: String,
    duration: Option<String>,
}

/// Not-found lookups are retried after this long; found lyrics are cached forever.
const LYRICS_MISS_TTL: i64 = 24 * 3600;

/// Checks the id and title/channel/duration query shared by the lyrics and meta lookups; returns the duration.
fn song_query(id: &str, p: &LyricsParams) -> ApiResult<Option<f64>> {
    if !ytdlp::valid_video_id(id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    if p.title.trim().is_empty() || p.title.chars().count() > 300 {
        return Err(AppError::bad_request("title must be 1-300 characters"));
    }
    if p.channel.chars().count() > 300 {
        return Err(AppError::bad_request(
            "channel must be at most 300 characters",
        ));
    }
    let duration = match p.duration.as_deref().filter(|d| !d.is_empty()) {
        None => None,
        Some(d) => Some(
            d.parse::<f64>()
                .ok()
                .filter(|d| d.is_finite() && *d >= 0.0)
                .ok_or_else(|| AppError::bad_request("duration must be a number of seconds"))?,
        ),
    };
    Ok(duration)
}

async fn track_lyrics(
    State(s): Shared,
    Path(id): Path<String>,
    Query(p): Query<LyricsParams>,
) -> ApiResult<Json<Lyrics>> {
    let duration = song_query(&id, &p)?;
    let now = ytdlp::now_secs() as i64;
    let cached = db::cached_lyrics(&s.db.lock().unwrap(), &id)?;
    let found = match cached {
        Some((json, at)) if json != "null" || now - at < LYRICS_MISS_TTL => {
            serde_json::from_str::<Option<Lyrics>>(&json).map_err(|e| {
                AppError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("bad lyrics cache: {e}"),
                )
            })?
        }
        _ => {
            let found = lyrics::fetch(&s.http, &p.title, &p.channel, duration)
                .await
                .map_err(AppError::bad_gateway)?;
            let json = serde_json::to_string(&found).expect("lyrics serialize to JSON");
            db::cache_lyrics(&s.db.lock().unwrap(), &id, &json, now)?;
            found
        }
    };
    found
        .map(Json)
        .ok_or_else(|| AppError(StatusCode::NOT_FOUND, "no lyrics".to_string()))
}

/// Song, artist and album from the iTunes catalogue; misses are retried after LYRICS_MISS_TTL.
async fn track_meta(
    State(s): Shared,
    Path(id): Path<String>,
    Query(p): Query<LyricsParams>,
) -> ApiResult<Json<SongMeta>> {
    let duration = song_query(&id, &p)?;
    let now = ytdlp::now_secs() as i64;
    let cached = db::cached_meta(&s.db.lock().unwrap(), &id)?;
    let found = match cached {
        Some((json, at)) if json != "null" || now - at < LYRICS_MISS_TTL => {
            serde_json::from_str::<Option<SongMeta>>(&json).map_err(|e| {
                AppError(StatusCode::INTERNAL_SERVER_ERROR, format!("bad meta cache: {e}"))
            })?
        }
        _ => {
            let found = meta::fetch(&s.http, &p.title, &p.channel, duration)
                .await
                .map_err(AppError::bad_gateway)?;
            let json = serde_json::to_string(&found).expect("meta serialize to JSON");
            db::cache_meta(&s.db.lock().unwrap(), &id, &json, now)?;
            found
        }
    };
    found
        .map(Json)
        .ok_or_else(|| AppError(StatusCode::NOT_FOUND, "no confident match".to_string()))
}

/// Daily mixes are built from this many days of listening.
const DAILY_DAYS: i64 = 60;

/// Today's daily mixes, built once per local day; newly hidden items are filtered out of
/// the cached copy.
async fn daily_mixes(s: &Arc<AppState>, hidden: &db::Hidden) -> ApiResult<Vec<Mix>> {
    let today = chrono::Local::now().date_naive();
    let cached = s
        .daily
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(day, _)| *day == today)
        .map(|(_, mixes)| mixes.clone());
    if let Some(mut mixes) = cached {
        for m in &mut mixes {
            m.tracks.retain(|t| !hidden.hides(t));
        }
        return Ok(mixes);
    }
    let now = ytdlp::now_secs() as i64;
    let since = now - DAILY_DAYS * 24 * 3600;
    let (top, own, recent, taste) = {
        let db = s.db.lock().unwrap();
        (
            db::top_channels(&db, since, 30)?,
            db::top_plays(&db, since, 500)?,
            db::played_ids_since(&db, now - discover::RECENT_SECS)?,
            taste::Taste::load(&db, now - TASTE_DAYS * 24 * 3600)?,
        )
    };
    let clusters = daily::clusters(&top, hidden);
    let fetches: Vec<Vec<_>> = clusters
        .iter()
        .map(|cluster| {
            daily::seeds(cluster, &own, hidden)
                .into_iter()
                .map(|seed| {
                    let s = s.clone();
                    let id = seed.id.clone();
                    let task = tokio::spawn({
                        let id = id.clone();
                        async move {
                            let key = format!("mix:{id}");
                            let state = s.clone();
                            let fetch = async move { in_turn(&state, ytdlp::mix(&id)).await };
                            cached_list(&s, &key, fetch).await
                        }
                    });
                    (id, task)
                })
                .collect()
        })
        .collect();
    let mut mixes = Vec::new();
    for (cluster, seeds) in clusters.iter().zip(fetches) {
        let mut radio_lists = Vec::new();
        for (seed, task) in seeds {
            match task.await {
                Ok(Some(candidates)) => {
                    let registry = channel_registry(s, &candidates);
                    radio_lists.push(radio::rank(
                        &seed,
                        candidates,
                        &taste,
                        &recent,
                        hidden,
                        |t| source_status(t, "", &registry),
                    ))
                }
                Ok(None) => {}
                Err(e) => eprintln!("daily mix task failed: {e}"),
            }
        }
        if let Some(mix) = daily::build(mixes.len() + 1, cluster, &own, &radio_lists, hidden) {
            mixes.push(mix);
        }
    }
    if !mixes.is_empty() {
        *s.daily.lock().unwrap() = Some((today, mixes.clone()));
    }
    Ok(mixes)
}

#[derive(Deserialize)]
struct HomeParams {
    /// Comma-separated `shared::GENRES` keys; unknown ones are ignored.
    genres: Option<String>,
}

/// A playlist of up to 20 songs from a YouTube search, cached under `id` like the other lists.
fn search_section(
    s: &Arc<AppState>,
    hidden: &Arc<db::Hidden>,
    id: String,
    title: String,
    subtitle: String,
    query: &'static str,
) -> JoinHandle<Option<Mix>> {
    let (s, hidden) = (s.clone(), hidden.clone());
    tokio::spawn(async move {
        let state = s.clone();
        let fetch = async move {
            // Over-fetch since the duration filter drops many results.
            let tracks = in_turn(&state, ytdlp::search(query, 40)).await?;
            Ok(tracks
                .into_iter()
                .filter(|t| t.duration <= MAX_SONG_SECS)
                .take(20)
                .collect())
        };
        let mut tracks = cached_list(&s, &id, fetch).await?;
        tracks.retain(|t| !hidden.hides(t));
        keep_authentic(&s, &mut tracks);
        (!tracks.is_empty()).then_some(Mix {
            id,
            title,
            subtitle,
            tracks,
        })
    })
}

async fn home(State(s): Shared, Query(p): Query<HomeParams>) -> ApiResult<Json<Home>> {
    let recent = db::recent_plays(&s.db.lock().unwrap(), 12)?;
    let hidden = Arc::new(db::hidden(&s.db.lock().unwrap())?);
    // Mixes follow what the user plays most over the last 30 days, one per channel.
    let month_ago = ytdlp::now_secs() as i64 - 30 * 24 * 3600;
    let top = db::top_plays(&s.db.lock().unwrap(), month_ago, 50)?;
    let mut seeds: Vec<Track> = Vec::new();
    for t in top.iter().filter(|t| !hidden.hides(t)) {
        if seeds.len() < 3 && !seeds.iter().any(|seed| seed.channel_id == t.channel_id) {
            seeds.push(t.clone());
        }
    }

    // Spawned so they keep loading, one after another, when this request stops waiting.
    let mixes: Vec<_> = seeds
        .into_iter()
        .map(|seed| {
            let s = s.clone();
            let hidden = hidden.clone();
            tokio::spawn(async move {
                let id = format!("mix:{}", seed.id);
                let seed_id = seed.id.clone();
                let state = s.clone();
                let fetch = async move { in_turn(&state, ytdlp::mix(&seed_id)).await };
                let mut tracks: Vec<_> = cached_list(&s, &id, fetch)
                    .await?
                    .into_iter()
                    .filter(|t| t.id != seed.id && !hidden.hides(t))
                    .collect();
                keep_authentic(&s, &mut tracks);
                (!tracks.is_empty()).then(|| Mix {
                    id,
                    title: format!("{} Mix", seed.channel),
                    subtitle: format!("Based on {}", seed.title),
                    tracks,
                })
            })
        })
        .collect();
    let playlists: Vec<_> = CURATED
        .iter()
        .map(|&(key, title, subtitle, query)| {
            search_section(&s, &hidden, format!("pl:{key}"), title.into(), subtitle.into(), query)
        })
        .collect();
    let picked: Vec<&str> = p.genres.as_deref().unwrap_or("").split(',').collect();
    let genres: Vec<_> = shared::GENRES
        .iter()
        .filter(|(key, ..)| picked.contains(key))
        .take(shared::MAX_GENRES)
        .map(|&(key, name, query)| {
            let subtitle = format!("Popular {name} songs");
            search_section(&s, &hidden, format!("genre:{key}"), name.into(), subtitle, query)
        })
        .collect();

    let daily = tokio::spawn({
        let (s, hidden) = (s.clone(), hidden.clone());
        async move { daily_mixes(&s, &hidden).await }
    });
    // A cold start fetches every section from YouTube (several seconds); Home shows what is
    // ready and the app asks again for the rest.
    let deadline = tokio::time::Instant::now() + HOME_WAIT;
    let (daily, daily_partial) = match tokio::time::timeout_at(deadline, daily).await {
        Ok(Ok(daily)) => (daily?, false),
        Ok(Err(e)) => {
            eprintln!("daily mixes task failed: {e}");
            (Vec::new(), false)
        }
        Err(_) => (Vec::new(), true),
    };
    let (mixes, mixes_partial) = join_sections(mixes, deadline).await;
    let (playlists, playlists_partial) = join_sections(playlists, deadline).await;
    let (genres, genres_partial) = join_sections(genres, deadline).await;
    let home = Home {
        recent,
        mixes,
        playlists,
        daily,
        genres,
        partial: daily_partial || mixes_partial || playlists_partial || genres_partial,
    };
    // The remaining sections come first; the app asks again until none are left.
    if home.partial {
        return Ok(Json(home));
    }
    let firsts = home.recent.iter().take(2).chain(
        home.daily
            .iter()
            .chain(&home.mixes)
            .chain(&home.genres)
            .chain(&home.playlists)
            .flat_map(|m| m.tracks.iter().take(2)),
    );
    prefetch(&s, firsts);
    Ok(Json(home))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_is_parsed_and_capped() {
        assert_eq!(upstream_range(None), Some((0, CHUNK - 1)));
        assert_eq!(upstream_range(Some("bytes=0-")), Some((0, CHUNK - 1)));
        assert_eq!(upstream_range(Some("bytes=100-199")), Some((100, 199)));
        assert_eq!(
            upstream_range(Some("bytes=0-99999999")),
            Some((0, CHUNK - 1))
        );
        assert_eq!(
            upstream_range(Some("bytes=5000000-")),
            Some((5_000_000, 5_000_000 + CHUNK - 1))
        );
        for bad in [
            "",
            "bytes=",
            "bytes=-500",
            "bytes=200-100",
            "bytes=0-1,5-9",
            "items=0-1",
            "bytes=x-",
        ] {
            assert_eq!(upstream_range(Some(bad)), None, "{bad}");
        }
    }

    #[tokio::test]
    async fn home_sections_load_one_at_a_time() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let state = memory_state();
        let (running, most) = (AtomicU32::new(0), AtomicU32::new(0));
        let section = || {
            in_turn(&state, async {
                most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(10)).await;
                running.fetch_sub(1, Ordering::SeqCst);
            })
        };
        tokio::join!(section(), section(), section());
        assert_eq!(most.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn concurrent_calls_share_one_run() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let map: InFlight<u32> = Mutex::new(HashMap::new());
        let runs = AtomicU32::new(0);
        let work = || async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            runs.fetch_add(1, Ordering::SeqCst) + 7
        };
        let (a, b) = tokio::join!(dedup(&map, "x", work()), dedup(&map, "x", work()));
        assert_eq!((a, b), (7, 7));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert!(map.lock().unwrap().is_empty());
        assert_eq!(dedup(&map, "x", work()).await, 8);
    }

    fn track(id: &str, title: &str, channel: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            channel: channel.into(),
            channel_id: format!("UC{}", channel.replace(' ', "")),
            duration: 200,
        }
    }

    #[test]
    fn search_puts_artists_first_and_shows_each_song_once() {
        let results = vec![
            track("a0000000000", "Linkin Park - Numb", "LatinHype"),
            track("b0000000000", "Numb (Official Music Video) • Linkin Park", "Linkin Park"),
            track("c0000000000", "Linkin Park -  Numb (Lyrics)", "7clouds"),
            track("d0000000000", "Adele - Hello", "Adele"),
            track("e0000000000", "Lionel Richie - Hello", "Lionel Richie"),
            track("f0000000000", "Numb - Linkin Park (Piano Cover)", "Keys Corner"),
        ];
        let out = authentic_first(results, "numb", &source::Registry::new());
        let ids: Vec<&str> = out.iter().map(|t| t.id.as_str()).collect();
        // The re-upload and the lyrics copy of Numb fold into the official video; two songs
        // called Hello by different artists both stay; the cover stays, last.
        assert_eq!(ids, ["b0000000000", "d0000000000", "e0000000000", "f0000000000"]);
    }

    #[test]
    fn learning_never_overrides_the_users_call() {
        let conn = db::open(":memory:").unwrap();
        db::learn_channel(&conn, "UCa", "linkinpark", source::Kind::Official, 1).unwrap();
        db::set_channel_source(&conn, "UCb", "musicastudios", source::Kind::Official, 1).unwrap();
        db::set_channel_source(&conn, "UCa", "linkinpark", source::Kind::Rejected, 2).unwrap();
        db::learn_channel(&conn, "UCa", "linkinpark", source::Kind::Official, 3).unwrap();
        let reg = db::channel_registry(&conn).unwrap();
        assert_eq!(reg.get("UCa"), Some(&source::Kind::Rejected));
        assert_eq!(reg.get("UCb"), Some(&source::Kind::Official));
    }

    #[tokio::test]
    async fn stored_lists_are_served_then_refreshed() {
        let state = memory_state();
        let track = |id: &str| Track {
            id: id.into(),
            title: "t".into(),
            channel: "c".into(),
            channel_id: "UCSJ4gkVC6NrvII8umztf0Ow".into(),
            duration: 100,
        };
        let old = vec![track("n61ULEU7CO0")];
        let new = vec![track("dQw4w9WgXcQ")];
        let failing = async { Err::<Vec<Track>, _>("offline".to_string()) };

        let got = cached_list(&state, "pl:x", std::future::ready(Ok(old.clone()))).await;
        assert_eq!(got.as_ref(), Some(&old));
        // A restart empties memory; the stored copy is served without fetching.
        state.lists.lock().unwrap().clear();
        assert_eq!(
            cached_list(&state, "pl:x", failing).await.as_ref(),
            Some(&old)
        );

        // Older than an hour: still served at once, replaced in the background.
        let json = serde_json::to_string(&old).unwrap();
        db::cache_meta(&state.db.lock().unwrap(), "list:pl:x", &json, 0).unwrap();
        state.lists.lock().unwrap().clear();
        let got = cached_list(&state, "pl:x", std::future::ready(Ok(new.clone()))).await;
        assert_eq!(got.as_ref(), Some(&old));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            state.lists.lock().unwrap().get("pl:x").map(|(_, t)| t),
            Some(&new)
        );
    }

    fn memory_state() -> Arc<AppState> {
        Arc::new(AppState {
            db: Mutex::new(db::open(":memory:").unwrap()),
            http: reqwest::Client::new(),
            streams: Mutex::new(HashMap::new()),
            resolving: Mutex::new(HashMap::new()),
            background: Semaphore::new(1),
            // No permits: the test never starts yt-dlp to prefetch audio.
            prepares: Semaphore::new(0),
            sections: Semaphore::new(1),
            lists: Mutex::new(HashMap::new()),
            fetching: Mutex::new(HashMap::new()),
            ytdlp_version: OnceCell::new(),
            data_dir: PathBuf::new(),
            download_tasks: Mutex::new(HashMap::new()),
            download_slots: Semaphore::new(2),
            daily: Mutex::new(None),
            imports: Mutex::new(HashMap::new()),
        })
    }

    #[tokio::test]
    async fn track_radio_leads_with_the_artist_then_mixes_related_and_favourites() {
        let state = memory_state();
        let lp = "UCZU9T1ceaOgwfLRq7OKFU4Q";
        let song = |id: &str, title: &str, channel: &str, channel_id: &str| Track {
            id: id.into(),
            title: title.into(),
            channel: channel.into(),
            channel_id: channel_id.into(),
            duration: 200,
        };
        let lp_song = |id: &str, name: &str| song(id, &format!("{name} - Linkin Park"), "Linkin Park", lp);
        let mut mix = vec![lp_song("seed0000000", "Numb"), lp_song("lp000000001", "Faint")];
        mix.extend((0..6).map(|i| song(&format!("muse0000{i:03}"), &format!("Muse - Song {i}"), "Muse", "UCmuse")));
        let catalog: Vec<Track> = (0..10).map(|i| lp_song(&format!("lp0000001{i:02}"), &format!("Album Song {i}"))).collect();
        {
            let mut lists = state.lists.lock().unwrap();
            lists.insert("mix:seed0000000".into(), (Instant::now(), mix));
            lists.insert(format!("catalog:{lp}"), (Instant::now(), catalog));
            let db = state.db.lock().unwrap();
            db::set_channel_source(&db, lp, "linkinpark", source::Kind::Official, 0).unwrap();
            // A favourite heard to the end yesterday, and a song played a minute ago that must not return.
            let fave = song("hindia00001", "Hindia - Evaluasi", "Hindia", "UChindia");
            let now = ytdlp::now_secs() as i64;
            db::record_listen(&db, &fave, now - 24 * 3600, 200.0).unwrap();
            db::record_play(&db, &lp_song("lp000000105", "Album Song 5"), now - 60).unwrap();
        }
        let params = Query(RadioParams { artist: None });
        let Ok(Json(out)) = radio(State(state.clone()), Path("seed0000000".into()), params).await else {
            panic!("radio failed");
        };
        let ids: Vec<&str> = out.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(&ids[..2], ["lp000000001", "lp000000100"], "the mix's pick from the artist leads");
        assert!(!ids.contains(&"seed0000000") && !ids.contains(&"lp000000105"));
        assert!(ids.contains(&"hindia00001"));
        assert_eq!(out.iter().filter(|t| t.channel_id == "UCmuse").count(), 6);
        assert_eq!(out.len(), 1 + 9 + 6 + 1);
    }

    #[test]
    fn listen_seconds_are_bounded_by_duration() {
        let listen = |seconds: f64| NewListen {
            track: Track {
                id: "n61ULEU7CO0".into(),
                title: "t".into(),
                channel: "c".into(),
                channel_id: "UCSJ4gkVC6NrvII8umztf0Ow".into(),
                duration: 100,
            },
            started_at: 1_700_000_000,
            seconds,
        };
        for ok in [0.5, 100.0, 130.0] {
            assert!(valid_listen(&listen(ok)).is_ok(), "{ok}");
        }
        for bad in [0.0, -1.0, 130.5, f64::NAN, f64::INFINITY] {
            assert!(valid_listen(&listen(bad)).is_err(), "{bad}");
        }
        let mut bad_id = listen(10.0);
        bad_id.track.id = "--exec=ls".into();
        assert!(valid_listen(&bad_id).is_err());
    }

    #[test]
    fn covers_are_sniffed_by_magic_bytes() {
        assert_eq!(sniff_image(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some("png"));
        assert_eq!(sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]), Some("jpg"));
        assert_eq!(sniff_image(b"RIFF\x24\0\0\0WEBPVP8 "), Some("webp"));
        for bad in [
            &b""[..],
            b"GIF89a",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
            b"RIFF\x24\0\0\0WAVEfmt ",
            b"RIFF",
            b"\x89PNG",
        ] {
            assert_eq!(sniff_image(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn playlist_links_and_ids_are_parsed() {
        let id = "PLzgVPDDV8B8dWJbuhdUcxgW0yLYTJ9-IQ";
        for ok in [
            id.to_string(),
            format!(" {id} "),
            format!("https://www.youtube.com/playlist?list={id}"),
            format!("https://youtube.com/watch?v=z-eSwXoTSjk&list={id}&index=2"),
            format!("https://music.youtube.com/playlist?list={id}&si=abc"),
            format!("https://m.youtube.com/playlist?list={id}"),
            format!("https://youtu.be/z-eSwXoTSjk?list={id}"),
        ] {
            assert_eq!(playlist_ref(&ok).as_deref(), Some(id), "{ok}");
        }
        for bad in [
            "https://www.youtube.com/watch?v=z-eSwXoTSjk".to_string(),
            format!("https://evil.com/playlist?list={id}"),
            format!("https://youtube.com.evil.com/playlist?list={id}"),
            format!("ftp://youtube.com/playlist?list={id}"),
            "https://www.youtube.com/playlist?list=--exec%20x".to_string(),
            "short".to_string(),
        ] {
            assert_eq!(playlist_ref(&bad), None, "{bad}");
        }
    }

    #[tokio::test]
    async fn audio_headers_are_set_and_exposed_to_the_webview() {
        let app = Router::new()
            .route(
                "/a",
                get(|| async {
                    let f = ytdlp::AudioFormat {
                        codec: "opus".into(),
                        bitrate_kbps: Some(142),
                        sample_rate: Some(48000),
                        container: "webm".into(),
                    };
                    audio_headers(Response::builder(), &f)
                        .body(Body::empty())
                        .unwrap()
                }),
            )
            .layer(cors());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let resp = reqwest::Client::new()
            .get(format!("http://{addr}/a"))
            .header(header::ORIGIN, "http://tauri.localhost")
            .send()
            .await
            .unwrap();
        let h = resp.headers();
        let get = |name: &str| h.get(name).unwrap().to_str().unwrap().to_string();
        assert_eq!(get("content-type"), "audio/webm");
        assert_eq!(get("x-audio-codec"), "opus");
        assert_eq!(get("x-audio-bitrate"), "142");
        assert_eq!(get("x-audio-samplerate"), "48000");
        let exposed = get("access-control-expose-headers");
        for name in ["x-audio-codec", "x-audio-bitrate", "x-audio-samplerate"] {
            assert!(exposed.contains(name), "{exposed}");
        }
    }

    #[test]
    fn only_local_origins_are_trusted() {
        for ok in [
            "http://tauri.localhost",
            "tauri://localhost",
            "http://localhost:5173",
            "http://127.0.0.1:8000",
            "http://localhost",
        ] {
            assert!(trusted_origin(ok.as_bytes()), "{ok}");
        }
        for bad in [
            "https://evil.com",
            "http://localhost.evil.com",
            "http://evil.com:localhost",
            "http://127.0.0.1.nip.io",
            "null",
            "",
        ] {
            assert!(!trusted_origin(bad.as_bytes()), "{bad}");
        }
    }
}
