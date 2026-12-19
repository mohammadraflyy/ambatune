use reqwest::blocking::{Client, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use shared::{ApiError, NewPlaylist, Playlist, Track};

/// Blocking calls to the tunebox server; only ever used from worker threads.
pub struct Api {
    base: String,
    http: Client,
}

impl Api {
    pub fn new(base: &str, http: Client) -> Self {
        Self {
            base: base.trim().trim_end_matches('/').to_owned(),
            http,
        }
    }

    pub fn search(&self, q: &str) -> Result<Vec<Track>, String> {
        json(send(self.http.get(self.url("/search")).query(&[("q", q)]))?)
    }

    pub fn channel_tracks(&self, channel_id: &str) -> Result<Vec<Track>, String> {
        json(send(self.http.get(self.url(&format!("/channels/{channel_id}/tracks"))))?)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, String> {
        json(send(self.http.get(self.url("/playlists")))?)
    }

    pub fn create_playlist(&self, name: &str) -> Result<(), String> {
        send(self.http.post(self.url("/playlists")).json(&new_playlist(name))).map(drop)
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<(), String> {
        send(self.http.put(self.url(&format!("/playlists/{id}"))).json(&new_playlist(name))).map(drop)
    }

    pub fn delete_playlist(&self, id: i64) -> Result<(), String> {
        send(self.http.delete(self.url(&format!("/playlists/{id}")))).map(drop)
    }

    pub fn playlist_tracks(&self, id: i64) -> Result<Vec<Track>, String> {
        json(send(self.http.get(self.url(&format!("/playlists/{id}/tracks"))))?)
    }

    pub fn add_to_playlist(&self, id: i64, track: &Track) -> Result<(), String> {
        send(self.http.post(self.url(&format!("/playlists/{id}/tracks"))).json(track)).map(drop)
    }

    pub fn remove_from_playlist(&self, id: i64, position: usize) -> Result<(), String> {
        send(self.http.delete(self.url(&format!("/playlists/{id}/tracks/{position}")))).map(drop)
    }

    pub fn stream_url(&self, track_id: &str) -> String {
        self.url(&format!("/tracks/{track_id}/stream"))
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
}

fn new_playlist(name: &str) -> NewPlaylist {
    NewPlaylist {
        name: name.trim().to_owned(),
    }
}

/// Sends a request and turns transport failures and non-2xx replies into a readable message.
pub fn send(req: RequestBuilder) -> Result<Response, String> {
    let resp = req.send().map_err(|e| error_chain(&e))?;
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    Err(match resp.json::<ApiError>() {
        Ok(body) => body.error,
        Err(_) => format!("server replied {status}"),
    })
}

fn json<T: DeserializeOwned>(resp: Response) -> Result<T, String> {
    resp.json().map_err(|e| format!("unexpected reply from server: {e}"))
}

// reqwest's top-level message is just "error sending request"; the cause (e.g. connection refused) is in the source chain.
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut msg = e.to_string();
    let mut source = e.source();
    while let Some(cause) = source {
        msg.push_str(": ");
        msg.push_str(&cause.to_string());
        source = cause.source();
    }
    msg
}
