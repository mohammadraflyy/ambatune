//! Whether a YouTube upload is the artist's own release or someone else's copy: a cover, a
//! lyrics re-upload, a nightcore edit, a compilation. Everything here works on what a flat
//! yt-dlp listing gives (title, channel, duration) plus the channel's verified badge and the
//! library's channel registry, so it costs no extra request. The ranking code only sees the
//! verdict, which keeps YouTube's specifics out of it.

use std::collections::HashMap;

use shared::Track;

/// How a channel relates to the artists it uploads, as stored in `artist_channels`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Official,
    Topic,
    Vevo,
    Distributor,
    Rejected,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Official => "official",
            Kind::Topic => "topic",
            Kind::Vevo => "vevo",
            Kind::Distributor => "distributor",
            Kind::Rejected => "rejected",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "official" => Kind::Official,
            "topic" => Kind::Topic,
            "vevo" => Kind::Vevo,
            "distributor" => Kind::Distributor,
            "rejected" => Kind::Rejected,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Accepted,
    NeedsReview,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    pub score: f32,
    pub status: Status,
}

pub struct Weights {
    pub channel: f32,
    pub metadata: f32,
    pub artist: f32,
    pub content: f32,
    pub accept: f32,
    pub review: f32,
}

pub const WEIGHTS: Weights = Weights {
    channel: 0.40,
    metadata: 0.30,
    artist: 0.20,
    content: 0.10,
    accept: 0.85,
    review: 0.65,
};

/// Channel id to its registry kind; manual entries already override automatic ones.
pub type Registry = HashMap<String, Kind>;

/// Words that make an upload something other than the original recording.
const ALTERED: [&str; 12] = [
    "cover", "remix", "nightcore", "slowed", "reverb", "sped up", "8d", "fan made", "fanmade",
    "reaction", "mashup", "karaoke",
];
/// Words that usually mean a re-upload or a compilation rather than a release.
const LOOSE: [&str; 9] = [
    "lyrics", "lyric", "lirik", "greatest hits", "top 10", "top 100", "full album", "best of",
    "nonstop",
];
/// Words of uploads that are about the music rather than a song: trailers, interviews, tour diaries.
const NOT_SONG: [&str; 11] = [
    "trailer", "teaser", "interview", "behind the scenes", "documentary", "episode", "podcast",
    "making of", "vlog", "sneak preview", "inside the studio",
];
/// Channel name words of record labels and distributors.
const LABEL: [&str; 9] = [
    "records", "music", "entertainment", "studios", "studio", "label", "production",
    "productions", "media",
];
/// Words a channel name adds around the artist's name.
const CHANNEL_NOISE: [&str; 5] = ["official", "vevo", "topic", "tv", "channel"];

/// Lowercase words, everything else a separator.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Letters and digits only, so "LinkinPark" and "Linkin Park" compare equal.
fn squash(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Whether `phrase` (one or more words) occurs in `ws` as whole words.
fn has_phrase(ws: &[String], phrase: &str) -> bool {
    let p: Vec<&str> = phrase.split(' ').collect();
    ws.windows(p.len()).any(|w| w.iter().zip(&p).all(|(a, b)| a == b))
}

/// The artist part of "Artist - Song" or "Song • Artist", if the title names one.
fn titled_artist(title: &str) -> Option<&str> {
    for sep in [" - ", " – ", " — "] {
        if let Some((artist, _)) = title.split_once(sep) {
            return Some(artist.trim());
        }
    }
    for sep in [" • ", " · "] {
        if let Some((_, artist)) = title.rsplit_once(sep) {
            return Some(artist.trim());
        }
    }
    None
}

/// The song part of the title, without the artist, for spotting one song in several uploads.
pub fn song_part(title: &str) -> &str {
    for sep in [" - ", " – ", " — "] {
        if let Some((_, song)) = title.split_once(sep) {
            return song;
        }
    }
    for sep in [" • ", " · "] {
        if let Some((song, _)) = title.rsplit_once(sep) {
            return song;
        }
    }
    title
}

/// Who the upload is by: the artist the title names, else the channel's own name. Squashed, for
/// telling one song by one artist apart from a same-named song by another.
pub fn artist_key(t: &Track) -> String {
    titled_artist(&t.title).map_or_else(|| channel_artist(&t.channel), squash)
}

/// The artist's name as the channel spells it, squashed, without "VEVO", "- Topic",
/// "Official" and such.
pub fn channel_artist(channel: &str) -> String {
    let lower = channel.to_lowercase();
    let lower = lower.strip_suffix(" - topic").unwrap_or(&lower);
    let lower = lower.strip_suffix("vevo").unwrap_or(lower);
    let mut ws = words(lower);
    while ws.last().is_some_and(|w| CHANNEL_NOISE.contains(&w.as_str())) {
        ws.pop();
    }
    while ws.first().is_some_and(|w| CHANNEL_NOISE.contains(&w.as_str())) {
        ws.remove(0);
    }
    ws.concat()
}

/// The song a title names with the channel's artist name taken out, squashed: "Faint (Official
/// Video) - Linkin Park" by Linkin Park, "Faint" by Linkin Park - Topic and "Linkin Park - Faint"
/// by LinkinParkVEVO all give "faint".
fn bare_song(t: &Track) -> String {
    squash(&crate::radio::normalize_title(&t.title)).replace(&channel_artist(&t.channel), "")
}

/// Whether two uploads carry the same song by the same artist, as far as titles tell.
pub fn same_song(a: &Track, b: &Track) -> bool {
    let song = bare_song(a);
    !song.is_empty() && song == bare_song(b)
}

fn is_label(channel: &str) -> bool {
    words(channel).iter().any(|w| LABEL.contains(&w.as_str()))
}

/// Whether the channel's name appears in the title (in any spacing).
fn names_channel(title: &str, channel: &str) -> bool {
    let name = channel_artist(channel);
    name.chars().count() >= 3 && squash(title).contains(&name)
}

/// What the registry should learn from this track: a badged channel that names itself as the
/// artist is that artist's own channel; Topic and VEVO channels say what they are.
pub fn learn(t: &Track, badge: bool) -> Option<Kind> {
    let lower = t.channel.to_lowercase();
    if lower.ends_with(" - topic") {
        return Some(Kind::Topic);
    }
    let named = titled_artist(&t.title).is_some() && names_channel(&t.title, &t.channel);
    if lower.ends_with("vevo") && named {
        return Some(Kind::Vevo);
    }
    (badge && named).then_some(Kind::Official)
}

/// Scores one upload. `query` is the search the user typed, if any: a word they asked for
/// ("cover", "lyrics") is not held against the result.
pub fn verify(t: &Track, query: &str, registry: &Registry, badge: bool) -> Verdict {
    let w = &WEIGHTS;
    let known = registry.get(&t.channel_id).copied();
    if known == Some(Kind::Rejected) {
        return Verdict { score: 0.0, status: Status::Rejected };
    }
    let lower = t.channel.to_lowercase();
    let artist = titled_artist(&t.title);
    let names = names_channel(&t.title, &t.channel);
    let label = is_label(&t.channel);

    let channel = if known.is_some() {
        1.0
    } else if lower.ends_with(" - topic") {
        0.9
    } else if lower.ends_with("vevo") {
        0.8
    } else if artist.is_some() && names {
        if badge { 0.8 } else { 0.7 }
    } else if artist.is_none() && badge {
        0.7
    } else if artist.is_some() && label {
        0.6
    } else if badge {
        0.4
    } else {
        0.3
    };

    let title_words = words(&t.title);
    let asked = words(query);
    let marked = |list: &[&str]| {
        list.iter()
            .any(|m| has_phrase(&title_words, m) && !has_phrase(&asked, m))
    };
    let official_lyrics = has_phrase(&title_words, "official lyric video")
        || has_phrase(&title_words, "official lyrics video");
    let trusted = channel >= 0.8;
    let not_song = marked(&NOT_SONG);
    let metadata = if not_song {
        0.0
    } else if marked(&ALTERED) {
        if trusted { 0.6 } else { 0.0 }
    } else if marked(&LOOSE) && !official_lyrics {
        if trusted { 0.8 } else { 0.4 }
    } else {
        1.0
    };

    let artist_match = if names {
        1.0
    } else if artist.is_none() {
        0.8
    } else if label {
        0.5
    } else {
        0.0
    };

    let content = match t.duration {
        _ if not_song => 0.0,
        60..=900 => 1.0,
        30..=59 => 0.5,
        _ => 0.0,
    };

    let score =
        w.channel * channel + w.metadata * metadata + w.artist * artist_match + w.content * content;
    let status = if score >= w.accept {
        Status::Accepted
    } else if score >= w.review {
        Status::NeedsReview
    } else {
        Status::Rejected
    };
    Verdict { score, status }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, channel: &str, duration: u32) -> Track {
        Track {
            id: "kXYiU_JCYtU".into(),
            title: title.into(),
            channel: channel.into(),
            channel_id: id_of(channel),
            duration,
        }
    }

    fn id_of(channel: &str) -> String {
        format!("UC{}", squash(channel))
    }

    fn status(title: &str, channel: &str, duration: u32, badge: bool) -> Status {
        verify(&t(title, channel, duration), "", &Registry::new(), badge).status
    }

    // Titles and badges below are real `ytsearch` results for "linkin park numb".
    #[test]
    fn official_uploads_pass() {
        let mv = "Numb (Official Music Video) [4K UPGRADE] • Linkin Park";
        assert_eq!(status(mv, "Linkin Park", 188, true), Status::Accepted);
        assert_eq!(status("Numb (Live) - Linkin Park", "Linkin Park", 193, true), Status::Accepted);
        assert_eq!(status("Linkin Park - Numb", "Linkin Park - Topic", 186, false), Status::Accepted);
        assert_eq!(status("Linkin Park - Numb", "LinkinParkVEVO", 186, false), Status::Accepted);
        // An artist's own channel without the badge, as many smaller artists have.
        assert_eq!(status("Hindia - Evaluasi", "Hindia", 230, false), Status::Accepted);
    }

    #[test]
    fn re_uploads_and_edits_are_rejected() {
        assert_eq!(status("Linkin Park -  Numb (Lyrics)", "7clouds", 186, true), Status::Rejected);
        assert_eq!(status("Linkin Park - Numb (Lyrics)", "Taj Tracks", 186, true), Status::Rejected);
        assert_eq!(status("linkin park - numb (lyrics)", "riot wav", 186, false), Status::Rejected);
        assert_eq!(status("Linkin Park - Numb", "LatinHype", 186, false), Status::Rejected);
        let hits = "L.i.n.k.i.n P.a.r.k Greatest Hits ~ Top 100 Artists To Listen in 2023";
        assert_eq!(status(hits, "Youthful Soundwaves", 1744, false), Status::Rejected);
        assert_eq!(status("Linkin Park - Numb (Nightcore)", "Night Owl", 150, true), Status::Rejected);
        assert_eq!(status("Numb - Linkin Park (Acoustic Cover)", "Some Singer", 190, true), Status::Rejected);
    }

    #[test]
    fn uncertain_sources_need_review() {
        // A label's upload: official in fact, but nothing here proves it.
        let label = status("NOAH - Separuh Aku (Official Music Video)", "Musica Studios", 260, false);
        assert_eq!(label, Status::NeedsReview);
        // A bare title from an unbadged channel could be anyone's.
        assert_eq!(status("Numb", "Some Channel", 186, false), Status::NeedsReview);
    }

    #[test]
    fn official_channels_may_post_lyric_videos_and_remixes() {
        let lyric = "Linkin Park - Numb (Official Lyric Video)";
        assert_eq!(status(lyric, "Linkin Park", 186, true), Status::Accepted);
        let remix = t("Linkin Park - Numb (Remix)", "Linkin Park", 200);
        assert_eq!(verify(&remix, "", &Registry::new(), true).status, Status::NeedsReview);
        let mut reg = Registry::new();
        reg.insert(id_of("Linkin Park"), Kind::Official);
        assert_eq!(verify(&remix, "", &reg, true).status, Status::Accepted);
    }

    #[test]
    fn asked_for_words_are_not_penalised() {
        let cover = t("Numb - Linkin Park (Acoustic Cover)", "Some Singer", 190);
        let plain = verify(&cover, "", &Registry::new(), false);
        assert_eq!(plain.status, Status::Rejected);
        assert!(verify(&cover, "numb acoustic cover", &Registry::new(), false).score > plain.score);
    }

    #[test]
    fn the_registry_overrides_the_guess() {
        let mut reg = Registry::new();
        reg.insert(id_of("Musica Studios"), Kind::Distributor);
        let up = t("NOAH - Separuh Aku (Official Music Video)", "Musica Studios", 260);
        assert_eq!(verify(&up, "", &reg, false).status, Status::Accepted);
        reg.insert(id_of("Musica Studios"), Kind::Rejected);
        assert_eq!(verify(&up, "", &reg, false).status, Status::Rejected);
    }

    // Real uploads on the Linkin Park channel's Videos tab.
    #[test]
    fn uploads_about_the_music_are_not_songs() {
        let mut reg = Registry::new();
        reg.insert(id_of("Linkin Park"), Kind::Official);
        let check = |title: &str, secs| verify(&t(title, "Linkin Park", secs), "", &reg, true).status;
        let diary = "Inside the Studio for \"Unshatter\" [LPTV FROM ZERO: Episode 43] - Linkin Park";
        assert_eq!(check(diary, 363), Status::Rejected);
        assert_eq!(check("LINKIN PARK: UNSHATTER [Official Trailer] - In Theaters Now", 108), Status::Rejected);
        assert_eq!(check("Faint [Live in Sao Paulo] (Official Video) - Linkin Park", 254), Status::Accepted);
        let asked = verify(&t(diary, "Linkin Park", 363), "linkin park inside the studio episode", &reg, true);
        assert_eq!(asked.status, Status::Accepted);
    }

    #[test]
    fn channels_are_learned_from_their_own_titles() {
        assert_eq!(learn(&t("Linkin Park - Numb", "Linkin Park", 186), true), Some(Kind::Official));
        assert_eq!(learn(&t("Linkin Park - Numb", "Linkin Park", 186), false), None);
        assert_eq!(learn(&t("Linkin Park -  Numb (Lyrics)", "7clouds", 186), true), None);
        assert_eq!(learn(&t("Numb", "Linkin Park - Topic", 186), false), Some(Kind::Topic));
        assert_eq!(learn(&t("Linkin Park - Numb", "LinkinParkVEVO", 186), false), Some(Kind::Vevo));
    }

    #[test]
    fn one_song_is_recognised_across_official_uploads() {
        let mv = t("Faint (Official Music Video) [4K UPGRADE] – Linkin Park", "Linkin Park", 162);
        assert!(same_song(&mv, &t("Faint", "Linkin Park - Topic", 162)));
        assert!(same_song(&mv, &t("Linkin Park - Faint", "LinkinParkVEVO", 162)));
        assert!(!same_song(&mv, &t("Numb", "Linkin Park - Topic", 186)));
        assert!(!same_song(&mv, &t("Linkin Park - Faint (Lyrics)", "7clouds", 162)));
    }

    #[test]
    fn channel_names_reduce_to_the_artist() {
        assert_eq!(channel_artist("LinkinParkVEVO"), "linkinpark");
        assert_eq!(channel_artist("Linkin Park - Topic"), "linkinpark");
        assert_eq!(channel_artist("Linkin Park Official"), "linkinpark");
        assert_eq!(song_part("Linkin Park - Numb (Lyrics)"), "Numb (Lyrics)");
    }
}
