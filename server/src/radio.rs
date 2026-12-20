use std::collections::{HashMap, HashSet};

use shared::Track;

use crate::MAX_SONG_SECS;
use crate::db::Hidden;
use crate::source::Status;
use crate::taste::Taste;

const MAX_TRACKS: usize = 25;

/// Weights of a candidate's score. The discovery spec also weighs genre (0.20) and popularity
/// (0.10); flat yt-dlp listings carry neither, so only these signals count.
pub struct Weights {
    /// How often the candidate's channel appears among the candidates: YouTube pairs it with
    /// the seed more strongly.
    pub artist: f32,
    /// How early YouTube placed it in the mix.
    pub musical: f32,
    /// The user's taste for the song and its artist.
    pub preference: f32,
}

pub const WEIGHTS: Weights = Weights { artist: 0.35, musical: 0.25, preference: 0.10 };

/// Trailing upload decorations that don't change which song it is, longest first.
pub const NOISE: [&str; 13] = [
    "official music video",
    "official lyric video",
    "official video",
    "official audio",
    "lyric video",
    "music video",
    "video lirik",
    "lyrics",
    "lyric",
    "lirik",
    "audio",
    "mv",
    "hd",
];

/// Reduces a title to the song it names, so re-uploads of one song compare equal.
pub fn normalize_title(title: &str) -> String {
    let mut plain = String::new();
    let mut depth = 0u32;
    for c in title.to_lowercase().chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            c if c.is_alphanumeric() => plain.push(c),
            _ => plain.push(' '),
        }
    }
    let mut words: Vec<&str> = plain.split_whitespace().collect();
    'strip: loop {
        for noise in NOISE {
            let n: Vec<&str> = noise.split(' ').collect();
            if words.len() > n.len() && words.ends_with(&n) {
                words.truncate(words.len() - n.len());
                continue 'strip;
            }
        }
        break;
    }
    words.join(" ")
}

/// Builds an autoplay list from a seed's YouTube mix: filters out the seed, long tracks,
/// recent plays, hidden items, rejected sources, songs and artists the user keeps skipping and
/// duplicate songs, puts verified sources before uncertain ones, orders each by `WEIGHTS`, and
/// avoids more than two tracks in a row from one channel.
pub fn rank(
    seed_id: &str,
    candidates: Vec<Track>,
    taste: &Taste,
    recently_played: &HashSet<String>,
    hidden: &Hidden,
    status: impl Fn(&Track) -> Status,
) -> Vec<Track> {
    let seed_title = candidates
        .iter()
        .find(|t| t.id == seed_id)
        .map(|t| normalize_title(&t.title));
    let mut seen: HashSet<String> = seed_title.into_iter().collect();
    let kept: Vec<(Status, Track)> = candidates
        .into_iter()
        .filter(|t| {
            t.id != seed_id
                && t.duration <= MAX_SONG_SECS
                && !recently_played.contains(&t.id)
                && !hidden.hides(t)
                && !taste.rejects(t)
        })
        .map(|t| (status(&t), t))
        .filter(|(st, _)| *st != Status::Rejected)
        .filter(|(_, t)| {
            let norm = normalize_title(&t.title);
            norm.is_empty() || seen.insert(norm)
        })
        .collect();

    let mut per_channel: HashMap<&str, f32> = HashMap::new();
    for (_, t) in &kept {
        *per_channel.entry(&t.channel_id).or_default() += 1.0;
    }
    let most = per_channel.values().copied().fold(1.0, f32::max);
    let n = kept.len() as f32;
    let w = &WEIGHTS;
    let scores: Vec<f32> = kept
        .iter()
        .enumerate()
        .map(|(i, (_, t))| {
            w.artist * per_channel[t.channel_id.as_str()] / most
                + w.musical * (1.0 - i as f32 / n)
                + w.preference * taste.preference(t)
        })
        .collect();
    let mut pool: Vec<(Status, f32, Track)> =
        kept.into_iter().zip(scores).map(|((st, t), score)| (st, score, t)).collect();
    // Stable, so equal scores keep mix order.
    pool.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));

    let mut out: Vec<Track> = Vec::new();
    while !pool.is_empty() && out.len() < MAX_TRACKS {
        let run_channel = match out.as_slice() {
            [.., a, b] if a.channel_id == b.channel_id => Some(&b.channel_id),
            _ => None,
        };
        let pick = pool
            .iter()
            .position(|(_, _, t)| Some(&t.channel_id) != run_channel)
            .unwrap_or(0);
        out.push(pool.remove(pick).2);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, title: &str, channel_id: &str, duration: u32) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            channel: channel_id.into(),
            channel_id: channel_id.into(),
            duration,
        }
    }

    fn ids(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    fn none() -> Hidden {
        Hidden::default()
    }

    #[test]
    fn hidden_tracks_and_channels_are_dropped() {
        let candidates = vec![
            t("a1000000000", "a1", "UCa", 200),
            t("b1000000000", "b1", "UCb", 200),
            t("b2000000000", "b2", "UCb", 200),
            t("c1000000000", "c1", "UCc", 200),
        ];
        let hidden = Hidden {
            tracks: ["a1000000000".to_string()].into(),
            channels: ["UCb".to_string()].into(),
        };
        let out = rank(
            "x",
            candidates,
            &Taste::default(),
            &HashSet::new(),
            &hidden,
            |_| Status::Accepted,
        );
        assert_eq!(ids(&out), ["c1000000000"]);
    }

    #[test]
    fn normalizes_reuploads_to_one_song() {
        let a = normalize_title("TULUS - Hati-Hati di Jalan (Official Lyric Video)");
        assert_eq!(a, "tulus hati hati di jalan");
        assert_eq!(
            a,
            normalize_title("TULUS - Hati-Hati di Jalan (Official Music Video)")
        );
        assert_eq!(a, normalize_title("Tulus - Hati Hati di Jalan [Lirik]"));
        assert_eq!(
            a,
            normalize_title("Tulus - Hati Hati di Jalan | Official Audio")
        );
        assert_ne!(a, normalize_title("TULUS - Monokrom"));
        // A title that is only noise keeps its words rather than becoming empty.
        assert_eq!(normalize_title("Audio"), "audio");
    }

    #[test]
    fn filters_seed_long_recent_and_duplicates() {
        let candidates = vec![
            t("seed0000000", "Song A (Official Video)", "UCa", 200),
            t("seedcopy000", "Song A [Lirik]", "UCb", 200),
            t("long0000000", "Song B", "UCa", 16 * 60),
            t("recent00000", "Song C", "UCa", 200),
            t("keep1000000", "Song D (Official Audio)", "UCa", 200),
            t("dupe0000000", "Song D lyrics", "UCb", 200),
            t("keep2000000", "Song E", "UCb", 200),
        ];
        let recent: HashSet<String> = ["recent00000".to_string()].into();
        let out = rank(
            "seed0000000",
            candidates,
            &Taste::default(),
            &recent,
            &none(),
            |_| Status::Accepted,
        );
        assert_eq!(ids(&out), ["keep1000000", "keep2000000"]);
    }

    #[test]
    fn no_channel_more_than_twice_in_a_row() {
        let candidates = vec![
            t("a1000000000", "a1", "UCa", 200),
            t("a2000000000", "a2", "UCa", 200),
            t("a3000000000", "a3", "UCa", 200),
            t("a4000000000", "a4", "UCa", 200),
            t("b1000000000", "b1", "UCb", 200),
        ];
        let out = rank(
            "x",
            candidates,
            &Taste::default(),
            &HashSet::new(),
            &none(),
            |_| Status::Accepted,
        );
        assert_eq!(
            ids(&out),
            [
                "a1000000000",
                "a2000000000",
                "b1000000000",
                "a3000000000",
                "a4000000000"
            ]
        );
    }

    fn accepted(_: &Track) -> Status {
        Status::Accepted
    }

    #[test]
    fn artists_the_mix_pairs_more_often_rank_higher() {
        let candidates = vec![
            t("a1000000000", "a1", "UCa", 200),
            t("b1000000000", "b1", "UCb", 200),
            t("b2000000000", "b2", "UCb", 200),
        ];
        let out = rank("x", candidates, &Taste::default(), &HashSet::new(), &none(), accepted);
        assert_eq!(ids(&out), ["b1000000000", "b2000000000", "a1000000000"]);
    }

    #[test]
    fn liked_songs_move_up_and_early_skips_drop_out() {
        let candidates: Vec<Track> =
            (0..10).map(|i| t(&format!("t{i}000000000"), &format!("s{i}"), &format!("UC{i}"), 200)).collect();
        let skipped = (candidates[0].clone(), 5.0);
        let taste = Taste::new(&[skipped.clone(), skipped], &[candidates[9].clone()], &[]);
        let out = rank("x", candidates, &taste, &HashSet::new(), &none(), accepted);
        let want: Vec<String> = [1, 2, 3, 4, 5, 6, 7, 9, 8].iter().map(|i| format!("t{i}000000000")).collect();
        assert_eq!(ids(&out), want);
    }

    #[test]
    fn rejected_sources_are_dropped_and_uncertain_ones_follow_verified() {
        let candidates = vec![
            t("a1000000000", "A", "unsure", 200),
            t("b1000000000", "B", "copy", 200),
            t("c1000000000", "C", "artist", 200),
        ];
        let status = |t: &Track| match t.channel_id.as_str() {
            "artist" => Status::Accepted,
            "copy" => Status::Rejected,
            _ => Status::NeedsReview,
        };
        let out = rank("x", candidates, &Taste::default(), &HashSet::new(), &none(), status);
        assert_eq!(ids(&out), ["c1000000000", "a1000000000"]);
    }
}
