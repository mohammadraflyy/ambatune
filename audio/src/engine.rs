//! The public handle: owns the output (a cpal stream, or a WAV file for tests) and sends
//! commands to the mixer running inside it.

use std::path::{Path, PathBuf};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};

use crate::deck::{self, DeckFeed, Media};
use crate::dsp::FxSettings;
use crate::mixer::{Cmd, Event, Mixer};

enum Output {
    Device { _stream: cpal::Stream },
    /// The mixer waits here until `render_wav` drives it.
    Wav(Box<Mixer>, PathBuf),
}

pub struct Engine {
    cmd: Sender<Cmd>,
    pub events: Receiver<Event>,
    /// The device (or WAV) sample rate every deck is resampled to.
    pub rate: u32,
    out: Option<Output>,
}

impl Engine {
    /// Opens the default output device in shared mode at its own rate.
    pub fn start_device() -> Result<Engine, String> {
        let device = cpal::default_host().default_output_device().ok_or("no output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = config.sample_rate();
        let (cmd, mixer, events) = channels(rate);
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config.into(), mixer),
            SampleFormat::I16 => build::<i16>(&device, config.into(), mixer),
            SampleFormat::I32 => build::<i32>(&device, config.into(), mixer),
            other => Err(format!("unsupported device sample format {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Engine { cmd, events, rate, out: Some(Output::Device { _stream: stream }) })
    }

    /// Renders to a 32-bit float stereo WAV instead of a device, as fast as decoding allows.
    pub fn start_wav(path: &Path, rate: u32) -> Engine {
        let (cmd, mut mixer, events) = channels(rate);
        mixer.offline = true;
        Engine { cmd, events, rate, out: Some(Output::Wav(Box::new(mixer), path.to_path_buf())) }
    }

    /// Writes `secs` of output to the WAV given to `start_wav`.
    pub fn render_wav(&mut self, secs: f64) -> Result<(), String> {
        let Some(Output::Wav(mixer, path)) = self.out.as_mut() else {
            return Err("not a WAV engine".into());
        };
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: self.rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
        let mut buf = vec![0.0f32; 2 * 1024];
        let mut left = (secs * self.rate as f64) as usize;
        while left > 0 {
            let n = left.min(1024);
            mixer.render(&mut buf[..n * 2]);
            for &s in &buf[..n * 2] {
                w.write_sample(s).map_err(|e| e.to_string())?;
            }
            left -= n;
        }
        w.finalize().map_err(|e| e.to_string())
    }

    /// Opens `media` and plays it from `from_secs`, replacing the current track.
    pub fn play(&self, media: &Media, from_secs: f64) -> Result<Option<f64>, String> {
        let feed = deck::spawn(media, self.rate, from_secs)?;
        let secs = feed.duration_frames.map(|f| f as f64 / self.rate as f64);
        self.send(Cmd::Play(feed));
        Ok(secs)
    }

    /// Pre-decodes `media` so it starts gapless (or crossfaded) when the current track ends.
    pub fn queue(&self, media: &Media) -> Result<(), String> {
        self.send(Cmd::Queue(deck::spawn(media, self.rate, 0.0)?));
        Ok(())
    }

    /// Replaces the current track with a deck opened elsewhere (`deck::spawn` blocks on the network,
    /// so the app opens decks on a worker thread and hands them over here).
    pub fn play_feed(&self, feed: DeckFeed) {
        self.send(Cmd::Play(feed));
    }

    pub fn queue_feed(&self, feed: DeckFeed) {
        self.send(Cmd::Queue(feed));
    }

    pub fn unqueue(&self) {
        self.send(Cmd::Unqueue);
    }

    pub fn set_volume(&self, v: f32) {
        self.send(Cmd::Volume(v));
    }

    pub fn pause(&self, paused: bool) {
        self.send(Cmd::Pause(paused));
    }
    pub fn seek(&self, secs: f64) {
        self.send(Cmd::Seek(secs));
    }
    pub fn skip(&self) {
        self.send(Cmd::Skip);
    }
    pub fn set_crossfade(&self, secs: f32) {
        self.send(Cmd::CrossfadeSecs(secs));
    }
    pub fn set_fx(&self, fx: FxSettings) {
        self.send(Cmd::Fx(fx));
    }

    fn send(&self, cmd: Cmd) {
        // The mixer lives as long as `self.out`, so the receiver cannot be gone.
        self.cmd.send(cmd).expect("mixer alive");
    }
}

fn channels(rate: u32) -> (Sender<Cmd>, Mixer, Receiver<Event>) {
    let (cmd, cmds) = unbounded();
    let (etx, events) = bounded(256);
    (cmd, Mixer::new(rate, cmds, etx), events)
}

fn build<T>(device: &cpal::Device, config: cpal::StreamConfig, mut mixer: Mixer) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    // Sized for the largest WASAPI period seen in practice; render() never allocates.
    let mut stereo = vec![0.0f32; 2 * 8192];
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let frames = (data.len() / channels).min(stereo.len() / 2);
                mixer.render(&mut stereo[..frames * 2]);
                for (i, out) in data.chunks_exact_mut(channels).take(frames).enumerate() {
                    for (c, s) in out.iter_mut().enumerate() {
                        let v = if c < 2 { stereo[i * 2 + c] } else { 0.0 };
                        *s = T::from_sample(v);
                    }
                }
            },
            |e| eprintln!("audio output error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}
