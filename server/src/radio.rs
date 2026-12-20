use std::cmp::Reverse;
use std::collections::HashSet;

use shared::Track;

use crate::MAX_SONG_SECS;
use crate::db::Hidden;
use crate::source::Status;

const MAX_TRACKS: usize = 25;
const TOP_CHANNEL_BOOST: usize = 8;
const FAMILIAR_BOOST: usize = 3;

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
/// recent plays, hidden items, rejected sources and duplicate songs, puts verified sources
/// before uncertain ones, favours the user's top channels and known tracks within each, and
/// avoids more than two tracks in a row from one channel.
pub fn rank(
    seed_id: &str,
    candidates: Vec<Track>,
    top_channels: &[String],
    recently_played: &HashSet<String>,
    played_before: &HashSet<String>,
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
        })
        .map(|t| (status(&t), t))
        .filter(|(st, _)| *st != Status::Rejected)
        .filter(|(_, t)| {
            let norm = normalize_title(&t.title);
            norm.is_empty() || seen.insert(norm)
        })
        .collect();

    let n = kept.len();
    let mut pool: Vec<(Status, usize, Track)> = kept
        .into_iter()
        .enumerate()
        .map(|(i, (st, t))| {
            let mut score = n - i;
            if top_channels.contains(&t.channel_id) {
                score += TOP_CHANNEL_BOOST;
            }
            if played_before.contains(&t.id) {
                score += FAMILIAR_BOOST;
            }
            (st, score, t)
        })
        .collect();
    // Stable, so equal scores keep mix order.
    pool.sort_by_key(|(st, score, _)| (*st, Reverse(*score)));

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
            &[],
            &HashSet::new(),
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
            &[],
            &recent,
            &HashSet::new(),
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
            &[],
            &HashSet::new(),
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

    #[test]
    fn top_channels_and_familiar_tracks_rank_higher() {
        let candidates = vec![
            t("a1000000000", "a1", "UCa", 200),
            t("b1000000000", "b1", "UCb", 200),
            t("c1000000000", "c1", "UCc", 200),
            t("d1000000000", "d1", "UCd", 200),
        ];
        let top = ["UCd".to_string()];
        let before: HashSet<String> = ["c1000000000".to_string()].into();
        let out = rank("x", candidates, &top, &HashSet::new(), &before, &none(), |_| Status::Accepted);
        assert_eq!(
            ids(&out),
            ["d1000000000", "c1000000000", "a1000000000", "b1000000000"]
        );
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
        let out = rank("x", candidates, &[], &HashSet::new(), &HashSet::new(), &none(), status);
        assert_eq!(ids(&out), ["c1000000000", "a1000000000"]);
    }
}
