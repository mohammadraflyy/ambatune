use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, Result, params};
use shared::{Playlist, Track};

pub fn open(path: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;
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
         );",
    )?;
    Ok(conn)
}

pub fn list_playlists(conn: &Connection) -> Result<Vec<Playlist>> {
    let mut stmt = conn.prepare("SELECT id, name FROM playlists ORDER BY id")?;
    stmt.query_map([], |r| {
        Ok(Playlist {
            id: r.get(0)?,
            name: r.get(1)?,
        })
    })?
    .collect()
}

pub fn create_playlist(conn: &Connection, name: &str) -> Result<Playlist> {
    conn.execute("INSERT INTO playlists (name) VALUES (?1)", [name])?;
    Ok(Playlist {
        id: conn.last_insert_rowid(),
        name: name.to_string(),
    })
}

/// Returns false if the playlist does not exist.
pub fn rename_playlist(conn: &Connection, id: i64, name: &str) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE playlists SET name = ?1 WHERE id = ?2",
        params![name, id],
    )? > 0)
}

/// Returns false if the playlist does not exist.
pub fn delete_playlist(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM playlists WHERE id = ?1", [id])? > 0)
}

fn playlist_exists(conn: &Connection, id: i64) -> Result<bool> {
    conn.query_row("SELECT 1 FROM playlists WHERE id = ?1", [id], |_| Ok(()))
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
         WHERE playlist_id = ?1 ORDER BY position",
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
    conn.execute(
        "INSERT INTO playlist_tracks (playlist_id, position, id, title, channel, channel_id, duration)
         SELECT ?1, COUNT(*), ?2, ?3, ?4, ?5, ?6 FROM playlist_tracks WHERE playlist_id = ?1",
        params![id, t.id, t.title, t.channel, t.channel_id, t.duration],
    )?;
    Ok(true)
}

/// Removes the entry at `position` and shifts later entries down. Returns false if no such entry.
pub fn remove_track(conn: &Connection, id: i64, position: i64) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let removed = tx.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND position = ?2",
        params![id, position],
    )?;
    if removed == 0 {
        return Ok(false);
    }
    tx.execute(
        "UPDATE playlist_tracks SET position = position - 1 WHERE playlist_id = ?1 AND position > ?2",
        params![id, position],
    )?;
    tx.commit()?;
    Ok(true)
}

pub fn record_play(conn: &Connection, t: &Track, played_at: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO plays (id, title, channel, channel_id, duration, played_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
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
        "INSERT INTO listens (id, title, channel, channel_id, duration, started_at, seconds)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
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
    // SQLite takes the bare columns from the row holding MAX(rowid), i.e. the latest play.
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration, MAX(rowid) AS last FROM plays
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
        let p = create_playlist(&conn, "mix").unwrap();
        assert!(rename_playlist(&conn, p.id, "chill").unwrap());
        assert_eq!(
            list_playlists(&conn).unwrap(),
            vec![Playlist {
                id: p.id,
                name: "chill".into()
            }]
        );
        assert!(!rename_playlist(&conn, p.id + 1, "x").unwrap());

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
        let positions: Vec<i64> = conn
            .prepare(
                "SELECT position FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position",
            )
            .unwrap()
            .query_map([p.id], |r| r.get(0))
            .unwrap()
            .collect::<Result<_>>()
            .unwrap();
        assert_eq!(positions, [0, 1]);

        assert!(delete_playlist(&conn, p.id).unwrap());
        assert_eq!(playlist_tracks(&conn, p.id).unwrap(), None);
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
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
