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
    pub description: Option<String>,
    pub has_cover: bool,
}

/// Body of `POST /playlists` and `PUT /playlists/{id}`. On update, a missing description
/// keeps the current one and an empty one clears it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewPlaylist {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Body of `PUT /playlists/{id}/tracks/order`: moves the entry at `from` to `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveTrack {
    pub from: usize,
    pub to: usize,
}

/// Body of `POST /playlists/import`: a YouTube playlist URL or bare playlist id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPlaylist {
    pub url: String,
}

/// Body of `POST /imports`: exactly one of a playlist/album URL (Spotify, Apple Music,
/// Deezer, YouTube) or pasted text ("Artist - Title" lines or CSV). `name` overrides the
/// playlist name, which otherwise comes from the source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewImport {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

/// Reply of `POST /imports`; poll `GET /imports/{job_id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportStarted {
    pub job_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportStatus {
    Parsing,
    Matching,
    Done,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportSource {
    Spotify,
    Apple,
    Deezer,
    Youtube,
    Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnmatchedSong {
    pub title: String,
    pub artist: String,
}

/// Progress of an import job. The playlist is created once matching finishes, holding the
/// matched songs in source order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportJob {
    pub status: ImportStatus,
    pub source: ImportSource,
    /// The source playlist or album name; empty until parsed.
    pub title: String,
    pub total: u32,
    pub matched: u32,
    pub unmatched: Vec<UnmatchedSong>,
    pub playlist: Option<Playlist>,
    /// The source listed fewer songs than it holds (Spotify embeds stop at 100).
    pub truncated: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchKind {
    #[default]
    Tracks,
    Channels,
    Playlists,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelResult {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
}

/// A YouTube playlist found by search; its tracks come from `GET /yt-playlists/{id}/tracks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistResult {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub count: Option<u32>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HiddenKind {
    Track,
    Channel,
}

/// Something the user marked "not interested"; kept out of radio and home suggestions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HiddenItem {
    pub kind: HiddenKind,
    pub id: String,
    pub label: String,
}

/// Body of `PUT /channels/{id}/source`: the user's call on whether a channel publishes the
/// artist's own releases. `kind` is "official" or "rejected"; `channel` is its display name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelSource {
    pub kind: String,
    pub channel: String,
}

/// Body of `PUT /hidden/{kind}/{id}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewHidden {
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Done,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Download {
    pub track: Track,
    pub status: DownloadStatus,
    /// Bytes on disk so far.
    pub bytes: u64,
    pub error: Option<String>,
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

/// Genres a user can pick for Home: key (stored in settings), name, and the YouTube search that
/// fills its playlist.
pub const GENRES: [(&str, &str, &str); 16] = [
    ("pop", "Pop", "pop hits official music video"),
    ("indo-pop", "Pop Indonesia", "lagu pop indonesia hits official music video"),
    ("rock", "Rock", "rock hits official music video"),
    ("indie", "Indie", "indie hits official music video"),
    ("hip-hop", "Hip-Hop", "hip hop hits official music video"),
    ("rnb", "R&B", "r&b hits official music video"),
    ("edm", "EDM", "edm hits official music video"),
    ("k-pop", "K-Pop", "kpop hits official music video"),
    ("j-pop", "J-Pop", "jpop hits official music video"),
    ("metal", "Metal", "metal hits official music video"),
    ("jazz", "Jazz", "jazz classics official audio"),
    ("acoustic", "Acoustic", "acoustic songs official audio"),
    ("reggae", "Reggae", "reggae hits official music video"),
    ("latin", "Latin", "latin hits official music video"),
    ("country", "Country", "country hits official music video"),
    ("dangdut", "Dangdut", "lagu dangdut hits official music video"),
];

/// Genres picked at most; each playlist is a yt-dlp search while its cache is cold.
pub const MAX_GENRES: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Home {
    pub recent: Vec<Track>,
    pub mixes: Vec<Mix>,
    pub playlists: Vec<Mix>,
    /// Up to three mixes from the user's top artists, rebuilt once per day.
    pub daily: Vec<Mix>,
    /// One playlist per genre the user picked (`/home?genres=`), in `GENRES` order.
    #[serde(default)]
    pub genres: Vec<Mix>,
    /// Some sections were still loading; asking again shortly brings them.
    #[serde(default)]
    pub partial: bool,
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
    pub downloads_dir_bytes: u64,
}

/// Sync state of the library (`GET`/`POST /sync/library`): every record with its last change and
/// tombstone, so two devices can merge per record. Times are unix milliseconds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncLibrary {
    pub playlists: Vec<SyncPlaylist>,
    pub entries: Vec<SyncEntry>,
    pub likes: Vec<SyncLike>,
    pub hidden: Vec<SyncHidden>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncPlaylist {
    pub uuid: String,
    pub name: String,
    pub description: Option<String>,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// One song in a playlist; `rank` orders entries (fractional key, compared as a plain string).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncEntry {
    pub uuid: String,
    pub playlist: String,
    pub track: Track,
    pub rank: String,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncLike {
    pub track: Track,
    /// Unix seconds, orders Liked Songs.
    pub liked_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncHidden {
    pub kind: HiddenKind,
    pub id: String,
    pub label: String,
    /// Unix seconds.
    pub hidden_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// Plays and listens recorded on one device (`GET /sync/events`, `POST /sync/events/{device}`).
/// They are never edited, so merging is a union by `uuid`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncEvents {
    pub plays: Vec<SyncPlay>,
    pub listens: Vec<SyncListen>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncPlay {
    pub uuid: String,
    pub track: Track,
    /// Unix seconds.
    pub played_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncListen {
    pub uuid: String,
    pub track: Track,
    /// Unix seconds.
    pub started_at: i64,
    pub seconds: f64,
}
