use std::collections::HashSet;

use shared::{Mix, Track};

use crate::db::Hidden;
use crate::radio::normalize_title;

pub const MAX_MIXES: usize = 3;
const CHANNELS_PER_MIX: usize = 3;
const MIX_TRACKS: usize = 30;

/// Splits the top non-hidden channels into up to three groups of one to three, dealt
/// round-robin so each mix is led by a different favourite.
pub fn clusters(top_channels: &[String], hidden: &Hidden) -> Vec<Vec<String>> {
    let top: Vec<&String> = top_channels
        .iter()
        .filter(|c| !hidden.channels.contains(*c))
        .take(MAX_MIXES * CHANNELS_PER_MIX)
        .collect();
    let k = top.len().min(MAX_MIXES);
    let mut out = vec![Vec::new(); k];
    for (i, c) in top.into_iter().enumerate() {
        out[i % k].push(c.clone());
    }
    out
}

/// The user's most played track per channel of `cluster`, used to seed its radio.
pub fn seeds<'a>(cluster: &[String], own: &'a [Track], hidden: &Hidden) -> Vec<&'a Track> {
    cluster
        .iter()
        .filter_map(|c| own.iter().find(|t| &t.channel_id == c && !hidden.hides(t)))
        .collect()
}

/// Daily mix `n` (1-based): alternates the user's own top tracks from `cluster` (`own` is
/// most played first) with the seeds' ranked radio lists, dropping hidden items and repeats.
pub fn build(
    n: usize,
    cluster: &[String],
    own: &[Track],
    radio: &[Vec<Track>],
    hidden: &Hidden,
) -> Option<Mix> {
    let mine: Vec<&Track> = own
        .iter()
        .filter(|t| cluster.contains(&t.channel_id))
        .collect();
    let artists: Vec<&str> = cluster
        .iter()
        .filter_map(|c| mine.iter().find(|t| &t.channel_id == c))
        .map(|t| t.channel.as_str())
        .collect();
    let longest = radio.iter().map(Vec::len).max().unwrap_or(0);
    let mut others = (0..longest).flat_map(|i| radio.iter().filter_map(move |l| l.get(i)));
    let mut mine = mine.into_iter();

    let mut ids = HashSet::new();
    let mut titles = HashSet::new();
    let mut tracks = Vec::new();
    let mut own_turn = true;
    while tracks.len() < MIX_TRACKS {
        let next = if own_turn {
            mine.next().or_else(|| others.next())
        } else {
            others.next().or_else(|| mine.next())
        };
        let Some(t) = next else { break };
        let title = normalize_title(&t.title);
        if hidden.hides(t)
            || !ids.insert(t.id.clone())
            || !(title.is_empty() || titles.insert(title))
        {
            continue;
        }
        tracks.push(t.clone());
        own_turn = !own_turn;
    }
    (!tracks.is_empty()).then(|| Mix {
        id: format!("daily:{n}"),
        title: format!("Daily Mix {n}"),
        subtitle: artists.join(", "),
        tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, channel_id: &str) -> Track {
        Track {
            id: id.repeat(11),
            title: format!("song {id}"),
            channel: format!("artist {channel_id}"),
            channel_id: channel_id.into(),
            duration: 200,
        }
    }

    #[test]
    fn clusters_skip_hidden_and_deal_round_robin() {
        let top: Vec<String> = ["a", "b", "c", "d", "e"].map(String::from).into();
        let hidden = Hidden {
            channels: ["b".to_string()].into(),
            ..Hidden::default()
        };
        assert_eq!(
            clusters(&top, &hidden),
            [vec!["a", "e"], vec!["c"], vec!["d"]]
        );
        assert_eq!(clusters(&top[..1], &Hidden::default()), [vec!["a"]]);
        assert!(clusters(&[], &Hidden::default()).is_empty());
    }

    #[test]
    fn mix_interleaves_without_dupes_or_hidden() {
        let own = vec![t("a", "A"), t("x", "X"), t("b", "B"), t("c", "A")];
        let hidden = Hidden {
            tracks: ["c".repeat(11)].into(),
            channels: ["H".to_string()].into(),
        };
        let cluster = ["A".to_string(), "B".to_string()];
        assert_eq!(
            seeds(&cluster, &own, &hidden)
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            ["a".repeat(11), "b".repeat(11)]
        );
        let mut reupload = t("r", "R");
        reupload.title = "Song A (Official Video)".into();
        let radio = vec![
            vec![t("a", "A"), t("h", "H"), t("d", "D")],
            vec![t("e", "E"), reupload],
        ];
        let mix = build(2, &cluster, &own, &radio, &hidden).unwrap();
        let ids: Vec<String> = mix.tracks.iter().map(|t| t.id[..1].to_string()).collect();
        assert_eq!(ids, ["a", "e", "b", "d"]);
        assert_eq!(mix.id, "daily:2");
        assert_eq!(mix.title, "Daily Mix 2");
        assert_eq!(mix.subtitle, "artist A, artist B");

        let many: Vec<Track> = (0..40)
            .map(|i| Track {
                id: format!("{i:011}"),
                title: format!("radio {i}"),
                ..t("z", "Z")
            })
            .collect();
        assert_eq!(
            build(1, &cluster, &own, &[many], &hidden)
                .unwrap()
                .tracks
                .len(),
            30
        );
        assert!(build(1, &["Q".to_string()], &own, &[], &hidden).is_none());
    }
}
