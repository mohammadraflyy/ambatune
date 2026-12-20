//! One decoder thread per track: source -> demux/decode -> resample -> bounded channel of PCM.

use std::path::PathBuf;
use std::time::Duration;

use crossbeam_channel::{Receiver, SendTimeoutError, Sender, bounded, unbounded};

use crate::decode::Track;
use crate::resample::Resampler;
use crate::source::HttpRangeSource;

pub enum Input {
    /// A `/tracks/{id}/stream` URL (or any server answering byte ranges).
    Url(String),
    File(PathBuf),
}

pub struct Media {
    pub input: Input,
    /// "webm" or "m4a": the server's `container`, a probe hint only.
    pub ext: Option<String>,
}

pub enum DeckMsg {
    /// Interleaved stereo at the device rate.
    Pcm(Vec<f32>),
    /// Everything before this was from before a seek; playback resumes at this frame.
    Seeked(u64),
    End,
    Error(String),
}

pub enum DeckCmd {
    Seek(f64),
}

/// The mixer's end of a running decoder thread.
pub struct DeckFeed {
    pub rx: Receiver<DeckMsg>,
    pub ctl: Sender<DeckCmd>,
    /// Track length in device frames, when the container states it.
    pub duration_frames: Option<u64>,
    pub start_frame: u64,
}

/// ~85 ms per message at 48 kHz; 24 messages keep ~2 s decoded ahead.
const BATCH_FRAMES: usize = 4096;
const QUEUE: usize = 24;

/// Opens `media` (errors surface here, before any audio plays) and starts decoding from `from_secs`.
pub fn spawn(media: &Media, out_rate: u32, from_secs: f64) -> Result<DeckFeed, String> {
    let source: Box<dyn symphonia::core::io::MediaSource> = match &media.input {
        Input::Url(url) => Box::new(HttpRangeSource::open(url).map_err(|e| e.to_string())?),
        Input::File(path) => Box::new(std::fs::File::open(path).map_err(|e| e.to_string())?),
    };
    let mut track = Track::open(source, media.ext.as_deref())?;
    let start = if from_secs > 0.0 { track.seek(from_secs)? } else { 0.0 };
    let mut resampler = Resampler::new(track.sample_rate, out_rate)?;
    let duration_frames = track.duration_secs.map(|d| (d * out_rate as f64) as u64);
    let (tx, rx) = bounded(QUEUE);
    let (ctl, cmds) = unbounded();
    std::thread::Builder::new()
        .name("audio-deck".into())
        .spawn(move || run(&mut track, &mut resampler, out_rate, &tx, &cmds))
        .map_err(|e| e.to_string())?;
    Ok(DeckFeed { rx, ctl, duration_frames, start_frame: (start * out_rate as f64) as u64 })
}

fn run(track: &mut Track, rs: &mut Resampler, out_rate: u32, tx: &Sender<DeckMsg>, cmds: &Receiver<DeckCmd>) {
    let mut decoded = Vec::new();
    let mut batch = Vec::with_capacity(BATCH_FRAMES * 2 * 2);
    let mut ended = false;
    loop {
        // Parked after the end, only a seek (or the mixer dropping the deck) wakes the thread.
        let cmd = if ended {
            match cmds.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => return,
            }
        } else {
            cmds.try_recv().ok()
        };
        if let Some(DeckCmd::Seek(secs)) = cmd {
            batch.clear();
            rs.reset();
            ended = false;
            let msg = match track.seek(secs) {
                Ok(at) => DeckMsg::Seeked((at * out_rate as f64) as u64),
                Err(e) => DeckMsg::Error(e),
            };
            if tx.send(msg).is_err() {
                return;
            }
        }
        decoded.clear();
        let more = match track.decode_into(&mut decoded) {
            Ok(more) => more,
            Err(e) => {
                tx.send(DeckMsg::Error(e)).ok();
                return;
            }
        };
        let step = if more { rs.process(&decoded, &mut batch) } else { rs.flush(&mut batch) };
        if let Err(e) = step {
            tx.send(DeckMsg::Error(e)).ok();
            return;
        }
        if batch.len() >= BATCH_FRAMES * 2 || !more {
            let mut msg = DeckMsg::Pcm(std::mem::take(&mut batch));
            // Wait for room, but keep answering seeks so a full queue never blocks one.
            loop {
                match tx.send_timeout(msg, Duration::from_millis(20)) {
                    Ok(()) => break,
                    Err(SendTimeoutError::Timeout(m)) if cmds.is_empty() => msg = m,
                    Err(SendTimeoutError::Timeout(_)) => break,
                    Err(SendTimeoutError::Disconnected(_)) => return,
                }
            }
        }
        if !more {
            if tx.send(DeckMsg::End).is_err() {
                return;
            }
            ended = true;
        }
    }
}
