//! Two decks mixed sample by sample: gapless hand-over, equal-power crossfade, then the Fx chain.
//! `render` runs inside the audio callback: no locks, no blocking (unless `offline`).

use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};

use crate::deck::{DeckCmd, DeckFeed, DeckMsg};
use crate::dsp::{Fx, FxSettings};

pub enum Cmd {
    /// Replace whatever plays now.
    Play(DeckFeed),
    /// Plays after the current track: gapless, or crossfaded when a crossfade is set.
    Queue(DeckFeed),
    /// Drop the queued track: it is no longer the one that follows.
    Unqueue,
    Pause(bool),
    Seek(f64),
    /// Start the queued track now (the "next" button).
    Skip,
    CrossfadeSecs(f32),
    Fx(FxSettings),
    /// Output gain, 0..=1, applied after the Fx chain.
    Volume(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Seconds into the playing track, ~10 times a second.
    Position(f64),
    /// The queued track took over.
    Advanced,
    /// The track ended with nothing queued.
    Ended,
    Error(String),
}

struct Deck {
    feed: DeckFeed,
    cur: Vec<f32>,
    off: usize,
    frames: u64,
    ended: bool,
    seeking: bool,
}

enum Frame {
    Sample([f32; 2]),
    /// Decoder behind (or a seek in flight): play silence, do not advance.
    Starved,
    End,
}

impl Deck {
    fn new(feed: DeckFeed) -> Deck {
        let frames = feed.start_frame;
        Deck { feed, cur: Vec::new(), off: 0, frames, ended: false, seeking: false }
    }

    fn remaining(&self) -> Option<u64> {
        self.feed.duration_frames.map(|d| d.saturating_sub(self.frames))
    }

    fn next(&mut self, offline: bool, events: &Sender<Event>) -> Frame {
        while self.off >= self.cur.len() {
            if self.ended {
                return Frame::End;
            }
            let msg = if offline {
                self.feed.rx.recv_timeout(Duration::from_secs(10)).ok()
            } else {
                self.feed.rx.try_recv().ok()
            };
            match msg {
                // ponytail: the old Vec is freed on the audio thread; recycle buffers if profiling shows it.
                Some(DeckMsg::Pcm(pcm)) if !self.seeking => {
                    self.cur = pcm;
                    self.off = 0;
                }
                Some(DeckMsg::Pcm(_)) => {}
                Some(DeckMsg::Seeked(frame)) => {
                    self.seeking = false;
                    self.ended = false;
                    self.frames = frame;
                }
                Some(DeckMsg::End) if !self.seeking => self.ended = true,
                Some(DeckMsg::End) => {}
                Some(DeckMsg::Error(e)) => {
                    events.try_send(Event::Error(e)).ok();
                    self.ended = true;
                }
                None if offline => self.ended = true,
                None => return Frame::Starved,
            }
        }
        let f = [self.cur[self.off], self.cur[self.off + 1]];
        self.off += 2;
        self.frames += 1;
        Frame::Sample(f)
    }
}

pub struct Mixer {
    rate: u32,
    cmds: Receiver<Cmd>,
    events: Sender<Event>,
    active: Option<Deck>,
    next: Option<Deck>,
    paused: bool,
    crossfade: u64,
    /// Frames into the running crossfade, or None.
    fading: Option<u64>,
    fx: Fx,
    since_position: u32,
    volume: f32,
    /// For WAV rendering: wait for the decoder instead of playing silence.
    pub offline: bool,
}

impl Mixer {
    pub fn new(rate: u32, cmds: Receiver<Cmd>, events: Sender<Event>) -> Mixer {
        Mixer {
            rate,
            cmds,
            events,
            active: None,
            next: None,
            paused: false,
            crossfade: 0,
            fading: None,
            fx: Fx::new(rate),
            since_position: 0,
            volume: 1.0,
            offline: false,
        }
    }

    fn apply(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play(feed) => {
                self.active = Some(Deck::new(feed));
                self.fading = None;
            }
            Cmd::Queue(feed) => self.next = Some(Deck::new(feed)),
            Cmd::Unqueue => {
                self.next = None;
                self.fading = None;
            }
            Cmd::Pause(p) => self.paused = p,
            Cmd::Seek(secs) => {
                if let Some(d) = self.active.as_mut() {
                    d.seeking = true;
                    d.cur.clear();
                    d.off = 0;
                    d.feed.ctl.send(DeckCmd::Seek(secs)).ok();
                }
                self.fading = None;
            }
            Cmd::Skip => self.advance(),
            Cmd::CrossfadeSecs(s) => self.crossfade = (s.max(0.0) * self.rate as f32) as u64,
            Cmd::Fx(s) => self.fx.set(s),
            Cmd::Volume(v) => self.volume = v.clamp(0.0, 1.0),
        }
    }

    fn advance(&mut self) {
        self.active = self.next.take();
        self.fading = None;
        let e = if self.active.is_some() { Event::Advanced } else { Event::Ended };
        self.events.try_send(e).ok();
    }

    /// Fills interleaved stereo `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        while let Ok(cmd) = self.cmds.try_recv() {
            self.apply(cmd);
        }
        for frame in out.as_chunks_mut::<2>().0 {
            let [l, r] = if self.paused { [0.0; 2] } else { self.mix_frame() };
            frame[0] = l;
            frame[1] = r;
        }
        self.fx.run(out);
        if self.volume < 1.0 {
            out.iter_mut().for_each(|s| *s *= self.volume);
        }
        self.since_position += (out.len() / 2) as u32;
        if self.since_position >= self.rate / 10 {
            self.since_position = 0;
            // Positions leave the last quarter of a bounded channel free, so when the app falls
            // behind (window hidden, UI busy) Advanced and Ended still get through.
            let room = self.events.capacity().is_none_or(|c| self.events.len() < c * 3 / 4);
            if let Some(d) = self.active.as_ref().filter(|_| room) {
                self.events.try_send(Event::Position(d.frames as f64 / self.rate as f64)).ok();
            }
        }
    }

    fn mix_frame(&mut self) -> [f32; 2] {
        let offline = self.offline;
        let Some(a) = self.active.as_mut() else { return [0.0; 2] };
        if self.fading.is_none() && self.crossfade > 0 && self.next.is_some() && a.remaining().is_some_and(|r| r <= self.crossfade) {
            self.fading = Some(0);
        }
        let fa = a.next(offline, &self.events);
        let Some(pos) = self.fading else {
            return match fa {
                Frame::Sample(s) => s,
                Frame::Starved => [0.0; 2],
                Frame::End => {
                    self.advance();
                    // Gapless: the next track's first frame fills this same output frame.
                    match self.active.as_mut().map(|b| b.next(offline, &self.events)) {
                        Some(Frame::Sample(s)) => s,
                        _ => [0.0; 2],
                    }
                }
            };
        };
        let t = (pos as f32 / self.crossfade as f32).min(1.0);
        let (ga, gb) = ((t * std::f32::consts::FRAC_PI_2).cos(), (t * std::f32::consts::FRAC_PI_2).sin());
        let b = self.next.as_mut().expect("fading implies a queued deck").next(offline, &self.events);
        let sa = if let Frame::Sample(s) = fa { s } else { [0.0; 2] };
        let sb = if let Frame::Sample(s) = b { s } else { [0.0; 2] };
        self.fading = Some(pos + 1);
        if pos + 1 >= self.crossfade || matches!(fa, Frame::End) {
            self.advance();
        }
        [sa[0] * ga + sb[0] * gb, sa[1] * ga + sb[1] * gb]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::{bounded, unbounded};

    /// A deck fed from memory: `pcm` split into `chunk`-frame messages, then End.
    fn feed(pcm: Vec<f32>, chunk: usize) -> DeckFeed {
        let (tx, rx) = bounded(1024);
        for c in pcm.chunks(chunk * 2) {
            tx.send(DeckMsg::Pcm(c.to_vec())).unwrap();
        }
        tx.send(DeckMsg::End).unwrap();
        let frames = (pcm.len() / 2) as u64;
        let (ctl, _cmds) = unbounded();
        DeckFeed { rx, ctl, duration_frames: Some(frames), start_frame: 0 }
    }

    fn ramp(from: usize, n: usize) -> Vec<f32> {
        (from..from + n).flat_map(|i| [i as f32, -(i as f32)]).collect()
    }

    fn mixer() -> (Mixer, Sender<Cmd>, Receiver<Event>) {
        let (ctx, crx) = unbounded();
        let (etx, erx) = unbounded();
        let mut m = Mixer::new(48000, crx, etx);
        m.offline = true;
        (m, ctx, erx)
    }

    #[test]
    fn gapless_join_is_sample_exact() {
        let (mut m, cmd, events) = mixer();
        // One continuous ramp split across two tracks with odd chunk sizes.
        cmd.send(Cmd::Play(feed(ramp(0, 1000), 333))).unwrap();
        cmd.send(Cmd::Queue(feed(ramp(1000, 1000), 77))).unwrap();
        let mut out = vec![0.0; 2 * 1500];
        m.render(&mut out);
        assert_eq!(out, ramp(0, 1500));
        assert!(events.try_iter().any(|e| e == Event::Advanced));
    }

    #[test]
    fn crossfade_is_equal_power() {
        let (mut m, cmd, _events) = mixer();
        let rate = 48000;
        cmd.send(Cmd::CrossfadeSecs(1.0)).unwrap();
        cmd.send(Cmd::Play(feed(vec![1.0; 2 * rate * 2], 4096))).unwrap();
        cmd.send(Cmd::Queue(feed(vec![0.0; 2 * rate * 2], 4096))).unwrap();
        let mut out = vec![0.0; 2 * rate * 2];
        m.render(&mut out);
        // The fade starts 1 s before A's end: at its midpoint A's gain is cos(pi/4).
        let mid = out[2 * (rate + rate / 2)];
        assert!((mid - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "{mid}");
        assert_eq!(out[0], 1.0);
        assert!(out[2 * (2 * rate - 1)].abs() < 1e-3);
    }

    #[test]
    fn volume_scales_the_output() {
        let (mut m, cmd, _events) = mixer();
        cmd.send(Cmd::Play(feed(ramp(1, 100), 50))).unwrap();
        cmd.send(Cmd::Volume(0.5)).unwrap();
        let mut out = vec![0.0; 20];
        m.render(&mut out);
        let want: Vec<f32> = ramp(1, 10).iter().map(|v| v * 0.5).collect();
        assert_eq!(out, want);
    }

    #[test]
    fn pause_outputs_silence_without_advancing() {
        let (mut m, cmd, _events) = mixer();
        cmd.send(Cmd::Play(feed(ramp(1, 100), 50))).unwrap();
        cmd.send(Cmd::Pause(true)).unwrap();
        let mut out = vec![9.0; 20];
        m.render(&mut out);
        assert!(out.iter().all(|&v| v == 0.0));
        cmd.send(Cmd::Pause(false)).unwrap();
        m.render(&mut out);
        assert_eq!(out, ramp(1, 10));
    }

    #[test]
    fn unqueued_track_does_not_play() {
        let (mut m, cmd, events) = mixer();
        cmd.send(Cmd::Play(feed(ramp(0, 10), 10))).unwrap();
        cmd.send(Cmd::Queue(feed(ramp(100, 10), 10))).unwrap();
        cmd.send(Cmd::Unqueue).unwrap();
        let mut out = vec![0.0; 40];
        m.render(&mut out);
        assert_eq!(out[20..], [0.0; 20]);
        assert!(events.try_iter().any(|e| e == Event::Ended));
    }

    #[test]
    fn ended_gets_through_when_positions_pile_up() {
        let (ctx, crx) = unbounded();
        let (etx, events) = bounded(8);
        let mut m = Mixer::new(48000, crx, etx);
        m.offline = true;
        // Two seconds: twenty position reports, more than the channel holds unread.
        ctx.send(Cmd::Play(feed(vec![0.5; 2 * 96000], 4800))).unwrap();
        let mut out = vec![0.0; 2 * 4800];
        for _ in 0..25 {
            m.render(&mut out);
        }
        assert!(events.try_iter().any(|e| e == Event::Ended));
    }

    #[test]
    fn end_without_queue_reports_ended() {
        let (mut m, cmd, events) = mixer();
        cmd.send(Cmd::Play(feed(ramp(0, 10), 10))).unwrap();
        let mut out = vec![0.0; 40];
        m.render(&mut out);
        assert!(events.try_iter().any(|e| e == Event::Ended));
    }
}
