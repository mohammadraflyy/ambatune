//! The user's taste from what they did with songs: finished, skipped, liked, kept in a playlist.
//! Built on demand from the listens, likes and playlists already stored (and synced between
//! devices), so there is no separate profile to drift from the history.

use std::collections::HashMap;

use rusqlite::{Connection, Result};
use shared::Track;

use crate::db;

/// Weight of each signal.
pub struct Signals {
    pub complete: f32,
    pub early_skip: f32,
    pub late_skip: f32,
    pub like: f32,
    pub playlist: f32,
}

pub const SIGNALS: Signals =
    Signals { complete: 1.0, early_skip: -2.0, late_skip: -0.5, like: 3.0, playlist: 2.0 };

/// A listen of at least this share of the song finished it.
const COMPLETE: f64 = 0.8;
/// A listen shorter than this, and under half the song, is an early skip; any other unfinished
/// listen a late one.
const EARLY_SECS: f64 = 30.0;
/// A song skipped early twice and never finished or kept stays out of recommendations, and so
/// does an artist skipped early three times over.
const TRACK_OUT: f32 = -4.0;
const ARTIST_OUT: f32 = -6.0;

#[derive(Default)]
pub struct Taste {
    /// Summed signals per channel id.
    artists: HashMap<String, f32>,
    /// Summed signals per video id, with the song.
    tracks: HashMap<String, (f32, Track)>,
}

impl Taste {
    /// Listens since `since` (unix secs), with all current likes and playlist songs.
    pub fn load(conn: &Connection, since: i64) -> Result<Self> {
        Ok(Self::new(
            &db::listens_since(conn, since)?,
            &db::likes(conn)?,
            &db::listed_tracks(conn)?,
        ))
    }

    pub fn new(listens: &[(Track, f64)], liked: &[Track], listed: &[Track]) -> Self {
        let mut taste = Taste::default();
        for (t, secs) in listens {
            if t.duration == 0 {
                continue;
            }
            let share = secs / f64::from(t.duration);
            let signal = if share >= COMPLETE {
                SIGNALS.complete
            } else if *secs < EARLY_SECS && share < 0.5 {
                SIGNALS.early_skip
            } else {
                SIGNALS.late_skip
            };
            taste.add(t, signal);
        }
        for t in liked {
            taste.add(t, SIGNALS.like);
        }
        for t in listed {
            taste.add(t, SIGNALS.playlist);
        }
        taste
    }

    fn add(&mut self, t: &Track, signal: f32) {
        *self.artists.entry(t.channel_id.clone()).or_default() += signal;
        self.tracks.entry(t.id.clone()).or_insert_with(|| (0.0, t.clone())).0 += signal;
    }

    fn track(&self, id: &str) -> f32 {
        self.tracks.get(id).map_or(0.0, |(s, _)| *s)
    }

    fn artist(&self, channel_id: &str) -> f32 {
        self.artists.get(channel_id).copied().unwrap_or(0.0)
    }

    /// From 0 to 1; 0.5 for a song and artist the user never reacted to.
    pub fn preference(&self, t: &Track) -> f32 {
        let x = self.artist(&t.channel_id) / 4.0 + self.track(&t.id) / 2.0;
        1.0 / (1.0 + (-x).exp())
    }

    pub fn rejects(&self, t: &Track) -> bool {
        self.track(&t.id) <= TRACK_OUT || self.artist(&t.channel_id) <= ARTIST_OUT
    }

    /// Up to `n` songs the user reacted to best, strongest first.
    pub fn favourites(&self, n: usize) -> Vec<Track> {
        let mut liked: Vec<(f32, &Track)> = self
            .tracks
            .values()
            .map(|(s, t)| (s + self.artist(&t.channel_id) / 4.0, t))
            .filter(|(s, _)| *s > 0.0)
            .collect();
        // Ties by id so the order does not depend on the map's.
        liked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
        liked.into_iter().take(n).map(|(_, t)| t.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, channel_id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            channel: channel_id.into(),
            channel_id: channel_id.into(),
            duration: 200,
        }
    }

    #[test]
    fn skips_count_against_and_finishes_likes_and_playlists_for() {
        let listens = [
            (t("done", "A"), 195.0),
            (t("done", "A"), 200.0),
            (t("early", "B"), 8.0),
            (t("early", "B"), 12.0),
            (t("late", "C"), 150.0),
        ];
        let taste = Taste::new(&listens, &[t("liked", "D")], &[t("kept", "E")]);
        let neutral = taste.preference(&t("new", "Z"));
        assert_eq!(neutral, 0.5);
        assert!(taste.preference(&t("done", "A")) > taste.preference(&t("other", "A")));
        assert!(taste.preference(&t("other", "A")) > neutral);
        assert!(taste.preference(&t("late", "C")) < neutral);
        assert!(taste.rejects(&t("early", "B")));
        assert!(!taste.rejects(&t("late", "C")) && !taste.rejects(&t("other", "B")));
        let ids: Vec<String> = taste.favourites(10).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["liked", "done", "kept"]);
    }

    #[test]
    fn an_artist_skipped_early_again_and_again_is_left_out() {
        let listens: Vec<(Track, f64)> =
            ["a", "b", "c"].iter().map(|id| (t(id, "B"), 5.0)).collect();
        let taste = Taste::new(&listens, &[], &[]);
        assert!(taste.rejects(&t("never-played", "B")));
    }
}
