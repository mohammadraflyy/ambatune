//! Demux + decode WebM/Opus and MP4/AAC into interleaved stereo f32.

use std::sync::LazyLock;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::{Hint, Probe};
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};
use symphonia_adapter_libopus::OpusDecoder;

static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut r = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut r);
    r.register_audio_decoder::<OpusDecoder>();
    r
});

static PROBE: LazyLock<Probe> = LazyLock::new(|| {
    let mut p = Probe::default();
    symphonia::default::register_enabled_formats(&mut p);
    p
});

pub struct Track {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    pub sample_rate: u32,
    pub duration_secs: Option<f64>,
    /// Frames still to drop after an accurate seek (the demuxer lands on the packet before).
    skip: usize,
    scratch: Vec<f32>,
}

pub fn err(e: Error) -> String {
    e.to_string()
}

impl Track {
    /// `ext` is "webm" or "m4a" (the server's container), used only as a probe hint.
    pub fn open(source: Box<dyn MediaSource>, ext: Option<&str>) -> Result<Track, String> {
        let mss = MediaSourceStream::new(source, Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = ext {
            hint.with_extension(ext);
        }
        let format = PROBE
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(err)?;
        let track = format.default_track(TrackType::Audio).ok_or("no audio track")?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or("no audio codec parameters")?;
        let sample_rate = params.sample_rate.ok_or("unknown sample rate")?;
        let decoder = CODECS
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(err)?;
        // MP4 puts the length on the track; WebM only in the segment info (MediaInfo).
        let info = format.media_info();
        let duration_secs = match (track.time_base, track.duration) {
            (Some(tb), Some(d)) => tb.calc_duration(d),
            _ => info.time_base.zip(info.duration).and_then(|(tb, d)| tb.calc_duration(d)),
        }
        .map(|t| t.as_secs_f64());
        Ok(Track {
            track_id: track.id,
            time_base: track.time_base,
            format,
            decoder,
            sample_rate,
            duration_secs,
            skip: 0,
            scratch: Vec::new(),
        })
    }

    /// Appends the next packet's audio to `out` as interleaved stereo; false at the end of the stream.
    pub fn decode_into(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        loop {
            let Some(packet) = self.format.next_packet().map_err(err)? else {
                return Ok(false);
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let buf = match self.decoder.decode(&packet) {
                Ok(buf) => buf,
                // A corrupt packet is skipped, like every Symphonia player does.
                Err(Error::DecodeError(_)) => continue,
                Err(e) => return Err(err(e)),
            };
            let channels = buf.spec().channels().count();
            buf.copy_to_vec_interleaved(&mut self.scratch);
            let frames = self.scratch.len() / channels.max(1);
            let skip = self.skip.min(frames);
            self.skip -= skip;
            for f in skip..frames {
                let l = self.scratch[f * channels];
                let r = if channels > 1 { self.scratch[f * channels + 1] } else { l };
                out.push(l);
                out.push(r);
            }
            if frames > skip {
                return Ok(true);
            }
        }
    }

    /// Seeks to `secs`; returns the position playback resumes from.
    pub fn seek(&mut self, secs: f64) -> Result<f64, String> {
        let time = Time::try_from_secs_f64(secs.max(0.0)).ok_or("bad seek time")?;
        let to = self
            .format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })
            .map_err(err)?;
        self.decoder.reset();
        let tb = self.time_base.ok_or("track has no time base")?;
        let secs_of = |ts| tb.calc_time(ts).map_or(0.0, |t| t.as_secs_f64());
        let (required, actual) = (secs_of(to.required_ts), secs_of(to.actual_ts));
        self.skip = ((required - actual).max(0.0) * self.sample_rate as f64).round() as usize;
        Ok(required)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real tracks are not committed; AUDIO_FIXTURES names a folder holding t251.webm and t140.m4a.
    fn fixture(name: &str) -> std::fs::File {
        let dir = std::env::var("AUDIO_FIXTURES").expect("set AUDIO_FIXTURES to the fixtures folder");
        std::fs::File::open(std::path::Path::new(&dir).join(name)).expect("fixture file")
    }

    fn decode_seconds(name: &str, ext: &str, secs: f64) -> (u32, usize, Option<f64>) {
        let mut t = Track::open(Box::new(fixture(name)), Some(ext)).unwrap();
        let mut out = Vec::new();
        while (out.len() / 2) < (secs * t.sample_rate as f64) as usize {
            assert!(t.decode_into(&mut out).unwrap(), "stream ended early");
        }
        (t.sample_rate, out.len(), t.duration_secs)
    }

    #[test]
    #[ignore = "needs AUDIO_FIXTURES"]
    fn decodes_opus_webm() {
        let (rate, len, dur) = decode_seconds("t251.webm", "webm", 2.0);
        assert_eq!(rate, 48000);
        assert!(len >= 2 * 96000);
        assert!(dur.unwrap() > 10.0);
    }

    #[test]
    #[ignore = "needs AUDIO_FIXTURES"]
    fn decodes_aac_m4a() {
        let (rate, len, dur) = decode_seconds("t140.m4a", "m4a", 2.0);
        assert_eq!(rate, 44100);
        assert!(len >= 2 * 88200);
        assert!(dur.unwrap() > 10.0);
    }

    #[test]
    #[ignore = "needs AUDIO_FIXTURES"]
    fn seeks_to_the_middle() {
        for (name, ext) in [("t251.webm", "webm"), ("t140.m4a", "m4a")] {
            let mut t = Track::open(Box::new(fixture(name)), Some(ext)).unwrap();
            let half = t.duration_secs.unwrap() / 2.0;
            let at = t.seek(half).unwrap();
            assert!((at - half).abs() < 0.05, "{name}: asked {half}, got {at}");
            let mut out = Vec::new();
            assert!(t.decode_into(&mut out).unwrap());
        }
    }
}
