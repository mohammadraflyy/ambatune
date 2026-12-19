mod db;
mod ytdlp;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, put};
use axum::{Json, Router};
use rusqlite::Connection;
use serde::Deserialize;
use shared::{ApiError, NewPlaylist, Playlist, Track};

struct AppState {
    db: Mutex<Connection>,
    http: reqwest::Client,
    streams: Mutex<HashMap<String, ytdlp::Resolved>>,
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
    let conn = db::open("tunebox.db").expect("open tunebox.db");
    let state = Arc::new(AppState {
        db: Mutex::new(conn),
        http: reqwest::Client::new(),
        streams: Mutex::new(HashMap::new()),
    });
    let app = Router::new()
        .route("/search", get(search))
        .route("/channels/{channel_id}/tracks", get(channel_tracks))
        .route("/tracks/{id}/stream", get(stream))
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
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:7878")
        .await
        .expect("bind 0.0.0.0:7878");
    axum::serve(listener, app).await.expect("server error");
}

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    q: String,
}

async fn search(Query(p): Query<SearchParams>) -> ApiResult<Json<Vec<Track>>> {
    if p.q.trim().is_empty() || p.q.chars().count() > 200 {
        return Err(AppError::bad_request("q must be 1-200 characters"));
    }
    ytdlp::search(&p.q)
        .await
        .map(Json)
        .map_err(AppError::bad_gateway)
}

async fn channel_tracks(Path(channel_id): Path<String>) -> ApiResult<Json<Vec<Track>>> {
    if !ytdlp::valid_channel_id(&channel_id) {
        return Err(AppError::bad_request("invalid channel id"));
    }
    ytdlp::channel_tracks(&channel_id)
        .await
        .map(Json)
        .map_err(AppError::bad_gateway)
}

async fn stream(State(s): Shared, Path(id): Path<String>, req: HeaderMap) -> ApiResult<Response> {
    if !ytdlp::valid_video_id(&id) {
        return Err(AppError::bad_request("invalid video id"));
    }
    let cached = s
        .streams
        .lock()
        .unwrap()
        .get(&id)
        .filter(|r| r.is_fresh())
        .cloned();
    let mut current = cached.map(|r| (r, false));
    let mut attempts = 0;
    let upstream = loop {
        let (resolved, just_resolved) = match current.take() {
            Some(c) => c,
            None => {
                let r = ytdlp::resolve(&id).await.map_err(AppError::bad_gateway)?;
                s.streams.lock().unwrap().insert(id.clone(), r.clone());
                (r, true)
            }
        };
        let mut rb = s.http.get(&resolved.url);
        for (k, v) in &resolved.headers {
            rb = rb.header(k, v);
        }
        if let Some(range) = req.get(header::RANGE) {
            rb = rb.header(header::RANGE, range);
        }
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
        break resp;
    };
    if !upstream.status().is_success() {
        return Err(AppError::bad_gateway(format!(
            "upstream returned {}",
            upstream.status()
        )));
    }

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
    if !ytdlp::valid_video_id(&t.id) || !ytdlp::valid_channel_id(&t.channel_id) {
        return Err(AppError::bad_request("invalid track id or channel id"));
    }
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
