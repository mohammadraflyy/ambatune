//! Queue semantics from app.js: lists play as lists, a search result plays alone with radio behind it,
//! "Add to queue" songs play before the rest, shuffle moves only the chosen list's upcoming songs.

use std::collections::HashSet;

use shared::Track;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default)]
pub struct Queue {
    pub queue: Vec<Track>,
    /// labels[i] names where queue[i] came from; `context` is the one the user picked.
    pub labels: Vec<String>,
    pub order: Vec<usize>,
    pub pos: usize,
    pub context: String,
    /// Identifies the list being played (e.g. "playlist:3") so its play button can show pause.
    pub context_key: String,
    pub manual: HashSet<usize>,
    pub played: HashSet<String>,
    pub radio_seeds: HashSet<String>,
    /// Channel id of the artist being played, so autoplay keeps that artist in the lead.
    pub artist: Option<String>,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// Bumped by every new queue, so late radio replies for an old one are dropped.
    pub session: u64,
}

fn shuffled(mut v: Vec<usize>) -> Vec<usize> {
    // ponytail: xorshift seeded from the clock; fine for shuffling a play queue.
    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
    v
}

impl Queue {
    pub fn current(&self) -> Option<&Track> {
        self.order.get(self.pos).and_then(|&i| self.queue.get(i))
    }

    pub fn start(&mut self, tracks: &[Track], first: usize, label: &str, key: &str) {
        self.session += 1;
        self.context_key = key.to_string();
        self.manual.clear();
        self.queue = tracks.to_vec();
        self.labels = vec![label.to_string(); tracks.len()];
        self.context = label.to_string();
        self.radio_seeds.clear();
        self.artist = None;
        let all: Vec<usize> = (0..tracks.len()).collect();
        if self.shuffle {
            let rest = shuffled(all.into_iter().filter(|&i| i != first).collect());
            self.order = std::iter::once(first).chain(rest).collect();
            self.pos = 0;
        } else {
            self.order = all;
            self.pos = first;
        }
    }

    /// Position after the current one, honouring repeat-all; None at the end of the queue.
    pub fn next_pos(&self) -> Option<usize> {
        if self.pos + 1 < self.order.len() {
            Some(self.pos + 1)
        } else if self.repeat == Repeat::All && self.order.len() > 1 {
            Some(0)
        } else {
            None
        }
    }

    pub fn track_at(&self, pos: usize) -> Option<&Track> {
        self.order.get(pos).and_then(|&i| self.queue.get(i))
    }

    /// Moves to the next song; false when the queue has ended (the caller may load radio).
    pub fn advance(&mut self) -> bool {
        match self.next_pos() {
            Some(p) => {
                self.pos = p;
                true
            }
            None => false,
        }
    }

    pub fn back(&mut self) -> bool {
        if self.pos == 0 {
            return false;
        }
        self.pos -= 1;
        true
    }

    /// Inserts after the songs already added this way, ahead of the rest of the list.
    pub fn add_next(&mut self, track: Track, label: &str) {
        let mut at = self.pos + 1;
        while at < self.order.len() && self.manual.contains(&self.order[at]) {
            at += 1;
        }
        self.queue.push(track);
        self.labels.push(label.to_string());
        let idx = self.queue.len() - 1;
        self.manual.insert(idx);
        self.order.insert(at.min(self.order.len()), idx);
    }

    /// Appends songs not played or queued yet; returns how many were added.
    pub fn append(&mut self, tracks: Vec<Track>, label: &str, shuffle: bool) -> usize {
        let mut seen: HashSet<String> = self.played.iter().cloned().chain(self.queue.iter().map(|t| t.id.clone())).collect();
        let fresh: Vec<Track> = tracks.into_iter().filter(|t| seen.insert(t.id.clone())).collect();
        let start = self.queue.len();
        let added: Vec<usize> = (start..start + fresh.len()).collect();
        self.labels.extend(fresh.iter().map(|_| label.to_string()));
        self.queue.extend(fresh);
        let n = added.len();
        self.order.extend(if shuffle { shuffled(added) } else { added });
        n
    }

    /// Only the upcoming songs of the chosen list move; manual and autoplay additions keep their place.
    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.order.is_empty() {
            return;
        }
        let rest: Vec<usize> = self.order[self.pos + 1..].to_vec();
        let manual: Vec<usize> = rest.iter().copied().filter(|i| self.manual.contains(i)).collect();
        let mut ctx: Vec<usize> =
            rest.iter().copied().filter(|i| !self.manual.contains(i) && self.labels[*i] == self.context).collect();
        let others: Vec<usize> =
            rest.iter().copied().filter(|i| !self.manual.contains(i) && self.labels[*i] != self.context).collect();
        if self.shuffle {
            ctx = shuffled(ctx);
        } else {
            ctx.sort_unstable();
        }
        self.order.truncate(self.pos + 1);
        self.order.extend(manual.into_iter().chain(ctx).chain(others));
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    pub fn remove(&mut self, pos: usize) {
        if pos > self.pos && pos < self.order.len() {
            let entry = self.order.remove(pos);
            self.manual.remove(&entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str) -> Track {
        Track { id: id.into(), title: id.into(), channel: "c".into(), channel_id: "c".into(), duration: 100 }
    }

    fn ids(q: &Queue) -> Vec<String> {
        q.order[q.pos..].iter().map(|&i| q.queue[i].id.clone()).collect()
    }

    #[test]
    fn list_plays_in_order_and_manual_songs_go_first() {
        let mut q = Queue::default();
        q.start(&[t("a"), t("b"), t("c")], 1, "List", "k");
        assert_eq!(q.current().unwrap().id, "b");
        q.add_next(t("x"), "Next in queue");
        q.add_next(t("y"), "Next in queue");
        assert_eq!(ids(&q), ["b", "x", "y", "c"]);
        assert!(q.advance());
        assert_eq!(q.current().unwrap().id, "x");
    }

    #[test]
    fn end_of_queue_and_repeat_all() {
        let mut q = Queue::default();
        q.start(&[t("a"), t("b")], 1, "L", "");
        assert!(!q.advance());
        q.cycle_repeat();
        assert!(q.advance());
        assert_eq!(q.current().unwrap().id, "a");
    }

    #[test]
    fn radio_append_skips_played_and_queued() {
        let mut q = Queue::default();
        q.start(&[t("a")], 0, "Radio", "");
        q.played.insert("a".into());
        assert_eq!(q.append(vec![t("a"), t("b"), t("b"), t("c")], "Radio", false), 2);
        assert_eq!(ids(&q), ["a", "b", "c"]);
    }

    #[test]
    fn shuffle_keeps_current_and_manual_first() {
        let mut q = Queue::default();
        let tracks: Vec<Track> = (0..20).map(|i| t(&i.to_string())).collect();
        q.start(&tracks, 0, "L", "");
        q.add_next(t("m"), "Next in queue");
        q.toggle_shuffle();
        let order = ids(&q);
        assert_eq!(order[0], "0");
        assert_eq!(order[1], "m");
        assert_eq!(order.len(), 21);
        q.toggle_shuffle();
        let back: Vec<String> = ids(&q)[2..].to_vec();
        let want: Vec<String> = (1..20).map(|i| i.to_string()).collect();
        assert_eq!(back, want);
    }
}
