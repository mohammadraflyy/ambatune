//! Cross-device sync of the library: export every record with its change time and tombstone, and
//! merge other devices' exports into the local DB. The app moves the exports to and from storage;
//! nothing here touches the network.
//!
//! Merge rules, per record: playlists and playlist entries are keyed by uuid and a delete always
//! wins (a deleted uuid never comes back); otherwise the newer `updated_at` wins. Likes and hidden
//! items are keyed by track/channel id and the newer change wins, so unlike and like again both
//! sync. Plays and listens are never edited: merging is a union by event uuid. Ties are broken by
//! comparing the values, so every device reaches the same state whatever order it merges in.

use rusqlite::{Connection, OptionalExtension, Result, params};
use shared::{
    HiddenKind, SyncEntry, SyncEvents, SyncHidden, SyncLibrary, SyncLike, SyncListen, SyncPlay,
    SyncPlaylist, Track,
};

use crate::ytdlp::{valid_channel_id, valid_video_id};

/// Tombstones older than this are dropped. A device offline for longer can bring a deleted item
/// back once; that is the price of not keeping every tombstone forever.
pub const TOMBSTONE_TTL_MS: i64 = 90 * 24 * 3600 * 1000;

// Rank digits in ASCII order, so SQLite's plain string comparison orders ranks.
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: usize = DIGITS.len();

fn digit(c: u8) -> usize {
    DIGITS.iter().position(|&d| d == c).unwrap_or(0)
}

/// A rank is a base-62 fraction (0.d1d2...) that never ends in the zero digit, so string order
/// and numeric order agree and there is always room between two ranks.
pub fn valid_rank(r: &str) -> bool {
    (1..=200).contains(&r.len()) && r.bytes().all(|c| DIGITS.contains(&c)) && !r.ends_with('0')
}

/// A rank strictly between `lo` and `hi`; `lo` = "" is the start, `hi` = None the end. Needs
/// `lo < hi`.
pub fn rank_between(lo: &str, hi: Option<&str>) -> String {
    debug_assert!(hi.is_none_or(|hi| lo < hi), "{lo:?} < {hi:?}");
    let (lo, mut hi) = (lo.as_bytes(), hi.map(str::as_bytes));
    let mut out = Vec::new();
    for i in 0.. {
        let l = lo.get(i).map_or(0, |&c| digit(c));
        let h = hi.map_or(BASE, |h| h.get(i).map_or(0, |&c| digit(c)));
        if h > l + 1 {
            out.push(DIGITS[(l + h) / 2]);
            break;
        }
        out.push(DIGITS[l]);
        if h == l + 1 {
            // Taking `l` here puts the result below `hi` whatever follows.
            hi = None;
        }
    }
    String::from_utf8(out).expect("ASCII digits")
}

/// Evenly spaced ranks for a list in order (old positions, re-ranking).
pub fn seq_rank(i: usize) -> String {
    let mut digits = [b'0'; 5];
    let mut n = i;
    for d in digits.iter_mut().rev() {
        *d = DIGITS[n % BASE];
        n /= BASE;
    }
    format!("{}V", String::from_utf8_lossy(&digits))
}

fn track(r: &rusqlite::Row, at: usize) -> Result<Track> {
    Ok(Track {
        id: r.get(at)?,
        title: r.get(at + 1)?,
        channel: r.get(at + 2)?,
        channel_id: r.get(at + 3)?,
        duration: r.get(at + 4)?,
    })
}

fn valid_track(t: &Track) -> bool {
    valid_video_id(&t.id) && valid_channel_id(&t.channel_id)
}

fn valid_uuid(u: &str) -> bool {
    (1..=64).contains(&u.len()) && u.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn kind_str(kind: HiddenKind) -> &'static str {
    match kind {
        HiddenKind::Track => "track",
        HiddenKind::Channel => "channel",
    }
}

/// Every record, tombstones included. Entries of deleted playlists are left out.
pub fn export(conn: &Connection) -> Result<SyncLibrary> {
    let playlists = conn
        .prepare("SELECT uuid, name, description, updated_at, deleted_at FROM playlists")?
        .query_map([], |r| {
            Ok(SyncPlaylist {
                uuid: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                updated_at: r.get(3)?,
                deleted_at: r.get(4)?,
            })
        })?
        .collect::<Result<_>>()?;
    let entries = conn
        .prepare(
            "SELECT e.uuid, p.uuid, e.rank, e.updated_at, e.deleted_at,
                    e.id, e.title, e.channel, e.channel_id, e.duration
             FROM playlist_tracks e JOIN playlists p ON p.id = e.playlist_id
             WHERE p.deleted_at IS NULL",
        )?
        .query_map([], |r| {
            Ok(SyncEntry {
                uuid: r.get(0)?,
                playlist: r.get(1)?,
                rank: r.get(2)?,
                updated_at: r.get(3)?,
                deleted_at: r.get(4)?,
                track: track(r, 5)?,
            })
        })?
        .collect::<Result<_>>()?;
    let likes = conn
        .prepare(
            "SELECT liked_at, updated_at, deleted_at, id, title, channel, channel_id, duration
             FROM likes",
        )?
        .query_map([], |r| {
            Ok(SyncLike {
                liked_at: r.get(0)?,
                updated_at: r.get(1)?,
                deleted_at: r.get(2)?,
                track: track(r, 3)?,
            })
        })?
        .collect::<Result<_>>()?;
    let hidden = conn
        .prepare("SELECT kind, id, label, hidden_at, updated_at, deleted_at FROM hidden")?
        .query_map([], |r| {
            let kind: String = r.get(0)?;
            Ok(SyncHidden {
                kind: if kind == "channel" {
                    HiddenKind::Channel
                } else {
                    HiddenKind::Track
                },
                id: r.get(1)?,
                label: r.get(2)?,
                hidden_at: r.get(3)?,
                updated_at: r.get(4)?,
                deleted_at: r.get(5)?,
            })
        })?
        .collect::<Result<_>>()?;
    Ok(SyncLibrary {
        playlists,
        entries,
        likes,
        hidden,
    })
}

/// Merges other devices' exports into the local DB in one transaction, then drops expired
/// tombstones. Safe to repeat with the same input. Returns whether anything visible changed.
pub fn apply(conn: &Connection, remotes: &[SyncLibrary], now_ms: i64) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let mut changed = false;
    // Playlists first: entries refer to them by uuid.
    for p in remotes.iter().flat_map(|r| &r.playlists) {
        changed |= merge_playlist(&tx, p)?;
    }
    for e in remotes.iter().flat_map(|r| &r.entries) {
        changed |= merge_entry(&tx, e)?;
    }
    for l in remotes.iter().flat_map(|r| &r.likes) {
        changed |= merge_like(&tx, l)?;
    }
    for h in remotes.iter().flat_map(|r| &r.hidden) {
        changed |= merge_hidden(&tx, h)?;
    }
    compact(&tx, now_ms)?;
    tx.commit()?;
    Ok(changed)
}

fn merge_playlist(tx: &Connection, p: &SyncPlaylist) -> Result<bool> {
    let name = p.name.trim();
    let description = p.description.as_deref().filter(|d| !d.is_empty());
    if !valid_uuid(&p.uuid)
        || name.is_empty()
        || name.chars().count() > 300
        || description.is_some_and(|d| d.chars().count() > 300)
    {
        return Ok(false);
    }
    let local = tx
        .query_row(
            "SELECT id, name, description, updated_at, deleted_at IS NOT NULL FROM playlists
             WHERE uuid = ?1",
            [&p.uuid],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((id, l_name, l_desc, l_at, l_deleted)) = local else {
        tx.execute(
            "INSERT INTO playlists (uuid, name, description, updated_at, deleted_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![p.uuid, name, description, p.updated_at, p.deleted_at],
        )?;
        return Ok(p.deleted_at.is_none());
    };
    if l_deleted {
        return Ok(false);
    }
    if let Some(at) = p.deleted_at {
        tx.execute(
            "UPDATE playlists SET deleted_at = ?2, updated_at = MAX(updated_at, ?2), cover = NULL
             WHERE id = ?1",
            params![id, at],
        )?;
        tx.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", [id])?;
        return Ok(true);
    }
    if (p.updated_at, name, description) > (l_at, l_name.as_str(), l_desc.as_deref()) {
        tx.execute(
            "UPDATE playlists SET name = ?2, description = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, name, description, p.updated_at],
        )?;
        return Ok(true);
    }
    Ok(false)
}

fn merge_entry(tx: &Connection, e: &SyncEntry) -> Result<bool> {
    if !valid_uuid(&e.uuid) || !valid_rank(&e.rank) || !valid_track(&e.track) {
        return Ok(false);
    }
    let playlist = tx
        .query_row(
            "SELECT id FROM playlists WHERE uuid = ?1 AND deleted_at IS NULL",
            [&e.playlist],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
    let Some(playlist) = playlist else {
        return Ok(false);
    };
    let local = tx
        .query_row(
            "SELECT rowid, rank, updated_at, deleted_at IS NOT NULL FROM playlist_tracks
             WHERE uuid = ?1",
            [&e.uuid],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((rowid, l_rank, l_at, l_deleted)) = local else {
        let t = &e.track;
        tx.execute(
            "INSERT INTO playlist_tracks
             (playlist_id, position, id, title, channel, channel_id, duration,
              uuid, rank, updated_at, deleted_at)
             VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                playlist,
                t.id,
                t.title,
                t.channel,
                t.channel_id,
                t.duration,
                e.uuid,
                e.rank,
                e.updated_at,
                e.deleted_at
            ],
        )?;
        return Ok(e.deleted_at.is_none());
    };
    if l_deleted {
        return Ok(false);
    }
    if let Some(at) = e.deleted_at {
        tx.execute(
            "UPDATE playlist_tracks SET deleted_at = ?2, updated_at = MAX(updated_at, ?2)
             WHERE rowid = ?1",
            params![rowid, at],
        )?;
        return Ok(true);
    }
    if (e.updated_at, e.rank.as_str()) > (l_at, l_rank.as_str()) {
        tx.execute(
            "UPDATE playlist_tracks SET rank = ?2, updated_at = ?3 WHERE rowid = ?1",
            params![rowid, e.rank, e.updated_at],
        )?;
        return Ok(true);
    }
    Ok(false)
}

fn merge_like(tx: &Connection, l: &SyncLike) -> Result<bool> {
    if !valid_track(&l.track) {
        return Ok(false);
    }
    let local = tx
        .query_row(
            "SELECT updated_at, deleted_at IS NOT NULL FROM likes WHERE id = ?1",
            [&l.track.id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)),
        )
        .optional()?;
    // On a tie the unlike wins.
    if local.is_some_and(|local| (l.updated_at, l.deleted_at.is_some()) <= local) {
        return Ok(false);
    }
    let t = &l.track;
    tx.execute(
        "INSERT OR REPLACE INTO likes
         (id, title, channel, channel_id, duration, liked_at, updated_at, deleted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            t.id,
            t.title,
            t.channel,
            t.channel_id,
            t.duration,
            l.liked_at,
            l.updated_at,
            l.deleted_at
        ],
    )?;
    Ok(local.map_or(l.deleted_at.is_none(), |(_, deleted)| {
        deleted != l.deleted_at.is_some()
    }))
}

fn merge_hidden(tx: &Connection, h: &SyncHidden) -> Result<bool> {
    let valid_id = match h.kind {
        HiddenKind::Track => valid_video_id(&h.id),
        HiddenKind::Channel => valid_channel_id(&h.id),
    };
    if !valid_id || h.label.chars().count() > 300 {
        return Ok(false);
    }
    let kind = kind_str(h.kind);
    let local = tx
        .query_row(
            "SELECT updated_at, deleted_at IS NOT NULL FROM hidden WHERE kind = ?1 AND id = ?2",
            params![kind, h.id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)),
        )
        .optional()?;
    if local.is_some_and(|local| (h.updated_at, h.deleted_at.is_some()) <= local) {
        return Ok(false);
    }
    tx.execute(
        "INSERT OR REPLACE INTO hidden (kind, id, label, hidden_at, updated_at, deleted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![kind, h.id, h.label, h.hidden_at, h.updated_at, h.deleted_at],
    )?;
    Ok(true)
}

fn compact(tx: &Connection, now_ms: i64) -> Result<()> {
    let horizon = now_ms - TOMBSTONE_TTL_MS;
    tx.execute_batch(&format!(
        "DELETE FROM playlist_tracks WHERE deleted_at < {horizon};
         DELETE FROM playlists WHERE deleted_at < {horizon};
         DELETE FROM likes WHERE deleted_at < {horizon};
         DELETE FROM hidden WHERE deleted_at < {horizon};"
    ))
}

/// Plays and listens recorded on this device since `since` (unix seconds).
pub fn own_events(conn: &Connection, since: i64) -> Result<SyncEvents> {
    let plays = conn
        .prepare(
            "SELECT event_uuid, played_at, id, title, channel, channel_id, duration FROM plays
             WHERE origin IS NULL AND played_at >= ?1 ORDER BY played_at, rowid",
        )?
        .query_map([since], |r| {
            Ok(SyncPlay {
                uuid: r.get(0)?,
                played_at: r.get(1)?,
                track: track(r, 2)?,
            })
        })?
        .collect::<Result<_>>()?;
    let listens = conn
        .prepare(
            "SELECT event_uuid, started_at, seconds, id, title, channel, channel_id, duration
             FROM listens WHERE origin IS NULL AND started_at >= ?1 ORDER BY started_at, rowid",
        )?
        .query_map([since], |r| {
            Ok(SyncListen {
                uuid: r.get(0)?,
                started_at: r.get(1)?,
                seconds: r.get(2)?,
                track: track(r, 3)?,
            })
        })?
        .collect::<Result<_>>()?;
    Ok(SyncEvents { plays, listens })
}

/// Adds another device's plays and listens; ones already here are skipped. Returns how many were
/// new.
pub fn add_events(conn: &Connection, origin: &str, ev: &SyncEvents) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let mut added = 0;
    {
        let mut play = tx.prepare(
            "INSERT OR IGNORE INTO plays
             (id, title, channel, channel_id, duration, played_at, event_uuid, origin)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for p in ev
            .plays
            .iter()
            .filter(|p| valid_uuid(&p.uuid) && valid_track(&p.track))
        {
            let t = &p.track;
            added += play.execute(params![
                t.id,
                t.title,
                t.channel,
                t.channel_id,
                t.duration,
                p.played_at,
                p.uuid,
                origin
            ])?;
        }
        let mut listen = tx.prepare(
            "INSERT OR IGNORE INTO listens
             (id, title, channel, channel_id, duration, started_at, seconds, event_uuid, origin)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        let heard =
            |l: &SyncListen| l.seconds > 0.0 && l.seconds <= f64::from(l.track.duration) + 30.0;
        for l in ev
            .listens
            .iter()
            .filter(|l| valid_uuid(&l.uuid) && valid_track(&l.track) && heard(l))
        {
            let t = &l.track;
            added += listen.execute(params![
                t.id,
                t.title,
                t.channel,
                t.channel_id,
                t.duration,
                l.started_at,
                l.seconds,
                l.uuid,
                origin
            ])?;
        }
    }
    tx.commit()?;
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn t(id: &str) -> Track {
        Track {
            id: id.repeat(11)[..11].to_string(),
            title: format!("song {id}"),
            channel: "c".into(),
            channel_id: "UCSJ4gkVC6NrvII8umztf0Ow".into(),
            duration: 200,
        }
    }

    fn ids(conn: &Connection, p: i64) -> Vec<String> {
        db::playlist_tracks(conn, p)
            .unwrap()
            .unwrap()
            .into_iter()
            .map(|t| t.id[..1].to_string())
            .collect()
    }

    /// Two devices that sync with each other until neither changes.
    fn sync(a: &Connection, b: &Connection) {
        for _ in 0..2 {
            let (ea, eb) = (export(a).unwrap(), export(b).unwrap());
            apply(a, &[eb], db::now_ms()).unwrap();
            apply(b, &[ea], db::now_ms()).unwrap();
        }
        assert_eq!(state(a), state(b), "devices converge");
    }

    /// A device's visible library, independent of local ids.
    fn state(c: &Connection) -> Vec<String> {
        let mut out = Vec::new();
        for p in db::list_playlists(c).unwrap() {
            out.push(format!(
                "{} {:?}: {}",
                p.name,
                p.description,
                ids(c, p.id).join("")
            ));
        }
        out.sort();
        out.push(format!("likes {:?}", db::like_ids(c).unwrap()));
        out.push(format!("hidden {:?}", db::list_hidden(c).unwrap()));
        out
    }

    /// Device B starting from a copy of A's library.
    fn pair() -> (Connection, Connection, i64, i64) {
        let a = db::open(":memory:").unwrap();
        let b = db::open(":memory:").unwrap();
        let p = db::create_playlist(&a, "mix", None).unwrap();
        db::add_tracks(&a, p.id, &[t("a"), t("b"), t("c")]).unwrap();
        apply(&b, &[export(&a).unwrap()], db::now_ms()).unwrap();
        let pb = db::list_playlists(&b).unwrap()[0].id;
        (a, b, p.id, pb)
    }

    fn tick() {
        std::thread::sleep(std::time::Duration::from_millis(3));
    }

    #[test]
    fn ranks_sort_between_their_bounds() {
        let mut ranks = vec![rank_between("", None)];
        for _ in 0..200 {
            let r = rank_between("", Some(&ranks[0]));
            assert!(r < ranks[0] && valid_rank(&r));
            ranks.insert(0, r);
        }
        let mut lo = seq_rank(3);
        let hi = seq_rank(4);
        for _ in 0..200 {
            lo = rank_between(&lo, Some(&hi));
            assert!(seq_rank(3) < lo && lo < hi && valid_rank(&lo), "{lo}");
        }
        assert!(lo.len() < 60, "ranks grow slowly: {}", lo.len());
        assert!((0..2000).map(seq_rank).collect::<Vec<_>>().is_sorted());
        assert!(!valid_rank("ab0") && !valid_rank("") && !valid_rank("a-b"));
    }

    #[test]
    fn copy_matches_the_original() {
        let (a, b, _, pb) = pair();
        assert_eq!(ids(&b, pb), ["a", "b", "c"]);
        assert_eq!(state(&a), state(&b));
        assert!(
            !apply(&b, &[export(&a).unwrap()], db::now_ms()).unwrap(),
            "idempotent"
        );
    }

    #[test]
    fn concurrent_adds_on_two_devices_both_survive() {
        let (a, b, pa, pb) = pair();
        db::add_track(&a, pa, &t("x")).unwrap();
        db::add_track(&b, pb, &t("y")).unwrap();
        sync(&a, &b);
        let got = ids(&a, pa);
        assert_eq!(got.len(), 5);
        assert!(got.contains(&"x".into()) && got.contains(&"y".into()));
        assert_eq!(&got[..3], ["a", "b", "c"]);
    }

    #[test]
    fn delete_beats_a_stale_edit() {
        let (a, b, pa, pb) = pair();
        db::update_playlist(&b, pb, "renamed", None).unwrap();
        db::add_track(&b, pb, &t("y")).unwrap();
        tick();
        db::delete_playlist(&a, pa).unwrap();
        sync(&a, &b);
        assert!(db::list_playlists(&a).unwrap().is_empty());
        // Even an edit made after the delete does not bring the playlist back.
        let (a, b, pa, pb) = pair();
        db::delete_playlist(&a, pa).unwrap();
        tick();
        db::update_playlist(&b, pb, "later", None).unwrap();
        sync(&a, &b);
        assert!(db::list_playlists(&b).unwrap().is_empty());
        // A removed entry stays removed while another device reorders it.
        let (a, b, pa, pb) = pair();
        db::remove_track(&a, pa, 0).unwrap();
        tick();
        db::move_track(&b, pb, 0, 2).unwrap();
        sync(&a, &b);
        assert_eq!(ids(&a, pa), ["b", "c"]);
    }

    #[test]
    fn rename_last_writer_wins() {
        let (a, b, pa, pb) = pair();
        db::update_playlist(&a, pa, "first", Some("old")).unwrap();
        tick();
        db::update_playlist(&b, pb, "second", Some("new")).unwrap();
        sync(&a, &b);
        let p = &db::list_playlists(&a).unwrap()[0];
        assert_eq!(
            (p.name.as_str(), p.description.as_deref()),
            ("second", Some("new"))
        );
    }

    #[test]
    fn reorders_merge_deterministically() {
        let (a, b, pa, pb) = pair();
        db::add_tracks(&a, pa, &[t("d"), t("e")]).unwrap();
        sync(&a, &b);
        db::move_track(&a, pa, 0, 4).unwrap(); // a to the end
        db::move_track(&b, pb, 4, 0).unwrap(); // e to the front
        sync(&a, &b);
        assert_eq!(ids(&a, pa), ["e", "b", "c", "d", "a"]);
        // The same entry moved on both: the later move wins.
        db::move_track(&a, pa, 1, 3).unwrap();
        tick();
        db::move_track(&b, pb, 1, 0).unwrap();
        sync(&a, &b);
        assert_eq!(ids(&b, pb), ["b", "e", "c", "d", "a"]);
    }

    #[test]
    fn equal_ranks_from_two_devices_still_reorder() {
        let (a, b, pa, pb) = pair();
        db::add_track(&a, pa, &t("x")).unwrap();
        db::add_track(&b, pb, &t("y")).unwrap();
        sync(&a, &b);
        // x and y share a rank; moving c between them re-ranks the list.
        let order = ids(&a, pa);
        db::move_track(&a, pa, 2, 3).unwrap();
        let mut want = order.clone();
        let c = want.remove(2);
        want.insert(3, c);
        assert_eq!(ids(&a, pa), want);
        sync(&a, &b);
        assert_eq!(ids(&b, pb), want);
    }

    #[test]
    fn like_and_unlike_last_writer_wins() {
        let (a, b, _, _) = pair();
        db::like(&a, &t("x"), 1).unwrap();
        sync(&a, &b);
        db::unlike(&b, &t("x").id).unwrap();
        sync(&a, &b);
        assert!(db::like_ids(&a).unwrap().is_empty());
        tick();
        db::like(&a, &t("x"), 2).unwrap();
        sync(&a, &b);
        assert_eq!(db::like_ids(&b).unwrap(), [t("x").id]);
        // Liked on one, unliked later on the other while offline.
        db::like(&a, &t("y"), 3).unwrap();
        tick();
        db::like(&b, &t("y"), 3).unwrap();
        tick();
        db::unlike(&b, &t("y").id).unwrap();
        sync(&a, &b);
        assert_eq!(db::like_ids(&a).unwrap(), [t("x").id]);

        db::hide(&a, HiddenKind::Track, &t("z").id, "Z", 1).unwrap();
        sync(&a, &b);
        assert!(db::hidden(&b).unwrap().hides(&t("z")));
        db::unhide(&b, HiddenKind::Track, &t("z").id).unwrap();
        sync(&a, &b);
        assert!(!db::hidden(&a).unwrap().hides(&t("z")));
    }

    #[test]
    fn events_merge_as_a_union() {
        let a = db::open(":memory:").unwrap();
        let b = db::open(":memory:").unwrap();
        db::record_play(&a, &t("a"), 100).unwrap();
        db::record_listen(&a, &t("a"), 100, 50.0).unwrap();
        db::record_play(&b, &t("b"), 200).unwrap();
        let ea = own_events(&a, 0).unwrap();
        assert_eq!(add_events(&b, "dev-a", &ea).unwrap(), 2);
        assert_eq!(
            add_events(&b, "dev-a", &ea).unwrap(),
            0,
            "duplicates skipped"
        );
        // Only b's own play goes back out, so a never gets its own events twice.
        let eb = own_events(&b, 0).unwrap();
        assert_eq!(eb.plays.len(), 1);
        assert!(eb.listens.is_empty());
        assert_eq!(add_events(&a, "dev-b", &eb).unwrap(), 1);
        let n = |c: &Connection, table: &str| -> i64 {
            c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!((n(&a, "plays"), n(&b, "plays")), (2, 2));
        assert_eq!((n(&a, "listens"), n(&b, "listens")), (1, 1));
        // A synced older play does not count as the latest one.
        db::record_play(&a, &t("c"), 150).unwrap();
        let recent: Vec<_> = db::recent_plays(&a, 5)
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(recent, [t("b").id, t("c").id, t("a").id]);
        assert_eq!(own_events(&a, 120).unwrap().plays.len(), 1);
    }

    #[test]
    fn invalid_remote_records_are_skipped() {
        let a = db::open(":memory:").unwrap();
        let mut bad = t("a");
        bad.id = "../../etc".into();
        let lib = SyncLibrary {
            playlists: vec![SyncPlaylist {
                uuid: "p1".into(),
                name: " ".into(),
                description: None,
                updated_at: 1,
                deleted_at: None,
            }],
            likes: vec![SyncLike {
                track: bad,
                liked_at: 1,
                updated_at: 1,
                deleted_at: None,
            }],
            ..Default::default()
        };
        assert!(!apply(&a, &[lib], db::now_ms()).unwrap());
        assert_eq!(export(&a).unwrap(), SyncLibrary::default());
    }

    #[test]
    fn tombstones_are_dropped_after_90_days() {
        let (a, b, pa, _) = pair();
        db::remove_track(&a, pa, 0).unwrap();
        db::like(&a, &t("x"), 1).unwrap();
        db::unlike(&a, &t("x").id).unwrap();
        let later = db::now_ms() + TOMBSTONE_TTL_MS - 60_000;
        apply(&a, &[], later).unwrap();
        let lib = export(&a).unwrap();
        assert_eq!(
            (lib.entries.len(), lib.likes.len()),
            (3, 1),
            "kept within 90 days"
        );
        db::delete_playlist(&a, pa).unwrap();
        apply(&a, &[], db::now_ms() + TOMBSTONE_TTL_MS + 60_000).unwrap();
        assert_eq!(export(&a).unwrap(), SyncLibrary::default());
        let left: i64 = a
            .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
        // The known limit: a device that missed the delete for 90 days keeps its copy.
        apply(&b, &[export(&a).unwrap()], db::now_ms()).unwrap();
        assert_eq!(db::list_playlists(&b).unwrap().len(), 1);
    }
}
