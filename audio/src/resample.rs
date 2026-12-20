//! Streaming stereo sample-rate conversion (44.1 kHz AAC to a 48 kHz device and the like).

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler as _};

const CHUNK: usize = 1024;

pub struct Resampler {
    /// None when the rates match: samples pass straight through.
    fft: Option<Fft<f32>>,
    pending: Vec<f32>,
    out_buf: Vec<f32>,
    /// Output frames still to drop: the filter's delay, so a track starts on its first sample.
    delay: usize,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Result<Resampler, String> {
        if from == to {
            return Ok(Resampler { fft: None, pending: Vec::new(), out_buf: Vec::new(), delay: 0 });
        }
        let fft = Fft::<f32>::new(from as usize, to as usize, CHUNK, 2, FixedSync::Input)
            .map_err(|e| e.to_string())?;
        let out_buf = vec![0.0; fft.output_frames_max() * 2];
        let delay = fft.output_delay();
        Ok(Resampler { fft: Some(fft), pending: Vec::new(), out_buf, delay })
    }

    /// Feeds interleaved stereo `input`; appends whatever output is ready to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<(), String> {
        let Some(fft) = self.fft.as_mut() else {
            out.extend_from_slice(input);
            return Ok(());
        };
        self.pending.extend_from_slice(input);
        let mut used = 0;
        while (self.pending.len() - used) / 2 >= fft.input_frames_next() {
            let frames_in = (self.pending.len() - used) / 2;
            let input = InterleavedSlice::new(&self.pending[used..], 2, frames_in).map_err(|e| e.to_string())?;
            let frames_out = self.out_buf.len() / 2;
            let mut output = InterleavedSlice::new_mut(&mut self.out_buf, 2, frames_out).map_err(|e| e.to_string())?;
            let (n_in, n_out) = fft
                .process_into_buffer(&input, &mut output, Some(&Indexing::new()))
                .map_err(|e| e.to_string())?;
            used += n_in * 2;
            let drop = self.delay.min(n_out);
            self.delay -= drop;
            out.extend_from_slice(&self.out_buf[drop * 2..n_out * 2]);
        }
        self.pending.drain(..used);
        Ok(())
    }

    /// Pads the tail with silence so the last input frames come out (end of track).
    pub fn flush(&mut self, out: &mut Vec<f32>) -> Result<(), String> {
        let Some(fft) = self.fft.as_ref() else { return Ok(()) };
        let pad = fft.input_frames_next() * 2 * 2;
        self.process(&vec![0.0; pad], out)
    }

    /// Forgets buffered input after a seek.
    pub fn reset(&mut self) {
        self.pending.clear();
        if let Some(fft) = self.fft.as_mut() {
            fft.reset();
            self.delay = fft.output_delay();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f32, secs: f32) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        (0..n)
            .flat_map(|i| {
                let v = (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.5;
                [v, v]
            })
            .collect()
    }

    fn crossings(left: impl Iterator<Item = f32>) -> usize {
        let mut prev = 0.0f32;
        let mut n = 0;
        for v in left {
            if prev < 0.0 && v >= 0.0 {
                n += 1;
            }
            prev = v;
        }
        n
    }

    #[test]
    fn same_rate_passes_through() {
        let mut r = Resampler::new(48000, 48000).unwrap();
        let input = sine(48000, 1000.0, 0.1);
        let mut out = Vec::new();
        r.process(&input, &mut out).unwrap();
        assert_eq!(out, input);
    }

    #[test]
    fn converts_44k1_to_48k_keeping_pitch() {
        let mut r = Resampler::new(44100, 48000).unwrap();
        let input = sine(44100, 1000.0, 1.0);
        let mut out = Vec::new();
        // Fed in odd-sized pieces like decoder packets.
        for piece in input.chunks(2 * 1023) {
            r.process(piece, &mut out).unwrap();
        }
        r.flush(&mut out).unwrap();
        let frames = out.len() / 2;
        assert!((47000..=50500).contains(&frames), "{frames} frames");
        // 1 kHz for one second: ~1000 rising zero crossings at the new rate too.
        let n = crossings(out.iter().step_by(2).copied().take(48000));
        assert!((995..=1001).contains(&n), "{n} crossings");
    }
}
