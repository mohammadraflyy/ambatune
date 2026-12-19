use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, TimeZone, Timelike};
use rusqlite::{Connection, Result, params};
use shared::{ArtistStat, DayStat, Stats, StatsRange, Track, TrackStat};

/// Listens shorter than this are skips: they add time but not plays or streak days.
const PLAY_SECS: f64 = 30.0;

/// Rows are pre-summed per 15 minutes in SQL; every real UTC offset is a multiple of
/// 15 minutes, so a bucket never straddles a local hour or day.
const BUCKET: i64 = 900;

pub fn stats<Tz: TimeZone>(
    conn: &Connection,
    range: StatsRange,
    now: DateTime<Tz>,
) -> Result<Stats> {
    let tz = now.timezone();
    let today = now.date_naive();
    let local = |t: i64| tz.timestamp_opt(t, 0).earliest().map(|d| d.naive_local());
    let first_listen_at: Option<i64> =
        conn.query_row("SELECT MIN(started_at) FROM listens", [], |r| r.get(0))?;

    let month_start = |d: NaiveDate| d.with_day(1).expect("day 1 exists");
    let start_date = match range {
        StatsRange::Day => today,
        StatsRange::Week => today - Days::new(6),
        StatsRange::Month => today - Days::new(29),
        StatsRange::Year => month_start(today) - Months::new(11),
        StatsRange::All => month_start(
            first_listen_at
                .and_then(local)
                .map_or(today, |d| d.date().min(today)),
        ),
    };
    let midnight = start_date.and_hms_opt(0, 0, 0).expect("midnight exists");
    // A DST gap at midnight has no local instant; UTC midnight is close enough.
    let since = tz
        .from_local_datetime(&midnight)
        .earliest()
        .map_or(midnight.and_utc().timestamp(), |d| d.timestamp());

    let (total_seconds, tracks_played, distinct_tracks, distinct_artists) = conn.query_row(
        "SELECT COALESCE(SUM(seconds), 0), COALESCE(SUM(seconds >= ?2), 0),
                COUNT(DISTINCT id), COUNT(DISTINCT channel_id)
         FROM listens WHERE started_at >= ?1",
        params![since, PLAY_SECS],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;

    // Bare columns come from the row holding MAX(rowid), i.e. the latest listen.
    let mut stmt = conn.prepare(
        "SELECT id, title, channel, channel_id, duration, SUM(seconds) AS s,
                SUM(seconds >= ?2), MAX(rowid) AS last
         FROM listens WHERE started_at >= ?1
         GROUP BY id ORDER BY s DESC, last DESC LIMIT 10",
    )?;
    let top_tracks = stmt
        .query_map(params![since, PLAY_SECS], |r| {
            Ok(TrackStat {
                track: Track {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    channel: r.get(2)?,
                    channel_id: r.get(3)?,
                    duration: r.get(4)?,
                },
                seconds: r.get(5)?,
                plays: r.get(6)?,
            })
        })?
        .collect::<Result<_>>()?;

    let mut stmt = conn.prepare(
        "SELECT channel, channel_id, SUM(seconds) AS s, SUM(seconds >= ?2), MAX(rowid) AS last
         FROM listens WHERE started_at >= ?1
         GROUP BY channel_id ORDER BY s DESC, last DESC LIMIT 10",
    )?;
    let top_artists = stmt
        .query_map(params![since, PLAY_SECS], |r| {
            Ok(ArtistStat {
                name: r.get(0)?,
                channel_id: r.get(1)?,
                seconds: r.get(2)?,
                plays: r.get(3)?,
            })
        })?
        .collect::<Result<_>>()?;

    let monthly = matches!(range, StatsRange::Year | StatsRange::All);
    let key = |d: NaiveDate| {
        if monthly {
            d.format("%Y-%m").to_string()
        } else {
            d.format("%Y-%m-%d").to_string()
        }
    };
    let mut per_key: HashMap<String, f64> = HashMap::new();
    let mut by_hour = vec![0.0; 24];
    let mut stmt = conn.prepare(
        "SELECT started_at / ?2 * ?2 AS b, SUM(seconds) FROM listens
         WHERE started_at >= ?1 GROUP BY b",
    )?;
    let buckets = stmt.query_map(params![since, BUCKET], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
    })?;
    for b in buckets {
        let (t, secs) = b?;
        if let Some(at) = local(t) {
            *per_key.entry(key(at.date())).or_default() += secs;
            by_hour[at.hour() as usize] += secs;
        }
    }
    let mut by_day = Vec::new();
    let mut d = start_date;
    while d <= today {
        let k = key(d);
        by_day.push(DayStat {
            seconds: per_key.get(&k).copied().unwrap_or(0.0),
            date: k,
        });
        d = if monthly {
            d + Months::new(1)
        } else {
            d + Days::new(1)
        };
    }

    let mut stmt =
        conn.prepare("SELECT DISTINCT started_at / ?1 FROM listens WHERE seconds >= ?2")?;
    let days: BTreeSet<NaiveDate> = stmt
        .query_map(params![BUCKET, PLAY_SECS], |r| r.get::<_, i64>(0))?
        .filter_map(|b| b.map(|b| local(b * BUCKET).map(|at| at.date())).transpose())
        .collect::<Result<_>>()?;
    let (streak_days, longest_streak_days) = streaks(&days, today);

    Ok(Stats {
        range,
        total_seconds,
        tracks_played,
        distinct_tracks,
        distinct_artists,
        top_tracks,
        top_artists,
        by_day,
        by_hour,
        streak_days,
        longest_streak_days,
        first_listen_at,
    })
}

/// (current, longest). The current streak survives until today ends without a listen.
fn streaks(days: &BTreeSet<NaiveDate>, today: NaiveDate) -> (u32, u32) {
    let mut longest = 0;
    let mut run = 0;
    let mut prev: Option<NaiveDate> = None;
    for &d in days {
        run = if prev.is_some_and(|p| p + Days::new(1) == d) {
            run + 1
        } else {
            1
        };
        longest = longest.max(run);
        prev = Some(d);
    }
    let mut d = if days.contains(&today) {
        today
    } else {
        today - Days::new(1)
    };
    let mut current = 0;
    while days.contains(&d) {
        current += 1;
        d = d - Days::new(1);
    }
    (current, longest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use chrono::{FixedOffset, Utc};

    fn track(id: &str, channel_id: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("t {id}"),
            channel: format!("c {channel_id}"),
            channel_id: channel_id.into(),
            duration: 200,
        }
    }

    const A: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "UCbbbbbbbbbbbbbbbbbbbbbb";
    const DAY: i64 = 86400;

    /// 2026-12-20 15:00 UTC.
    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 20, 15, 0, 0).unwrap()
    }

    #[test]
    fn totals_tops_and_zero_filled_days() {
        let conn = db::open(":memory:").unwrap();
        let t = now().timestamp();
        let listens = [
            ("aaaaaaaaaaa", A, t - 3600, 100.0),
            ("aaaaaaaaaaa", A, t - DAY, 100.0),
            ("bbbbbbbbbbb", B, t - 2 * DAY, 150.0),
            ("ccccccccccc", A, t - 2 * DAY, 10.0),   // a skip
            ("ddddddddddd", B, t - 10 * DAY, 500.0), // outside the week
        ];
        for (id, ch, at, secs) in listens {
            db::record_listen(&conn, &track(id, ch), at, secs).unwrap();
        }
        let s = stats(&conn, StatsRange::Week, now()).unwrap();
        assert_eq!(s.total_seconds, 360.0);
        assert_eq!(s.tracks_played, 3);
        assert_eq!((s.distinct_tracks, s.distinct_artists), (3, 2));
        let ids: Vec<_> = s.top_tracks.iter().map(|t| t.track.id.as_str()).collect();
        assert_eq!(ids, ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"]);
        assert_eq!((s.top_tracks[0].seconds, s.top_tracks[0].plays), (200.0, 2));
        assert_eq!(s.top_tracks[2].plays, 0);
        let artists: Vec<_> = s
            .top_artists
            .iter()
            .map(|a| (a.channel_id.as_str(), a.seconds))
            .collect();
        assert_eq!(artists, [(A, 210.0), (B, 150.0)]);
        let days: Vec<_> = s
            .by_day
            .iter()
            .map(|d| (d.date.as_str(), d.seconds))
            .collect();
        assert_eq!(
            days,
            [
                ("2026-12-14", 0.0),
                ("2026-12-15", 0.0),
                ("2026-12-16", 0.0),
                ("2026-12-17", 0.0),
                ("2026-12-18", 160.0),
                ("2026-12-19", 100.0),
                ("2026-12-20", 100.0),
            ]
        );
        assert_eq!(s.by_hour.len(), 24);
        assert_eq!((s.by_hour[14], s.by_hour[15]), (100.0, 260.0));
        assert_eq!(s.first_listen_at, Some(t - 10 * DAY));

        let all = stats(&conn, StatsRange::All, now()).unwrap();
        assert_eq!(all.total_seconds, 860.0);
        assert_eq!(all.by_day.len(), 1);
        assert_eq!(all.by_day[0].date, "2026-12");
        let year = stats(&conn, StatsRange::Year, now()).unwrap();
        assert_eq!(year.by_day.len(), 12);
        assert_eq!(year.by_day[0].date, "2026-01");
    }

    #[test]
    fn days_follow_the_local_timezone() {
        let conn = db::open(":memory:").unwrap();
        // 2026-12-19 23:30 UTC is 2026-12-20 05:00 at +05:30.
        let at = Utc
            .with_ymd_and_hms(2026, 12, 19, 23, 30, 0)
            .unwrap()
            .timestamp();
        db::record_listen(&conn, &track("aaaaaaaaaaa", A), at, 60.0).unwrap();
        let ist = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let s = stats(&conn, StatsRange::Day, now().with_timezone(&ist)).unwrap();
        assert_eq!(s.by_day.len(), 1);
        assert_eq!(
            (s.by_day[0].date.as_str(), s.by_day[0].seconds),
            ("2026-12-20", 60.0)
        );
        assert_eq!(s.by_hour[5], 60.0);
        assert_eq!(s.streak_days, 1);
    }

    #[test]
    fn empty_db() {
        let conn = db::open(":memory:").unwrap();
        let s = stats(&conn, StatsRange::Month, now()).unwrap();
        assert_eq!((s.total_seconds, s.tracks_played), (0.0, 0));
        assert_eq!(s.by_day.len(), 30);
        assert!(s.by_day.iter().all(|d| d.seconds == 0.0));
        assert_eq!(
            (s.streak_days, s.longest_streak_days, s.first_listen_at),
            (0, 0, None)
        );
    }

    #[test]
    fn streaks_around_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let ago = |n: u64| today - Days::new(n);
        let set = |ns: &[u64]| ns.iter().map(|&n| ago(n)).collect::<BTreeSet<_>>();
        assert_eq!(streaks(&set(&[0, 1, 2, 5, 6, 7, 8]), today), (3, 4));
        // Today not listened yet: the streak through yesterday still counts.
        assert_eq!(streaks(&set(&[1, 2]), today), (2, 2));
        // A missed day breaks it.
        assert_eq!(streaks(&set(&[2, 3]), today), (0, 2));
        assert_eq!(streaks(&set(&[]), today), (0, 0));
    }

    #[test]
    fn skips_do_not_count_toward_streaks() {
        let conn = db::open(":memory:").unwrap();
        let t = now().timestamp();
        db::record_listen(&conn, &track("aaaaaaaaaaa", A), t - 60, 29.0).unwrap();
        db::record_listen(&conn, &track("aaaaaaaaaaa", A), t - DAY, 30.0).unwrap();
        let s = stats(&conn, StatsRange::Week, now()).unwrap();
        assert_eq!((s.streak_days, s.longest_streak_days), (1, 1));
    }
}
