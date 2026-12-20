//! Artist and track radio: songs from the primary artist, from related artists and from the
//! user's own favourites, mixed by weight. Pure functions; fetching lives in lib.rs.

use std::collections::HashSet;

use shared::{PlaylistResult, Track};

use crate::{radio, source};

/// Share of each pool in a radio list, and how many opening songs come from the primary
/// artist alone so related artists come in gradually.
pub struct Weights {
    pub primary: f32,
    pub related: f32,
    pub personal: f32,
    pub warmup: usize,
}

pub const QUEUE: Weights = Weights { primary: 0.60, related: 0.25, personal: 0.15, warmup: 2 };

/// Longest radio list returned at once; autoplay asks again when it runs low.
pub const MAX_RADIO: usize = 30;

/// Songs played within this many seconds stay out of new radio lists.
pub const RECENT_SECS: i64 = 3 * 3600;

/// Songs whose mixes seed an artist radio, and the shortest such song (intros make poor seeds).
pub const ARTIST_SEEDS: usize = 3;
pub const MIN_SEED_SECS: u32 = 120;

/// Albums read for an artist's catalog; each one costs a yt-dlp run.
pub const CATALOG_ALBUMS: usize = 6;

/// Release title words of versions other than the studio record.
const NOT_STUDIO: [&str; 12] = [
    "live", "acapella", "acapellas", "a cappella", "a cappellas", "instrumental",
    "instrumentals", "karaoke", "remix", "remixes", "commentary", "demos",
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The first `n` studio albums and singles, newest first, skipping live, a cappella and
/// instrumental editions of records already listed.
pub fn studio_releases(releases: Vec<PlaylistResult>, n: usize) -> Vec<PlaylistResult> {
    releases
        .into_iter()
        .filter(|r| {
            let ws = words(&r.title);
            !NOT_STUDIO.iter().any(|m| {
                let m: Vec<&str> = m.split(' ').collect();
                ws.windows(m.len()).any(|w| w.iter().zip(&m).all(|(a, b)| a == b))
            })
        })
        .take(n)
        .collect()
}

/// One song from each list in turn, so neighbouring songs come from different albums or mixes.
pub fn take_turns(albums: Vec<Vec<Track>>) -> Vec<Track> {
    let mut iters: Vec<_> = albums.into_iter().map(Vec::into_iter).collect();
    let mut out = Vec::new();
    loop {
        let before = out.len();
        out.extend(iters.iter_mut().filter_map(Iterator::next));
        if out.len() == before {
            return out;
        }
    }
}

/// Identifies a song regardless of which upload carries it.
fn song_key(t: &Track) -> (String, String) {
    (source::artist_key(t), radio::normalize_title(source::song_part(&t.title)))
}

/// Mixes the primary, related and personal pools: each slot goes to the non-empty pool furthest
/// below its share (smooth weighted round robin), the first `warmup` slots to the primary pool.
/// A song already taken from another pool or upload is skipped.
pub fn interleave(pools: [Vec<Track>; 3], w: &Weights, max: usize) -> Vec<Track> {
    let shares = [w.primary, w.related, w.personal];
    let mut pools = pools.map(|p| p.into_iter().peekable());
    let mut credit = [0f32; 3];
    let mut ids = HashSet::new();
    let mut songs = HashSet::new();
    let mut out = Vec::new();
    while out.len() < max {
        let live: Vec<usize> = (0..3).filter(|&i| pools[i].peek().is_some()).collect();
        if live.is_empty() {
            break;
        }
        let total: f32 = live.iter().map(|&i| shares[i]).sum();
        for &i in &live {
            credit[i] += shares[i];
        }
        let pick = if out.len() < w.warmup && live.contains(&0) {
            0
        } else {
            *live
                .iter()
                .max_by(|&&a, &&b| credit[a].total_cmp(&credit[b]))
                .expect("live is not empty")
        };
        credit[pick] -= total;
        let t = pools[pick].next().expect("pick is live");
        let key = song_key(&t);
        if ids.insert(t.id.clone()) && (key.1.is_empty() || songs.insert(key)) {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("{artist} - Song {id}"),
            channel: artist.into(),
            channel_id: format!("UC{artist}"),
            duration: 200,
        }
    }

    fn release(title: &str) -> PlaylistResult {
        PlaylistResult { id: title.into(), title: title.into(), channel: String::new(), count: None, thumbnail: None }
    }

    // Titles from the Linkin Park channel's Releases tab.
    #[test]
    fn studio_releases_skip_other_editions() {
        let titles = [
            "From Zero",
            "From Zero: A Cappellas + Instrumentals",
            "From Zero: A Cappellas",
            "Papercuts",
            "A Thousand Suns: Around the World (Live)",
            "Living Things (Acapellas and Instrumentals)",
            "Meteora 20th Anniversary Edition",
        ];
        let kept: Vec<String> =
            studio_releases(titles.map(release).into(), 3).into_iter().map(|r| r.title).collect();
        assert_eq!(kept, ["From Zero", "Papercuts", "Meteora 20th Anniversary Edition"]);
    }

    #[test]
    fn albums_take_turns() {
        let a = vec![t("a1", "X"), t("a2", "X"), t("a3", "X")];
        let b = vec![t("b1", "X")];
        let c = vec![t("c1", "X"), t("c2", "X")];
        let ids: Vec<String> = take_turns(vec![a, b, c]).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["a1", "b1", "c1", "a2", "c2", "a3"]);
    }

    #[test]
    fn pools_mix_by_weight_after_warmup() {
        let primary: Vec<Track> = (0..20).map(|i| t(&format!("p{i}"), "Main")).collect();
        let related: Vec<Track> = (0..20).map(|i| t(&format!("r{i}"), "Other")).collect();
        let personal: Vec<Track> = (0..20).map(|i| t(&format!("u{i}"), "Fave")).collect();
        let out = interleave([primary, related, personal], &QUEUE, 20);
        let pool = |t: &Track| t.id.chars().next().unwrap();
        assert_eq!(out.len(), 20);
        assert!(out[..2].iter().all(|t| pool(t) == 'p'));
        let count = |c| out.iter().filter(|t| pool(t) == c).count();
        assert_eq!((count('p'), count('r'), count('u')), (12, 5, 3));
    }

    #[test]
    fn empty_pools_give_way_and_duplicates_are_dropped() {
        let primary = vec![t("p0", "Main"), t("p1", "Main")];
        // The same song as p0 from another upload, and p1 itself again.
        let mut copy = t("x", "Main");
        copy.title = "Main - Song p0 (Official Video)".into();
        let related = vec![copy, t("p1", "Main"), t("r0", "Other")];
        let ids: Vec<String> =
            interleave([primary, related, vec![]], &QUEUE, 10).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["p0", "p1", "r0"]);
    }
}
