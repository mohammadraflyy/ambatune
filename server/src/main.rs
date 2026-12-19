mod db;
mod lyrics;
mod meta;
mod radio;
mod stats;
mod ytdlp;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use rusqlite::Connection;
use serde::Deserialize;
use shared::{
    ApiError, Health, Home, Lyrics, Mix, NewListen, NewPlaylist, Playlist, SongMeta, Stats,
    StatsRange, Track,
};
use tokio::sync::{OnceCell, Semaphore};
use tower_http::cors::{AllowOrigin, CorsLayer};

/// Shared slots for work in progress, keyed by id, so concurrent callers await one run.
type InFlight<T> = Mutex<HashMap<String, Arc<OnceCell<T>>>>;

struct AppState {
    db: Mutex<Connection>,
    http: reqwest::Client,
    /// Resolved stream URLs, with whether googlevideo has already served a range for them.
    streams: Mutex<HashMap<String, (ytdlp::Resolved, bool)>>,
    resolving: InFlight<Result<ytdlp::Resolved, String>>,
    /// Caps background prepares; `stream` resolves never wait on it.
    prepares: Semaphore,
    /// yt-dlp-backed home sections by key ("mix:<id>", "pl:<key>"), with fetch time.
    lists: Mutex<HashMap<String, (Instant, Vec<Track>)>>,
    ytdlp_version: OnceCell<String>,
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

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.0, Json(ApiError { error: self.1 })).into_response()
    }
}

type ApiResult<T> = Result<T, AppError>;

#[tokio::main]
async fn main() {
    let data_dir = std::env::var("AMBATUNE_DATA_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&data_dir).expect("create AMBATUNE_DATA_DIR");
    let db_path = std::path::Path::new(&data_dir).join("ambatune.db");
    let conn = db::open(&db_path.to_string_lossy())
        .unwrap_or_else(|e| panic!("open {}: {e}", db_path.display()));
    let port: u16 = std::env::var("AMBATUNE_PORT")
        .map_or(Ok(7878), |p| p.parse())
        .expect("AMBATUNE_PORT must be a port number");
    ytdlp::spawn_self_update();
    let state = Arc::new(AppState {
        db: Mutex::new(conn),
        http: reqwest::Client::new(),
        streams: Mutex::new(HashMap::new()),
        resolving: Mutex::new(HashMap::new()),
        prepares: Semaphore::new(3),
        lists: Mutex::new(HashMap::new()),
        ytdlp_version: OnceCell::new(),
    });
    // LAN-only single-user app, so any origin (Tauri webview, test pages) is fine.
    let cors = CorsLayer::new()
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
        ]);
    let app = Router::new()
        .route("/search", get(search))
        .route("/channels/{channel_id}/tracks", get(channel_tracks))
        .route("/tracks/{id}/stream", get(stream))
        .route("/tracks/{id}/prepare", post(prepare_track))
        .route("/tracks/{id}/radio", get(radio))
        .route("/tracks/{id}/lyrics", get(track_lyrics))
        .route("/tracks/{id}/meta", get(track_meta))
        .route("/playlists", get(list_playlists).post(create_playlist))
        .route(
            "/playlists/{id}",
            put(rename_playlist).delete(delete_playlist),
        )
        .route(
            "/playlists/{id}/tracks",
            get(playlist_tracks).post(add_track),
        )
        .route("/playlists/{id}/tracks/{position}", delete(remove_track))
        .route("/history", get(history).post(record_play))
        .route("/home", get(home))
        .route("/listens", post(record_listen))
        .route("/stats", get(stats))
        .route("/health", get(health))
        .layer(cors)
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap_or_else(|e| panic!("bind 127.0.0.1:{port}: {e}"));
    axum::serve(listener, app).await.expect("server error");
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
}

async fn search(State(s): Shared, Query(p): Query<SearchParams>) -> ApiResult<Json<Vec<Track>>> {
    if p.q.trim().is_empty() || p.q.chars().count() > 200 {
        return Err(AppError::bad_request("q must be 1-200 characters"));
    }
    let tracks = ytdlp::search(&p.q, 20)
        .await
        .map_err(AppError::bad_gateway)?;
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
    Ok(Json(tracks))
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

async fn resolve_shared(s: &AppState, id: &str) -> Result<ytdlp::Resolved, String> {
    dedup(&s.resolving, id, async {
        let r = ytdlp::resolve(id).await?;
        s.streams
            .lock()
            .unwrap()
            .insert(id.to_string(), (r.clone(), false));
        Ok(r)
    })
    .await
}

fn mark_warm(s: &AppState, id: &str, url: &str) {
    if let Some(entry) = s.streams.lock().unwrap().get_mut(id)
        && entry.0.url == url
    {
        entry.1 = true;
    }
}

fn needs_prepare(s: &AppState, id: &str) -> bool {
    let cached = s
        .streams
        .lock()
        .unwrap()
        .get(id)
        .is_some_and(|(r, _)| r.is_fresh());
    !cached && !s.resolving.lock().unwrap().contains_key(id)
}

/// Resolves and warms `id` in the background so a later `stream` starts without waiting.
fn prepare(s: &Arc<AppState>, id: String) {
    if !needs_prepare(s, &id) {
        return;
    }
    let s = s.clone();
    tokio::spawn(async move {
        let Ok(_permit) = s.prepares.acquire().await else {
            return;
        };
        if !needs_prepare(&s, &id) {
            return;
        }
        let r = match resolve_shared(&s, &id).await {
            Ok(r) => r,
            Err(e) => {
                eprintln!("prepare {id} failed: {e}");
                return;
            }
        };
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
                mark_warm(&s, &id, &r.url);
                return;
            }
        }
    });
}

fn prefetch<'a>(s: &Arc<AppState>, tracks: impl Iterator<Item = &'a Track>) {
    for t in tracks.take(6) {
        prepare(s, t.id.clone());
    }
}

async fn prepare_track(State(s): Shared, Path(id): Path<String>) -> ApiResult<StatusCode> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    prepare(&s, id);
    Ok(StatusCode::ACCEPTED)
}

async fn stream(State(s): Shared, Path(id): Path<String>, req: HeaderMap) -> ApiResult<Response> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    let range = req.get(header::RANGE).map(|v| v.to_str().unwrap_or(""));
    let (start, end) =
        upstream_range(range).ok_or_else(|| AppError::bad_request("unsupported Range header"))?;
    let cached = s
        .streams
        .lock()
        .unwrap()
        .get(&id)
        .filter(|(r, _)| r.is_fresh())
        .cloned();
    // A URL that has not served a range yet may still be in its initial 403 window.
    let mut current = cached.map(|(r, warm)| (r, !warm));
    let mut attempts = 0;
    let (upstream, resolved) = loop {
        let (resolved, just_resolved) = match current.take() {
            Some(c) => c,
            None => (
                resolve_shared(&s, &id)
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
                s.streams.lock().unwrap().remove(&id);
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

    mark_warm(&s, &id, &resolved.url);

    let mut out = Response::builder()
        .status(upstream.status())
        .header(header::CONTENT_TYPE, "audio/mp4");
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

async fn create_playlist(
    State(s): Shared,
    Json(p): Json<NewPlaylist>,
) -> ApiResult<Json<Playlist>> {
    let name = valid_name(&p.name)?;
    Ok(Json(db::create_playlist(&s.db.lock().unwrap(), name)?))
}

async fn rename_playlist(
    State(s): Shared,
    Path(id): Path<i64>,
    Json(p): Json<NewPlaylist>,
) -> ApiResult<StatusCode> {
    let name = valid_name(&p.name)?;
    if !db::rename_playlist(&s.db.lock().unwrap(), id, name)? {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_playlist(State(s): Shared, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    if !db::delete_playlist(&s.db.lock().unwrap(), id)? {
        return Err(AppError::not_found());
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

async fn health(State(s): Shared) -> Json<Health> {
    // Failures are not cached, so a yt-dlp installed after startup shows up on the next call.
    let ytdlp = s
        .ytdlp_version
        .get_or_try_init(ytdlp::version)
        .await
        .ok()
        .cloned();
    Json(Health {
        version: env!("CARGO_PKG_VERSION").to_string(),
        ytdlp,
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

/// Longest track kept in curated lists, so they hold songs rather than multi-hour mixes.
const MAX_SONG_SECS: u32 = 15 * 60;

/// Returns the list cached under `key` if under an hour old, else fetches and caches it.
/// A failed fetch is logged and yields None so one section never breaks /home.
async fn cached_list(
    s: &AppState,
    key: &str,
    fetch: impl Future<Output = Result<Vec<Track>, String>>,
) -> Option<Vec<Track>> {
    if let Some((at, tracks)) = s.lists.lock().unwrap().get(key)
        && at.elapsed() < Duration::from_secs(3600)
    {
        return Some(tracks.clone());
    }
    match fetch.await {
        Ok(tracks) => {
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

async fn join_sections(handles: Vec<tokio::task::JoinHandle<Option<Mix>>>) -> Vec<Mix> {
    let mut out = Vec::new();
    for h in handles {
        match h.await {
            Ok(Some(mix)) => out.push(mix),
            Ok(None) => {}
            Err(e) => eprintln!("home section task failed: {e}"),
        }
    }
    out
}

async fn radio(State(s): Shared, Path(id): Path<String>) -> ApiResult<Json<Vec<Track>>> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    let candidates = cached_list(&s, &format!("mix:{id}"), ytdlp::mix(&id))
        .await
        .ok_or_else(|| AppError(StatusCode::BAD_GATEWAY, "could not load radio".to_string()))?;
    let now = ytdlp::now_secs() as i64;
    let (top, recent, before) = {
        let db = s.db.lock().unwrap();
        (
            db::top_channels(&db, now - 30 * 24 * 3600, 5)?,
            db::played_ids_since(&db, now - 3 * 3600)?,
            db::played_ids_since(&db, 0)?,
        )
    };
    let ranked = radio::rank(&id, candidates, &top, &recent, &before);
    prefetch(&s, ranked.iter().take(4));
    Ok(Json(ranked))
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

async fn home(State(s): Shared) -> ApiResult<Json<Home>> {
    let recent = db::recent_plays(&s.db.lock().unwrap(), 12)?;
    // Mixes follow what the user plays most over the last 30 days, one per channel.
    let month_ago = ytdlp::now_secs() as i64 - 30 * 24 * 3600;
    let top = db::top_plays(&s.db.lock().unwrap(), month_ago, 50)?;
    let mut seeds: Vec<Track> = Vec::new();
    for t in &top {
        if seeds.len() < 3 && !seeds.iter().any(|seed| seed.channel_id == t.channel_id) {
            seeds.push(t.clone());
        }
    }

    // Spawned up front so cold fetches run concurrently.
    let mixes: Vec<_> = seeds
        .into_iter()
        .map(|seed| {
            let s = s.clone();
            tokio::spawn(async move {
                let id = format!("mix:{}", seed.id);
                let tracks: Vec<_> = cached_list(&s, &id, ytdlp::mix(&seed.id))
                    .await?
                    .into_iter()
                    .filter(|t| t.id != seed.id)
                    .collect();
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
            let s = s.clone();
            tokio::spawn(async move {
                let id = format!("pl:{key}");
                let fetch = async {
                    // Over-fetch since the duration filter drops many results.
                    let tracks = ytdlp::search(query, 40).await?;
                    Ok(tracks
                        .into_iter()
                        .filter(|t| t.duration <= MAX_SONG_SECS)
                        .take(20)
                        .collect())
                };
                let tracks = cached_list(&s, &id, fetch).await?;
                (!tracks.is_empty()).then(|| Mix {
                    id,
                    title: title.to_string(),
                    subtitle: subtitle.to_string(),
                    tracks,
                })
            })
        })
        .collect();

    let home = Home {
        recent,
        mixes: join_sections(mixes).await,
        playlists: join_sections(playlists).await,
    };
    let firsts = home.recent.iter().take(2).chain(
        home.mixes
            .iter()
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
