use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use shared::{DownloadStatus, HiddenItem, HiddenKind, Playlist, Track};

use crate::source;
use crate::sync;
use crate::ytdlp::AudioFormat;

pub fn open(path: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;
    migrate(&conn)?;
    Ok(conn)
}

/// Brings any earlier schema up to date; every step is safe to re-run.
fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS playlists (
             id INTEGER PRIMARY KEY,
             name TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS playlist_tracks (
             playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
             position INTEGER NOT NULL,
             id TEXT NOT NULL,
             title TEXT NOT NULL,
             channel TEXT NOT NULL,
             channel_id TEXT NOT NULL,
             duration INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS playlist_tracks_order ON playlist_tracks(playlist_id, position);
         CREATE TABLE IF NOT EXISTS plays (
             id TEXT NOT NULL,
             title TEXT NOT NULL,
             channel TEXT NOT NULL,
             channel_id TEXT NOT NULL,
             duration INTEGER NOT NULL,
             played_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS listens (
             id TEXT NOT NULL,
             title TEXT NOT NULL,
             channel TEXT NOT NULL,
             channel_id TEXT NOT NULL,
             duration INTEGER NOT NULL,
             started_at INTEGER NOT NULL,
             seconds REAL NOT NULL
         );
         CREATE INDEX IF NOT EXISTS listens_started_at ON listens(started_at);
         CREATE TABLE IF NOT EXISTS lyrics (
             id TEXT PRIMARY KEY,
             json TEXT NOT NULL,
             fetched_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS meta (
             id TEXT PRIMARY KEY,
             json TEXT NOT NULL,
             fetched_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS likes (
             id TEXT PRIMARY KEY,
             title TEXT NOT NULL,
             channel TEXT NOT NULL,
             channel_id TEXT NOT NULL,
             duration INTEGER NOT NULL,
             liked_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS hidden (
             kind TEXT NOT NULL,
             id TEXT NOT NULL,
             label TEXT NOT NULL,
             hidden_at INTEGER NOT NULL,
             PRIMARY KEY (kind, id)
         );
         CREATE TABLE IF NOT EXISTS downloads (
             id TEXT PRIMARY KEY,
             title TEXT NOT NULL,
             channel TEXT NOT NULL,
             channel_id TEXT NOT NULL,
             duration INTEGER NOT NULL,
             status TEXT NOT NULL,
             error TEXT,
             queued_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS artist_channels (
             channel_id TEXT PRIMARY KEY,
             artist TEXT NOT NULL,
             kind TEXT NOT NULL,
             source TEXT NOT NULL,
             verified_at INTEGER NOT NULL
         );",
    )?;
    add_column(conn, "playlists", "description", "TEXT")?;
    // File extension of the cover in the covers dir; NULL = no cover.
    add_column(conn, "playlists", "cover", "TEXT")?;
    // Format of a finished download; NULL ext = an m4a from before formats were recorded.
    add_column(conn, "downloads", "ext", "TEXT")?;
    add_column(conn, "downloads", "codec", "TEXT")?;
    add_column(conn, "downloads", "bitrate", "INTEGER")?;
    add_column(conn, "downloads", "sample_rate", "INTEGER")?;
    migrate_sync(conn)
}

/// 2.3 sync columns (see sync.rs): stable ids, change times in unix ms, tombstones, a rank that
/// orders playlist entries, and event ids. All or nothing, so a crash never leaves half-ranked rows.
fn migrate_sync(conn: &Connection) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    for (table, column, decl) in [
        ("playlists", "uuid", "TEXT"),
        ("playlists", "updated_at", "INTEGER NOT NULL DEFAULT 0"),
        ("playlists", "deleted_at", "INTEGER"),
        ("playlist_tracks", "uuid", "TEXT"),
        ("playlist_tracks", "rank", "TEXT"),
        (
            "playlist_tracks",
            "updated_at",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        ("playlist_tracks", "deleted_at", "INTEGER"),
        ("likes", "updated_at", "INTEGER NOT NULL DEFAULT 0"),
        ("likes", "deleted_at", "INTEGER"),
        ("hidden", "updated_at", "INTEGER NOT NULL DEFAULT 0"),
        ("hidden", "deleted_at", "INTEGER"),
        // NULL origin = recorded on this device; otherwise the device it was synced from.
        ("plays", "event_uuid", "TEXT"),
        ("plays", "origin", "TEXT"),
        ("listens", "event_uuid", "TEXT"),
        ("listens", "origin", "TEXT"),
    ] {
        add_column(&tx, table, column, decl)?;
    }
    // Events from before 2.3 get ids derived from the row, so a library copied to a second PC
    // keeps one copy of its history after the two sync. Random ids are 32 hex digits, never p/l.
    tx.execute_batch(
        "UPDATE playlists SET uuid = lower(hex(randomblob(16))) WHERE uuid IS NULL;
         UPDATE playlist_tracks SET uuid = lower(hex(randomblob(16))) WHERE uuid IS NULL;
         UPDATE plays SET event_uuid = 'p' || rowid || '-' || id || '-' || played_at
             WHERE event_uuid IS NULL;
         UPDATE listens SET event_uuid = 'l' || rowid || '-' || id || '-' || started_at
             WHERE event_uuid IS NULL;
         CREATE UNIQUE INDEX IF NOT EXISTS playlists_uuid ON playlists(uuid);
         CREATE UNIQUE INDEX IF NOT EXISTS playlist_tracks_uuid ON playlist_tracks(uuid);
         CREATE INDEX IF NOT EXISTS playlist_tracks_rank ON playlist_tracks(playlist_id, rank);
         CREATE UNIQUE INDEX IF NOT EXISTS plays_event ON plays(event_uuid);
         CREATE UNIQUE INDEX IF NOT EXISTS listens_event ON listens(event_uuid);",
    )?;
    let unranked: Vec<(i64, i64)> = tx
        .prepare("SELECT rowid, position FROM playlist_tracks WHERE rank IS NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_>>()?;
    for (rowid, position) in unranked {
        tx.execute(
            "UPDATE playlist_tracks SET rank = ?2 WHERE rowid = ?1",
            params![rowid, sync::seq_rank(position.max(0) as usize)],
        )?;
    }
    tx.commit()
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn new_uuid(conn: &Connection) -> Result<String> {
    conn.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
}

/// SQLite has no ADD COLUMN IF NOT EXISTS, so check table_info first.
fn add_column(conn: &Connection, table: &str, column: &str, decl: &str) -> Result<()> {
    let exists = conn
        .prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")?
        .exists(params![table, column])?;
    if !exists {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))?;
    }
    Ok(())
}

fn track_from(r: &Row) -> Result<Track> {
    Ok(Track {
        id: r.get(0)?,
        title: r.get(1)?,
        channel: r.get(2)?,
        channel_id: r.get(3)?,
        duration: r.get(4)?,
    })
}

pub fn list_playlists(conn: &Connection) -> Result<Vec<Playlist>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, description, cover IS NOT NULL FROM playlists
         WHERE deleted_at IS NULL ORDER BY id",
    )?;
    stmt.query_map([], |r| {
        Ok(Playlist {
            id: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
            has_cover: r.get(3)?,
        })
    })?
    .collect()
}

pub fn create_playlist(
    conn: &Connection,
    name: &str,
    description: Option<&str>,
) -> Result<Playlist> {
    let description = description.filter(|d| !d.is_empty());
    conn.execute(
        "INSERT INTO playlists (name, description, uuid, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![name, description, new_uuid(conn)?, now_ms()],
    )?;
    Ok(Playlist {
        id: conn.last_insert_rowid(),
        name: name.to_string(),
        description: description.map(String::from),
        has_cover: false,
    })
}

/// Sets the name, and the description when given (empty clears it). Returns false if the
/// playlist does not exist.
pub fn update_playlist(
    conn: &Connection,
    id: i64,
    name: &str,
    description: Option<&str>,
) -> Result<bool> {
    let changed = match description {
        None => conn.execute(
            "UPDATE playlists SET name = ?1, updated_at = ?3 WHERE id = ?2 AND deleted_at IS NULL",
            params![name, id, now_ms()],
        )?,
        Some(d) => conn.execute(
            "UPDATE playlists SET name = ?1, description = ?2, updated_at = ?4
             WHERE id = ?3 AND deleted_at IS NULL",
            params![name, Some(d).filter(|d| !d.is_empty()), id, now_ms()],
        )?,
    };
    Ok(changed > 0)
}

/// Cover file extension: None if the playlist does not exist, Some(None) if it has no cover.
pub fn playlist_cover(conn: &Connection, id: i64) -> Result<Option<Option<String>>> {
    conn.query_row(
        "SELECT cover FROM playlists WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| r.get(0),
    )
    .optional()
}

/// Returns false if the playlist does not exist.
pub fn set_playlist_cover(conn: &Connection, id: i64, ext: Option<&str>) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE playlists SET cover = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![ext, id],
    )? > 0)
}

/// Leaves a tombstone for sync and drops the entries. Returns false if the playlist does not
/// exist.
pub fn delete_playlist(conn: &Connection, id: i64) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let deleted = tx.execute(
        "UPDATE playlists SET deleted_at = ?2, updated_at = ?2, cover = NULL
         WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_ms()],
    )? > 0;
    tx.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", [id])?;
    tx.commit()?;
    Ok(deleted)
}

fn playlist_exists(conn: &Connection, id: i64) -> Result<bool> {
    conn.query_row(
        "SELECT 1 FROM playlists WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |_| Ok(()),
    )
    .optional()
    .map(|r| r.is_some())
}

/// Returns None if the playlist does not exist.
pub fn playlist_tracks(conn: &Connection, id: i64) -> Result<Option<Vec<Track>>> {
    if !playlist_exists(conn, id)? {
        return Ok(None);
    }
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration FROM playlist_tracks
         WHERE playlist_id = ?1 AND deleted_at IS NULL ORDER BY rank, uuid",
    )?;
    let tracks = stmt
        .query_map([id], |r| {
            Ok(Track {
                id: r.get(0)?,
                title: r.get(1)?,
                channel: r.get(2)?,
                channel_id: r.get(3)?,
                duration: r.get(4)?,
            })
        })?
        .collect::<Result<_>>()?;
    Ok(Some(tracks))
}

/// Returns false if the playlist does not exist.
pub fn add_track(conn: &Connection, id: i64, t: &Track) -> Result<bool> {
    if !playlist_exists(conn, id)? {
        return Ok(false);
    }
    append_tracks(conn, id, std::slice::from_ref(t))?;
    Ok(true)
}

/// Live entries of playlist `id` in order: (rowid, rank).
fn entry_ranks(conn: &Connection, id: i64) -> Result<Vec<(i64, String)>> {
    conn.prepare(
        "SELECT rowid, rank FROM playlist_tracks WHERE playlist_id = ?1 AND deleted_at IS NULL
         ORDER BY rank, uuid",
    )?
    .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
    .collect()
}

fn append_tracks(conn: &Connection, id: i64, tracks: &[Track]) -> Result<()> {
    let mut last: String = conn.query_row(
        "SELECT COALESCE(MAX(rank), '') FROM playlist_tracks
         WHERE playlist_id = ?1 AND deleted_at IS NULL",
        [id],
        |r| r.get(0),
    )?;
    // `position` is unused since ranks order entries; schemas before 2.3 still require a value.
    let mut stmt = conn.prepare(
        "INSERT INTO playlist_tracks
         (playlist_id, position, id, title, channel, channel_id, duration, uuid, rank, updated_at)
         VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6, lower(hex(randomblob(16))), ?7, ?8)",
    )?;
    let now = now_ms();
    for t in tracks {
        last = sync::rank_between(&last, None);
        stmt.execute(params![
            id,
            t.id,
            t.title,
            t.channel,
            t.channel_id,
            t.duration,
            last,
            now
        ])?;
    }
    Ok(())
}

/// Appends `tracks` in order, all or nothing. Returns false if the playlist does not exist.
pub fn add_tracks(conn: &Connection, id: i64, tracks: &[Track]) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    if !playlist_exists(&tx, id)? {
        return Ok(false);
    }
    append_tracks(&tx, id, tracks)?;
    tx.commit()?;
    Ok(true)
}

/// Creates a playlist holding `tracks`, all or nothing.
pub fn import_playlist(conn: &Connection, name: &str, tracks: &[Track]) -> Result<Playlist> {
    let tx = conn.unchecked_transaction()?;
    let p = create_playlist(&tx, name, None)?;
    append_tracks(&tx, p.id, tracks)?;
    tx.commit()?;
    Ok(p)
}

/// Moves the entry at `from` to `to`, shifting the entries between. Only the moved entry gets a
/// new rank, so reorders on two devices merge entry by entry. Returns None if the playlist does
/// not exist and Some(false) if either position is out of range.
pub fn move_track(conn: &Connection, id: i64, from: usize, to: usize) -> Result<Option<bool>> {
    let tx = conn.unchecked_transaction()?;
    if !playlist_exists(&tx, id)? {
        return Ok(None);
    }
    let mut order = entry_ranks(&tx, id)?;
    if from >= order.len() || to >= order.len() {
        return Ok(Some(false));
    }
    if from != to {
        let moved = order.remove(from);
        let lo = if to > 0 {
            order[to - 1].1.clone()
        } else {
            String::new()
        };
        let hi = order.get(to).map(|e| e.1.clone());
        let now = now_ms();
        if hi.as_ref().is_some_and(|hi| lo >= *hi) {
            // Two devices gave neighbours the same rank: re-rank the whole list in its new order.
            order.insert(to, moved);
            for (i, (rowid, _)) in order.iter().enumerate() {
                tx.execute(
                    "UPDATE playlist_tracks SET rank = ?2, updated_at = ?3 WHERE rowid = ?1",
                    params![rowid, sync::seq_rank(i), now],
                )?;
            }
        } else {
            tx.execute(
                "UPDATE playlist_tracks SET rank = ?2, updated_at = ?3 WHERE rowid = ?1",
                params![moved.0, sync::rank_between(&lo, hi.as_deref()), now],
            )?;
        }
    }
    tx.commit()?;
    Ok(Some(true))
}

/// Newest first.
pub fn likes(conn: &Connection) -> Result<Vec<Track>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration FROM likes WHERE deleted_at IS NULL
         ORDER BY liked_at DESC, rowid DESC",
    )?;
    stmt.query_map([], track_from)?.collect()
}

pub fn like_ids(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM likes WHERE deleted_at IS NULL ORDER BY liked_at DESC, rowid DESC",
    )?;
    stmt.query_map([], |r| r.get(0))?.collect()
}

/// Liking an already liked track keeps its original position; an unliked one comes back on top.
pub fn like(conn: &Connection, t: &Track, liked_at: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO likes (id, title, channel, channel_id, duration, liked_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (id) DO UPDATE SET title = excluded.title, channel = excluded.channel,
             channel_id = excluded.channel_id, duration = excluded.duration,
             liked_at = excluded.liked_at, updated_at = excluded.updated_at, deleted_at = NULL
         WHERE deleted_at IS NOT NULL",
        params![
            t.id,
            t.title,
            t.channel,
            t.channel_id,
            t.duration,
            liked_at,
            now_ms()
        ],
    )?;
    Ok(())
}

pub fn unlike(conn: &Connection, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE likes SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_ms()],
    )?;
    Ok(())
}

fn kind_str(kind: HiddenKind) -> &'static str {
    match kind {
        HiddenKind::Track => "track",
        HiddenKind::Channel => "channel",
    }
}

/// Newest first.
pub fn list_hidden(conn: &Connection) -> Result<Vec<HiddenItem>> {
    let mut stmt = conn.prepare(
        "SELECT kind, id, label FROM hidden WHERE deleted_at IS NULL
         ORDER BY hidden_at DESC, rowid DESC",
    )?;
    stmt.query_map([], |r| {
        let kind: String = r.get(0)?;
        Ok(HiddenItem {
            kind: if kind == "channel" {
                HiddenKind::Channel
            } else {
                HiddenKind::Track
            },
            id: r.get(1)?,
            label: r.get(2)?,
        })
    })?
    .collect()
}

pub fn hide(conn: &Connection, kind: HiddenKind, id: &str, label: &str, at: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO hidden (kind, id, label, hidden_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (kind, id) DO UPDATE SET label = excluded.label,
             hidden_at = excluded.hidden_at, updated_at = excluded.updated_at, deleted_at = NULL",
        params![kind_str(kind), id, label, at, now_ms()],
    )?;
    Ok(())
}

pub fn unhide(conn: &Connection, kind: HiddenKind, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE hidden SET deleted_at = ?3, updated_at = ?3
         WHERE kind = ?1 AND id = ?2 AND deleted_at IS NULL",
        params![kind_str(kind), id, now_ms()],
    )?;
    Ok(())
}

/// Tracks and channels the user marked "not interested".
#[derive(Debug, Default)]
pub struct Hidden {
    pub tracks: HashSet<String>,
    pub channels: HashSet<String>,
}

impl Hidden {
    pub fn hides(&self, t: &Track) -> bool {
        self.tracks.contains(&t.id) || self.channels.contains(&t.channel_id)
    }
}

/// The channel registry (see source.rs): channel id to kind.
pub fn channel_registry(conn: &Connection) -> Result<source::Registry> {
    let mut stmt = conn.prepare("SELECT channel_id, kind FROM artist_channels")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = source::Registry::new();
    for row in rows {
        let (id, kind) = row?;
        if let Some(kind) = source::Kind::parse(&kind) {
            out.insert(id, kind);
        }
    }
    Ok(out)
}

/// Records what the registry learned about a channel, unless it already knows the channel.
pub fn learn_channel(conn: &Connection, id: &str, artist: &str, kind: source::Kind, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO artist_channels (channel_id, artist, kind, source, verified_at)
         VALUES (?1, ?2, ?3, 'auto', ?4)",
        params![id, artist, kind.as_str(), now],
    )?;
    Ok(())
}

/// The user's own call on a channel, which replaces anything learned.
pub fn set_channel_source(conn: &Connection, id: &str, artist: &str, kind: source::Kind, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO artist_channels (channel_id, artist, kind, source, verified_at)
         VALUES (?1, ?2, ?3, 'manual', ?4)",
        params![id, artist, kind.as_str(), now],
    )?;
    Ok(())
}

pub fn hidden(conn: &Connection) -> Result<Hidden> {
    let mut out = Hidden::default();
    let mut stmt = conn.prepare("SELECT kind, id FROM hidden WHERE deleted_at IS NULL")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (kind, id) = row?;
        if kind == "channel" {
            out.channels.insert(id);
        } else {
            out.tracks.insert(id);
        }
    }
    Ok(out)
}

fn status_str(s: DownloadStatus) -> &'static str {
    match s {
        DownloadStatus::Queued => "queued",
        DownloadStatus::Downloading => "downloading",
        DownloadStatus::Done => "done",
        DownloadStatus::Error => "error",
    }
}

fn parse_status(s: &str) -> DownloadStatus {
    match s {
        "downloading" => DownloadStatus::Downloading,
        "done" => DownloadStatus::Done,
        "error" => DownloadStatus::Error,
        _ => DownloadStatus::Queued,
    }
}

/// (track, status, error), oldest request first.
pub fn downloads(conn: &Connection) -> Result<Vec<(Track, DownloadStatus, Option<String>)>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration, status, error FROM downloads
         ORDER BY queued_at, rowid",
    )?;
    stmt.query_map([], |r| {
        let status: String = r.get(5)?;
        Ok((track_from(r)?, parse_status(&status), r.get(6)?))
    })?
    .collect()
}

pub fn download_status(conn: &Connection, id: &str) -> Result<Option<DownloadStatus>> {
    conn.query_row("SELECT status FROM downloads WHERE id = ?1", [id], |r| {
        r.get::<_, String>(0)
    })
    .optional()
    .map(|s| s.as_deref().map(parse_status))
}

/// Adds `t` as queued, or re-queues an existing record.
pub fn queue_download(conn: &Connection, t: &Track, at: i64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO downloads
         (id, title, channel, channel_id, duration, status, error, queued_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'queued', NULL, ?6)",
        params![t.id, t.title, t.channel, t.channel_id, t.duration, at],
    )?;
    Ok(())
}

/// Returns false if the record is gone, i.e. the download was cancelled.
pub fn set_download_status(
    conn: &Connection,
    id: &str,
    status: DownloadStatus,
    error: Option<&str>,
) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE downloads SET status = ?2, error = ?3 WHERE id = ?1",
        params![id, status_str(status), error],
    )? > 0)
}

pub fn set_download_format(conn: &Connection, id: &str, f: &AudioFormat) -> Result<()> {
    conn.execute(
        "UPDATE downloads SET ext = ?2, codec = ?3, bitrate = ?4, sample_rate = ?5 WHERE id = ?1",
        params![id, f.container, f.codec, f.bitrate_kbps, f.sample_rate],
    )?;
    Ok(())
}

/// Format of `id` if its download finished.
pub fn download_format(conn: &Connection, id: &str) -> Result<Option<AudioFormat>> {
    conn.query_row(
        "SELECT ext, codec, bitrate, sample_rate FROM downloads WHERE id = ?1 AND status = 'done'",
        [id],
        |r| {
            let Some(container) = r.get::<_, Option<String>>(0)? else {
                return Ok(AudioFormat::legacy_m4a());
            };
            Ok(AudioFormat {
                container,
                codec: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                bitrate_kbps: r.get(2)?,
                sample_rate: r.get(3)?,
            })
        },
    )
    .optional()
}

pub fn delete_download(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM downloads WHERE id = ?1", [id])?;
    Ok(())
}

/// Marks downloads interrupted by a restart as queued again and returns their ids.
pub fn requeue_unfinished(conn: &Connection) -> Result<Vec<String>> {
    conn.execute(
        "UPDATE downloads SET status = 'queued' WHERE status = 'downloading'",
        [],
    )?;
    let mut stmt =
        conn.prepare("SELECT id FROM downloads WHERE status = 'queued' ORDER BY queued_at, rowid")?;
    stmt.query_map([], |r| r.get(0))?.collect()
}

/// Removes the entry at `position`, leaving a tombstone for sync. Returns false if no such entry.
pub fn remove_track(conn: &Connection, id: i64, position: i64) -> Result<bool> {
    let Ok(at) = usize::try_from(position) else {
        return Ok(false);
    };
    let Some(&(rowid, _)) = entry_ranks(conn, id)?.get(at) else {
        return Ok(false);
    };
    conn.execute(
        "UPDATE playlist_tracks SET deleted_at = ?2, updated_at = ?2 WHERE rowid = ?1",
        params![rowid, now_ms()],
    )?;
    Ok(true)
}

pub fn record_play(conn: &Connection, t: &Track, played_at: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO plays (id, title, channel, channel_id, duration, played_at, event_uuid)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, lower(hex(randomblob(16))))",
        params![
            t.id,
            t.title,
            t.channel,
            t.channel_id,
            t.duration,
            played_at
        ],
    )?;
    Ok(())
}

pub fn record_listen(conn: &Connection, t: &Track, started_at: i64, seconds: f64) -> Result<()> {
    conn.execute(
        "INSERT INTO listens
         (id, title, channel, channel_id, duration, started_at, seconds, event_uuid)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, lower(hex(randomblob(16))))",
        params![
            t.id,
            t.title,
            t.channel,
            t.channel_id,
            t.duration,
            started_at,
            seconds
        ],
    )?;
    Ok(())
}

/// Distinct tracks, most recently played first.
pub fn recent_plays(conn: &Connection, limit: u32) -> Result<Vec<Track>> {
    // SQLite takes the bare columns from the row holding MAX(played_at), i.e. the latest play.
    // Not rowid: plays synced from another device are inserted after newer local ones.
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration, MAX(played_at) AS last FROM plays
         GROUP BY id ORDER BY last DESC LIMIT ?1",
    )?;
    stmt.query_map([limit], |r| {
        Ok(Track {
            id: r.get(0)?,
            title: r.get(1)?,
            channel: r.get(2)?,
            channel_id: r.get(3)?,
            duration: r.get(4)?,
        })
    })?
    .collect()
}

/// Distinct tracks played since `since` (unix secs), most played first, ties broken by recency.
pub fn top_plays(conn: &Connection, since: i64, limit: u32) -> Result<Vec<Track>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration, COUNT(*) AS n, MAX(rowid) AS last
         FROM plays WHERE played_at >= ?1
         GROUP BY id ORDER BY n DESC, last DESC LIMIT ?2",
    )?;
    stmt.query_map(params![since, limit], |r| {
        Ok(Track {
            id: r.get(0)?,
            title: r.get(1)?,
            channel: r.get(2)?,
            channel_id: r.get(3)?,
            duration: r.get(4)?,
        })
    })?
    .collect()
}

/// Listens since `since` (unix secs), with the seconds heard.
pub fn listens_since(conn: &Connection, since: i64) -> Result<Vec<(Track, f64)>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration, seconds FROM listens WHERE started_at >= ?1",
    )?;
    stmt.query_map([since], |r| Ok((track_from(r)?, r.get(5)?)))?
        .collect()
}

/// Each song kept in any playlist, once.
pub fn listed_tracks(conn: &Connection) -> Result<Vec<Track>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.title, t.channel, t.channel_id, t.duration FROM playlist_tracks t
         JOIN playlists p ON p.id = t.playlist_id
         WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL GROUP BY t.id",
    )?;
    stmt.query_map([], track_from)?.collect()
}

/// Ids of tracks played since `since` (unix secs).
pub fn played_ids_since(conn: &Connection, since: i64) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT DISTINCT id FROM plays WHERE played_at >= ?1")?;
    stmt.query_map([since], |r| r.get(0))?.collect()
}

/// Channel ids played since `since` (unix secs), most played first, ties broken by recency.
pub fn top_channels(conn: &Connection, since: i64, limit: u32) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT channel_id FROM plays WHERE played_at >= ?1
         GROUP BY channel_id ORDER BY COUNT(*) DESC, MAX(rowid) DESC LIMIT ?2",
    )?;
    stmt.query_map(params![since, limit], |r| r.get(0))?
        .collect()
}

/// Cached lyrics JSON for a video and when it was fetched.
pub fn cached_lyrics(conn: &Connection, id: &str) -> Result<Option<(String, i64)>> {
    conn.query_row(
        "SELECT json, fetched_at FROM lyrics WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub fn cache_lyrics(conn: &Connection, id: &str, json: &str, fetched_at: i64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO lyrics (id, json, fetched_at) VALUES (?1, ?2, ?3)",
        params![id, json, fetched_at],
    )?;
    Ok(())
}

/// Cached song metadata JSON for a video and when it was fetched.
pub fn cached_meta(conn: &Connection, id: &str) -> Result<Option<(String, i64)>> {
    conn.query_row(
        "SELECT json, fetched_at FROM meta WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub fn cache_meta(conn: &Connection, id: &str, json: &str, fetched_at: i64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO meta (id, json, fetched_at) VALUES (?1, ?2, ?3)",
        params![id, json, fetched_at],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("t {id}"),
            channel: "c".into(),
            channel_id: "UCSJ4gkVC6NrvII8umztf0Ow".into(),
            duration: 60,
        }
    }

    #[test]
    fn playlist_crud() {
        let conn = open(":memory:").unwrap();
        let p = create_playlist(&conn, "mix", Some("for focus")).unwrap();
        assert!(update_playlist(&conn, p.id, "chill", None).unwrap());
        assert_eq!(
            list_playlists(&conn).unwrap(),
            vec![Playlist {
                id: p.id,
                name: "chill".into(),
                description: Some("for focus".into()),
                has_cover: false,
            }]
        );
        assert!(update_playlist(&conn, p.id, "chill", Some("")).unwrap());
        assert!(set_playlist_cover(&conn, p.id, Some("png")).unwrap());
        let listed = &list_playlists(&conn).unwrap()[0];
        assert_eq!((listed.description.clone(), listed.has_cover), (None, true));
        assert_eq!(
            playlist_cover(&conn, p.id).unwrap(),
            Some(Some("png".into()))
        );
        assert_eq!(playlist_cover(&conn, p.id + 1).unwrap(), None);
        assert!(!update_playlist(&conn, p.id + 1, "x", None).unwrap());

        for id in ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"] {
            assert!(add_track(&conn, p.id, &track(id)).unwrap());
        }
        assert!(remove_track(&conn, p.id, 1).unwrap());
        assert!(!remove_track(&conn, p.id, 5).unwrap());

        let ids: Vec<_> = playlist_tracks(&conn, p.id)
            .unwrap()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(ids, ["aaaaaaaaaaa", "ccccccccccc"]);
        let tombstones: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlist_tracks WHERE deleted_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tombstones, 1);
        assert!(
            remove_track(&conn, p.id, 1).unwrap(),
            "positions skip tombstones"
        );
        assert_eq!(
            playlist_tracks(&conn, p.id).unwrap().unwrap(),
            [track("aaaaaaaaaaa")]
        );

        assert!(delete_playlist(&conn, p.id).unwrap());
        assert_eq!(playlist_tracks(&conn, p.id).unwrap(), None);
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    fn ids(conn: &Connection, p: i64) -> Vec<String> {
        playlist_tracks(conn, p)
            .unwrap()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect()
    }

    #[test]
    fn move_track_reorders_entries() {
        let conn = open(":memory:").unwrap();
        let p = create_playlist(&conn, "p", None).unwrap();
        let tracks: Vec<_> = ["a", "b", "c", "d"].map(|c| track(&c.repeat(11))).into();
        assert!(add_tracks(&conn, p.id, &tracks).unwrap());
        assert!(!add_tracks(&conn, p.id + 1, &tracks).unwrap());
        let s = |v: &[&str]| v.iter().map(|c| c.repeat(11)).collect::<Vec<_>>();
        assert_eq!(ids(&conn, p.id), s(&["a", "b", "c", "d"]));

        assert_eq!(move_track(&conn, p.id, 0, 2).unwrap(), Some(true));
        assert_eq!(ids(&conn, p.id), s(&["b", "c", "a", "d"]));
        assert_eq!(move_track(&conn, p.id, 3, 0).unwrap(), Some(true));
        assert_eq!(ids(&conn, p.id), s(&["d", "b", "c", "a"]));
        assert_eq!(move_track(&conn, p.id, 1, 1).unwrap(), Some(true));
        assert_eq!(ids(&conn, p.id), s(&["d", "b", "c", "a"]));
        assert_eq!(move_track(&conn, p.id, 4, 0).unwrap(), Some(false));
        assert_eq!(move_track(&conn, p.id, 0, 4).unwrap(), Some(false));
        assert_eq!(move_track(&conn, p.id + 1, 0, 1).unwrap(), None);

        let imported = import_playlist(&conn, "yt", &tracks[..2]).unwrap();
        assert_eq!(ids(&conn, imported.id), s(&["a", "b"]));
    }

    #[test]
    fn likes_are_idempotent_newest_first() {
        let conn = open(":memory:").unwrap();
        like(&conn, &track("aaaaaaaaaaa"), 10).unwrap();
        like(&conn, &track("bbbbbbbbbbb"), 20).unwrap();
        like(&conn, &track("aaaaaaaaaaa"), 30).unwrap();
        assert_eq!(like_ids(&conn).unwrap(), ["bbbbbbbbbbb", "aaaaaaaaaaa"]);
        assert_eq!(likes(&conn).unwrap()[1], track("aaaaaaaaaaa"));
        unlike(&conn, "aaaaaaaaaaa").unwrap();
        unlike(&conn, "aaaaaaaaaaa").unwrap();
        assert_eq!(like_ids(&conn).unwrap(), ["bbbbbbbbbbb"]);
    }

    #[test]
    fn hidden_items_round_trip() {
        let conn = open(":memory:").unwrap();
        hide(&conn, HiddenKind::Track, "aaaaaaaaaaa", "Song", 1).unwrap();
        hide(
            &conn,
            HiddenKind::Channel,
            "UCSJ4gkVC6NrvII8umztf0Ow",
            "Lofi",
            2,
        )
        .unwrap();
        hide(
            &conn,
            HiddenKind::Channel,
            "UCSJ4gkVC6NrvII8umztf0Ow",
            "Lofi Girl",
            3,
        )
        .unwrap();
        let listed = list_hidden(&conn).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(
            (listed[0].kind, listed[0].label.as_str()),
            (HiddenKind::Channel, "Lofi Girl")
        );
        let h = hidden(&conn).unwrap();
        assert!(h.hides(&track("zzzzzzzzzzz")), "hidden channel");
        unhide(&conn, HiddenKind::Channel, "UCSJ4gkVC6NrvII8umztf0Ow").unwrap();
        let h = hidden(&conn).unwrap();
        assert!(h.hides(&track("aaaaaaaaaaa")));
        assert!(!h.hides(&track("zzzzzzzzzzz")));
    }

    #[test]
    fn download_records_move_through_states() {
        let conn = open(":memory:").unwrap();
        let (a, b) = (track("aaaaaaaaaaa"), track("bbbbbbbbbbb"));
        queue_download(&conn, &a, 1).unwrap();
        queue_download(&conn, &b, 2).unwrap();
        assert_eq!(
            download_status(&conn, &a.id).unwrap(),
            Some(DownloadStatus::Queued)
        );
        assert!(set_download_status(&conn, &a.id, DownloadStatus::Downloading, None).unwrap());
        assert!(set_download_status(&conn, &b.id, DownloadStatus::Error, Some("boom")).unwrap());
        // A restart re-queues the interrupted download but leaves the failed one alone.
        assert_eq!(
            requeue_unfinished(&conn).unwrap(),
            std::slice::from_ref(&a.id)
        );
        assert!(set_download_status(&conn, &a.id, DownloadStatus::Done, None).unwrap());
        let listed = downloads(&conn).unwrap();
        assert_eq!(listed[0], (a.clone(), DownloadStatus::Done, None));
        assert_eq!(
            listed[1],
            (b.clone(), DownloadStatus::Error, Some("boom".into()))
        );

        queue_download(&conn, &b, 3).unwrap();
        assert_eq!(
            download_status(&conn, &b.id).unwrap(),
            Some(DownloadStatus::Queued)
        );
        assert_eq!(download_format(&conn, &b.id).unwrap(), None);
        delete_download(&conn, &b.id).unwrap();
        assert_eq!(download_status(&conn, &b.id).unwrap(), None);
        assert!(!set_download_status(&conn, &b.id, DownloadStatus::Done, None).unwrap());
    }

    #[test]
    fn finished_downloads_keep_their_format() {
        let conn = open(":memory:").unwrap();
        let (a, b) = (track("aaaaaaaaaaa"), track("bbbbbbbbbbb"));
        for t in [&a, &b] {
            queue_download(&conn, t, 1).unwrap();
            set_download_status(&conn, &t.id, DownloadStatus::Done, None).unwrap();
        }
        let opus = AudioFormat {
            codec: "opus".into(),
            bitrate_kbps: Some(142),
            sample_rate: Some(48000),
            container: "webm".into(),
        };
        set_download_format(&conn, &a.id, &opus).unwrap();
        assert_eq!(download_format(&conn, &a.id).unwrap(), Some(opus));
        // Done before formats were recorded.
        assert_eq!(
            download_format(&conn, &b.id).unwrap(),
            Some(AudioFormat::legacy_m4a())
        );
    }

    #[test]
    fn old_schema_is_upgraded_in_place() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE playlists (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             INSERT INTO playlists (name) VALUES ('kept');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let p = &list_playlists(&conn).unwrap()[0];
        assert_eq!(
            (p.name.as_str(), p.description.clone(), p.has_cover),
            ("kept", None, false)
        );
        for table in ["likes", "hidden", "downloads"] {
            let n: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0);
        }
    }

    /// The 2.2.0 schema exactly as its migrate() left it, with a little of everything.
    const V22: &str = "
        CREATE TABLE playlists (id INTEGER PRIMARY KEY, name TEXT NOT NULL, description TEXT, cover TEXT);
        CREATE TABLE playlist_tracks (
            playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
            position INTEGER NOT NULL, id TEXT NOT NULL, title TEXT NOT NULL, channel TEXT NOT NULL,
            channel_id TEXT NOT NULL, duration INTEGER NOT NULL);
        CREATE INDEX playlist_tracks_order ON playlist_tracks(playlist_id, position);
        CREATE TABLE plays (id TEXT NOT NULL, title TEXT NOT NULL, channel TEXT NOT NULL,
            channel_id TEXT NOT NULL, duration INTEGER NOT NULL, played_at INTEGER NOT NULL);
        CREATE TABLE listens (id TEXT NOT NULL, title TEXT NOT NULL, channel TEXT NOT NULL,
            channel_id TEXT NOT NULL, duration INTEGER NOT NULL, started_at INTEGER NOT NULL,
            seconds REAL NOT NULL);
        CREATE INDEX listens_started_at ON listens(started_at);
        CREATE TABLE lyrics (id TEXT PRIMARY KEY, json TEXT NOT NULL, fetched_at INTEGER NOT NULL);
        CREATE TABLE meta (id TEXT PRIMARY KEY, json TEXT NOT NULL, fetched_at INTEGER NOT NULL);
        CREATE TABLE likes (id TEXT PRIMARY KEY, title TEXT NOT NULL, channel TEXT NOT NULL,
            channel_id TEXT NOT NULL, duration INTEGER NOT NULL, liked_at INTEGER NOT NULL);
        CREATE TABLE hidden (kind TEXT NOT NULL, id TEXT NOT NULL, label TEXT NOT NULL,
            hidden_at INTEGER NOT NULL, PRIMARY KEY (kind, id));
        CREATE TABLE downloads (id TEXT PRIMARY KEY, title TEXT NOT NULL, channel TEXT NOT NULL,
            channel_id TEXT NOT NULL, duration INTEGER NOT NULL, status TEXT NOT NULL, error TEXT,
            queued_at INTEGER NOT NULL, ext TEXT, codec TEXT, bitrate INTEGER, sample_rate INTEGER);
        INSERT INTO playlists (name) VALUES ('one'), ('two');
        INSERT INTO playlist_tracks VALUES
            (1, 1, 'bbbbbbbbbbb', 'b', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1),
            (1, 0, 'aaaaaaaaaaa', 'a', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1),
            (1, 2, 'aaaaaaaaaaa', 'a', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1),
            (2, 0, 'ccccccccccc', 'c', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1);
        INSERT INTO plays VALUES
            ('aaaaaaaaaaa', 'a', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1, 5),
            ('aaaaaaaaaaa', 'a', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1, 5);
        INSERT INTO listens VALUES ('aaaaaaaaaaa', 'a', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1, 5, 1.0);
        INSERT INTO likes VALUES ('aaaaaaaaaaa', 'a', 'c', 'UCSJ4gkVC6NrvII8umztf0Ow', 1, 7);
        INSERT INTO hidden VALUES ('track', 'ccccccccccc', 'c', 9);";

    #[test]
    fn v22_library_upgrades_for_sync() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V22).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(ids(&conn, 1), ["aaaaaaaaaaa", "bbbbbbbbbbb", "aaaaaaaaaaa"]);
        assert_eq!(like_ids(&conn).unwrap(), ["aaaaaaaaaaa"]);
        assert_eq!(list_hidden(&conn).unwrap().len(), 1);
        let missing: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM playlists WHERE uuid IS NULL)
                      + (SELECT COUNT(*) FROM playlist_tracks WHERE uuid IS NULL OR rank IS NULL)
                      + (SELECT COUNT(*) FROM plays WHERE event_uuid IS NULL)
                      + (SELECT COUNT(*) FROM listens WHERE event_uuid IS NULL)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(missing, 0);
        // Old rows keep working with every write path.
        assert_eq!(move_track(&conn, 1, 2, 0).unwrap(), Some(true));
        assert!(remove_track(&conn, 1, 1).unwrap());
        assert!(add_track(&conn, 1, &track("ddddddddddd")).unwrap());
        assert_eq!(ids(&conn, 1), ["aaaaaaaaaaa", "bbbbbbbbbbb", "ddddddddddd"]);
        record_play(&conn, &track("bbbbbbbbbbb"), 6).unwrap();
        unlike(&conn, "aaaaaaaaaaa").unwrap();
        assert!(like_ids(&conn).unwrap().is_empty());
        assert!(delete_playlist(&conn, 2).unwrap());
        assert_eq!(list_playlists(&conn).unwrap().len(), 1);
    }

    /// Upgrades a copy of a real library: AMBATUNE_TEST_DB=<copy of ambatune.db> cargo test -p
    /// server real_library_copy -- --ignored. Never point it at the original.
    #[test]
    #[ignore]
    fn real_library_copy_upgrades() {
        let path = std::env::var("AMBATUNE_TEST_DB").expect("AMBATUNE_TEST_DB");
        let raw = Connection::open(&path).unwrap();
        let count =
            |c: &Connection, sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap() };
        let before: Vec<i64> = [
            "playlists",
            "playlist_tracks",
            "plays",
            "listens",
            "likes",
            "hidden",
        ]
        .iter()
        .map(|t| count(&raw, &format!("SELECT COUNT(*) FROM {t}")))
        .collect();
        let mut orders = Vec::new();
        for (pid,) in raw
            .prepare("SELECT id FROM playlists ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get::<_, i64>(0)?,)))
            .unwrap()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
        {
            let order: Vec<String> = raw
                .prepare("SELECT id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position")
                .unwrap()
                .query_map([pid], |r| r.get(0))
                .unwrap()
                .collect::<Result<_>>()
                .unwrap();
            orders.push((pid, order));
        }
        drop(raw);
        drop(open(&path).unwrap());
        let conn = open(&path).unwrap();
        let after: Vec<i64> = [
            "playlists",
            "playlist_tracks",
            "plays",
            "listens",
            "likes",
            "hidden",
        ]
        .iter()
        .map(|t| count(&conn, &format!("SELECT COUNT(*) FROM {t}")))
        .collect();
        assert_eq!(before, after);
        for (pid, order) in orders {
            assert_eq!(ids(&conn, pid), order, "playlist {pid} keeps its order");
        }
        assert_eq!(list_playlists(&conn).unwrap().len() as i64, before[0]);
        let lib = sync::export(&conn).unwrap();
        assert_eq!(lib.entries.len() as i64, before[1]);
        let events = sync::own_events(&conn, 0).unwrap();
        assert_eq!(
            (events.plays.len() as i64, events.listens.len() as i64),
            (before[2], before[3])
        );
        eprintln!("upgraded {path}: rows per table {after:?}");
    }

    #[test]
    fn recent_plays_are_distinct_newest_first() {
        let conn = open(":memory:").unwrap();
        for (i, id) in ["aaaaaaaaaaa", "bbbbbbbbbbb", "aaaaaaaaaaa", "ccccccccccc"]
            .iter()
            .enumerate()
        {
            record_play(&conn, &track(id), 100 + i as i64).unwrap();
        }
        let ids: Vec<_> = recent_plays(&conn, 12)
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(ids, ["ccccccccccc", "aaaaaaaaaaa", "bbbbbbbbbbb"]);
        assert_eq!(recent_plays(&conn, 1).unwrap().len(), 1);
    }

    #[test]
    fn top_plays_rank_by_count_within_window() {
        let conn = open(":memory:").unwrap();
        let plays = [
            ("aaaaaaaaaaa", 10), // old, outside the window
            ("aaaaaaaaaaa", 11),
            ("aaaaaaaaaaa", 12),
            ("bbbbbbbbbbb", 100),
            ("bbbbbbbbbbb", 101),
            ("ccccccccccc", 102),
            ("ddddddddddd", 103),
        ];
        for (id, at) in plays {
            record_play(&conn, &track(id), at).unwrap();
        }
        let ids: Vec<_> = top_plays(&conn, 50, 12)
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(ids, ["bbbbbbbbbbb", "ddddddddddd", "ccccccccccc"]);
    }

    #[test]
    fn played_ids_and_top_channels_respect_window() {
        let conn = open(":memory:").unwrap();
        let mut b = track("bbbbbbbbbbb");
        b.channel_id = "UCbbbbbbbbbbbbbbbbbbbbbb".into();
        record_play(&conn, &track("aaaaaaaaaaa"), 10).unwrap();
        record_play(&conn, &b, 100).unwrap();
        record_play(&conn, &b, 101).unwrap();
        record_play(&conn, &track("ccccccccccc"), 102).unwrap();
        let ids = played_ids_since(&conn, 100).unwrap();
        assert_eq!(ids, ["bbbbbbbbbbb", "ccccccccccc"].map(String::from).into());
        assert_eq!(
            top_channels(&conn, 100, 5).unwrap(),
            ["UCbbbbbbbbbbbbbbbbbbbbbb", "UCSJ4gkVC6NrvII8umztf0Ow"]
        );
    }
}
