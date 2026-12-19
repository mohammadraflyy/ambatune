use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub channel_id: String,
    /// Seconds.
    pub duration: u32,
}

impl Track {
    pub fn thumbnail_url(&self) -> String {
        format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewPlaylist {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mix {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Home {
    pub recent: Vec<Track>,
    pub mixes: Vec<Mix>,
    pub playlists: Vec<Mix>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    /// Seconds from the start of the song.
    pub t: f64,
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub synced: Option<Vec<LyricLine>>,
    pub plain: Option<String>,
}

/// Clean song identity for a video, looked up from a music catalogue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongMeta {
    pub song: String,
    pub artist: String,
    pub album: Option<String>,
    pub artwork: Option<String>,
}

/// Body of `POST /listens`: how long a track was actually heard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewListen {
    pub track: Track,
    /// Unix seconds when playback started.
    pub started_at: i64,
    pub seconds: f64,
}

/// Window for `GET /stats`, in the server's local time. Week and month are the last 7 and
/// 30 days including today; year is the last 12 calendar months.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatsRange {
    Day,
    #[default]
    Week,
    Month,
    Year,
    All,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackStat {
    pub track: Track,
    pub seconds: f64,
    /// Listens of at least 30 seconds.
    pub plays: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtistStat {
    pub name: String,
    pub channel_id: String,
    pub seconds: f64,
    pub plays: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayStat {
    /// "YYYY-MM-DD", or "YYYY-MM" for the year and all ranges.
    pub date: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub range: StatsRange,
    pub total_seconds: f64,
    /// Listens of at least 30 seconds.
    pub tracks_played: u32,
    pub distinct_tracks: u32,
    pub distinct_artists: u32,
    pub top_tracks: Vec<TrackStat>,
    pub top_artists: Vec<ArtistStat>,
    /// Every day (or month) in the range, oldest first, zero-filled.
    pub by_day: Vec<DayStat>,
    /// Seconds per local hour of day, 0-23.
    pub by_hour: Vec<f64>,
    /// Consecutive days with a 30 s listen ending today, or yesterday if today has none yet.
    pub streak_days: u32,
    pub longest_streak_days: u32,
    /// Unix seconds of the earliest listen ever.
    pub first_listen_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Health {
    pub version: String,
    pub ytdlp: Option<String>,
}
