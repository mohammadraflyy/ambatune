//! The Sound Enhancer chain from client/ui/audiofx.js as plain functions over interleaved stereo:
//! bass shelf -> 6-band EQ -> mid/side width -> crossfeed -> compressor + makeup -> limiter.

use std::f64::consts::PI;

/// Band centres from audiofx.js: low shelf, four peaking bands (Q 1), high shelf.
pub const BANDS: [f64; 6] = [60.0, 150.0, 400.0, 1000.0, 2400.0, 15000.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Normalize {
    Off,
    Normal,
    Night,
}

/// Resolved parameters, as `resolve()` in audiofx.js produces them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxSettings {
    pub eq_db: [f32; 6],
    pub bass_db: f32,
    /// 0..1; the side signal is scaled by 1 + spatial.
    pub spatial: f32,
    pub crossfeed: bool,
    pub normalize: Normalize,
}

impl FxSettings {
    pub const OFF: FxSettings =
        FxSettings { eq_db: [0.0; 6], bass_db: 0.0, spatial: 0.0, crossfeed: false, normalize: Normalize::Off };

    pub fn active(&self) -> bool {
        *self != FxSettings::OFF
    }
}

/// RBJ Audio EQ Cookbook biquad, direct form I, one state pair per channel.
#[derive(Clone, Debug)]
pub struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [[f64; 2]; 2],
    y: [[f64; 2]; 2],
}

impl Biquad {
    fn new(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Biquad {
        Biquad { b: [b0 / a0, b1 / a0, b2 / a0], a: [a1 / a0, a2 / a0], x: [[0.0; 2]; 2], y: [[0.0; 2]; 2] }
    }

    fn w0(rate: f64, hz: f64) -> (f64, f64) {
        let w0 = 2.0 * PI * hz / rate;
        (w0.cos(), w0.sin())
    }

    pub fn peaking(rate: f64, hz: f64, q: f64, db: f64) -> Biquad {
        let a = 10f64.powf(db / 40.0);
        let (cos, sin) = Self::w0(rate, hz);
        let alpha = sin / (2.0 * q);
        Biquad::new(1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a)
    }

    /// Shelf slope S = 1, as Web Audio uses.
    pub fn low_shelf(rate: f64, hz: f64, db: f64) -> Biquad {
        let a = 10f64.powf(db / 40.0);
        let (cos, sin) = Self::w0(rate, hz);
        let k = 2.0 * a.sqrt() * sin / 2.0 * 2f64.sqrt();
        Biquad::new(
            a * ((a + 1.0) - (a - 1.0) * cos + k),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
            a * ((a + 1.0) - (a - 1.0) * cos - k),
            (a + 1.0) + (a - 1.0) * cos + k,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos),
            (a + 1.0) + (a - 1.0) * cos - k,
        )
    }

    pub fn high_shelf(rate: f64, hz: f64, db: f64) -> Biquad {
        let a = 10f64.powf(db / 40.0);
        let (cos, sin) = Self::w0(rate, hz);
        let k = 2.0 * a.sqrt() * sin / 2.0 * 2f64.sqrt();
        Biquad::new(
            a * ((a + 1.0) + (a - 1.0) * cos + k),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
            a * ((a + 1.0) + (a - 1.0) * cos - k),
            (a + 1.0) - (a - 1.0) * cos + k,
            2.0 * ((a - 1.0) - (a + 1.0) * cos),
            (a + 1.0) - (a - 1.0) * cos - k,
        )
    }

    pub fn low_pass(rate: f64, hz: f64, q: f64) -> Biquad {
        let (cos, sin) = Self::w0(rate, hz);
        let alpha = sin / (2.0 * q);
        Biquad::new((1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha)
    }

    pub fn run(&mut self, ch: usize, x: f32) -> f32 {
        let x = x as f64;
        let [x1, x2] = self.x[ch];
        let [y1, y2] = self.y[ch];
        let y = self.b[0] * x + self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2;
        self.x[ch] = [x, x1];
        self.y[ch] = [y, y1];
        y as f32
    }

    /// New coefficients, same history, so a setting change mid-song does not click.
    fn retune(&mut self, other: Biquad) {
        self.b = other.b;
        self.a = other.a;
    }
}

/// Mid/side width: side scaled by `1 + amount`.
pub fn widen(buf: &mut [f32], amount: f32) {
    for f in buf.as_chunks_mut::<2>().0 {
        let mid = (f[0] + f[1]) * 0.5;
        let side = (f[0] - f[1]) * 0.5 * (1.0 + amount);
        f[0] = mid + side;
        f[1] = mid - side;
    }
}

/// Each ear also hears the other channel through a 700 Hz low-pass at 0.355, as in audiofx.js.
pub struct Crossfeed {
    lp: Biquad,
}

pub const CROSS: f32 = 0.355;

impl Crossfeed {
    pub fn new(rate: f64) -> Crossfeed {
        Crossfeed { lp: Biquad::low_pass(rate, 700.0, std::f64::consts::FRAC_1_SQRT_2) }
    }

    pub fn run(&mut self, buf: &mut [f32]) {
        let direct = 1.0 / (1.0 + CROSS);
        for f in buf.as_chunks_mut::<2>().0 {
            let (l, r) = (f[0], f[1]);
            let to_r = self.lp.run(0, l) * CROSS;
            let to_l = self.lp.run(1, r) * CROSS;
            f[0] = l * direct + to_l;
            f[1] = r * direct + to_r;
        }
    }
}

/// Feed-forward peak compressor (hard knee) with linear makeup gain.
pub struct Compressor {
    threshold_db: f32,
    ratio: f32,
    makeup: f32,
    attack: f32,
    release: f32,
    env_db: f32,
}

fn coef(rate: f64, secs: f64) -> f32 {
    (-1.0 / (rate * secs)).exp() as f32
}

impl Compressor {
    /// (threshold dB, ratio, makeup) per mode, from audiofx.js; attack/release are Web Audio's defaults.
    pub fn new(rate: f64, mode: Normalize) -> Compressor {
        let (threshold_db, ratio, makeup) = match mode {
            Normalize::Off => (0.0, 1.0, 1.0),
            Normalize::Normal => (-24.0, 3.0, 1.6),
            Normalize::Night => (-36.0, 8.0, 1.2),
        };
        Compressor { threshold_db, ratio, makeup, attack: coef(rate, 0.003), release: coef(rate, 0.25), env_db: -120.0 }
    }

    pub fn run(&mut self, buf: &mut [f32]) {
        if self.ratio == 1.0 {
            return;
        }
        for f in buf.as_chunks_mut::<2>().0 {
            let peak = f[0].abs().max(f[1].abs()).max(1e-6);
            let db = 20.0 * peak.log10();
            let c = if db > self.env_db { self.attack } else { self.release };
            self.env_db = c * self.env_db + (1.0 - c) * db;
            let over = (self.env_db - self.threshold_db).max(0.0);
            let gain = 10f32.powf(-over * (1.0 - 1.0 / self.ratio) / 20.0) * self.makeup;
            f[0] *= gain;
            f[1] *= gain;
        }
    }
}

/// Look-ahead peak limiter: the signal is delayed by `look` frames while the gain already
/// follows the loudest frame inside that window, so peaks above the ceiling never get out.
pub struct Limiter {
    ceiling: f32,
    release: f32,
    gain: f32,
    delay: Vec<[f32; 2]>,
    peaks: Vec<f32>,
    pos: usize,
}

impl Limiter {
    /// Ceiling -1 dBFS, 2 ms look-ahead, 100 ms release, from the audiofx.js limiter node.
    pub fn new(rate: f64) -> Limiter {
        let look = (rate * 0.002).round() as usize;
        Limiter {
            ceiling: 10f32.powf(-1.0 / 20.0),
            release: coef(rate, 0.1),
            gain: 1.0,
            delay: vec![[0.0; 2]; look],
            peaks: vec![0.0; look],
            pos: 0,
        }
    }

    pub fn run(&mut self, buf: &mut [f32]) {
        for f in buf.as_chunks_mut::<2>().0 {
            let out = self.delay[self.pos];
            self.delay[self.pos] = [f[0], f[1]];
            self.peaks[self.pos] = f[0].abs().max(f[1].abs());
            self.pos = (self.pos + 1) % self.delay.len();
            // ponytail: O(look) max per frame (96 at 48 kHz); a monotonic deque if profiling says so.
            let peak = self.peaks.iter().copied().fold(0.0, f32::max);
            let target = if peak > self.ceiling { self.ceiling / peak } else { 1.0 };
            self.gain = if target < self.gain { target } else { self.release * self.gain + (1.0 - self.release) * target };
            f[0] = out[0] * self.gain;
            f[1] = out[1] * self.gain;
        }
    }
}

/// The whole chain for one output stream; `OFF` settings bypass it untouched.
pub struct Fx {
    rate: f64,
    settings: FxSettings,
    bass: Biquad,
    eq: [Biquad; 6],
    crossfeed: Crossfeed,
    comp: Compressor,
    limiter: Limiter,
}

impl Fx {
    pub fn new(rate: u32) -> Fx {
        let rate = rate as f64;
        let mut fx = Fx {
            rate,
            settings: FxSettings::OFF,
            bass: Biquad::low_shelf(rate, 100.0, 0.0),
            eq: std::array::from_fn(|i| Self::band(rate, i, 0.0)),
            crossfeed: Crossfeed::new(rate),
            comp: Compressor::new(rate, Normalize::Off),
            limiter: Limiter::new(rate),
        };
        fx.set(FxSettings::OFF);
        fx
    }

    fn band(rate: f64, i: usize, db: f64) -> Biquad {
        match i {
            0 => Biquad::low_shelf(rate, BANDS[0], db),
            5 => Biquad::high_shelf(rate, BANDS[5], db),
            _ => Biquad::peaking(rate, BANDS[i], 1.0, db),
        }
    }

    pub fn set(&mut self, s: FxSettings) {
        self.bass.retune(Biquad::low_shelf(self.rate, 100.0, s.bass_db as f64));
        for (i, band) in self.eq.iter_mut().enumerate() {
            band.retune(Self::band(self.rate, i, s.eq_db[i] as f64));
        }
        if s.normalize != self.settings.normalize {
            self.comp = Compressor::new(self.rate, s.normalize);
        }
        self.settings = s;
    }

    pub fn run(&mut self, buf: &mut [f32]) {
        let s = self.settings;
        if !s.active() {
            return;
        }
        for f in buf.as_chunks_mut::<2>().0 {
            for (ch, x) in f.iter_mut().enumerate() {
                let mut v = self.bass.run(ch, *x);
                for band in &mut self.eq {
                    v = band.run(ch, v);
                }
                *x = v;
            }
        }
        widen(buf, s.spatial);
        if s.crossfeed {
            self.crossfeed.run(buf);
        }
        self.comp.run(buf);
        self.limiter.run(buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48000.0;

    fn sine(hz: f64, amp: f32, secs: f64) -> Vec<f32> {
        (0..(RATE * secs) as usize)
            .flat_map(|i| {
                let v = (2.0 * PI * hz * i as f64 / RATE).sin() as f32 * amp;
                [v, v]
            })
            .collect()
    }

    /// RMS of the left channel, skipping the first 0.1 s of filter settling.
    fn rms(buf: &[f32]) -> f64 {
        let skip = (RATE * 0.1) as usize;
        let left: Vec<f64> = buf.iter().step_by(2).skip(skip).map(|&v| v as f64).collect();
        (left.iter().map(|v| v * v).sum::<f64>() / left.len() as f64).sqrt()
    }

    fn gain_db(mut f: Biquad, hz: f64) -> f64 {
        let input = sine(hz, 0.25, 1.0);
        let mut out = input.clone();
        for fr in out.as_chunks_mut::<2>().0 {
            fr[0] = f.run(0, fr[0]);
            fr[1] = f.run(1, fr[1]);
        }
        20.0 * (rms(&out) / rms(&input)).log10()
    }

    #[test]
    fn peaking_boosts_its_centre_and_leaves_far_bands() {
        let g = gain_db(Biquad::peaking(RATE, 1000.0, 1.0, 6.0), 1000.0);
        assert!((g - 6.0).abs() <= 0.5, "centre gain {g} dB");
        let g = gain_db(Biquad::peaking(RATE, 1000.0, 1.0, 6.0), 50.0);
        assert!(g.abs() <= 0.5, "50 Hz gain {g} dB");
    }

    #[test]
    fn shelves_boost_their_side_only() {
        assert!(gain_db(Biquad::low_shelf(RATE, 60.0, 6.0), 20.0) > 4.5);
        assert!(gain_db(Biquad::low_shelf(RATE, 60.0, 6.0), 5000.0).abs() <= 0.2);
        assert!(gain_db(Biquad::high_shelf(RATE, 15000.0, 6.0), 20000.0) > 4.5);
        assert!(gain_db(Biquad::high_shelf(RATE, 15000.0, 6.0), 200.0).abs() <= 0.2);
    }

    #[test]
    fn low_pass_cuts_above_cutoff() {
        assert!(gain_db(Biquad::low_pass(RATE, 700.0, std::f64::consts::FRAC_1_SQRT_2), 7000.0) < -35.0);
        assert!(gain_db(Biquad::low_pass(RATE, 700.0, std::f64::consts::FRAC_1_SQRT_2), 70.0).abs() <= 0.2);
    }

    #[test]
    fn widen_keeps_mono_and_scales_side() {
        let mut mono = vec![0.5, 0.5, -0.25, -0.25];
        widen(&mut mono, 1.0);
        assert_eq!(mono, vec![0.5, 0.5, -0.25, -0.25]);
        let mut side = vec![0.5, -0.5];
        widen(&mut side, 0.6);
        assert!((side[0] - 0.8).abs() < 1e-6 && (side[1] + 0.8).abs() < 1e-6);
    }

    #[test]
    fn crossfeed_leaks_low_left_into_right() {
        let mut buf: Vec<f32> = sine(100.0, 0.5, 1.0).chunks(2).flat_map(|f| [f[0], 0.0]).collect();
        let input_rms = rms(&buf);
        Crossfeed::new(RATE).run(&mut buf);
        let right: Vec<f32> = buf.chunks(2).flat_map(|f| [f[1], f[1]]).collect();
        let left: Vec<f32> = buf.chunks(2).flat_map(|f| [f[0], f[0]]).collect();
        assert!((rms(&right) / input_rms - CROSS as f64).abs() < 0.02);
        assert!((rms(&left) / input_rms - 1.0 / (1.0 + CROSS as f64)).abs() < 0.01);
    }

    #[test]
    fn limiter_holds_the_ceiling_and_passes_quiet_audio() {
        let mut loud = sine(440.0, 2.0, 0.5);
        Limiter::new(RATE).run(&mut loud);
        let peak = loud.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak <= 10f32.powf(-1.0 / 20.0) + 1e-4, "peak {peak}");

        let quiet = sine(440.0, 0.1, 0.5);
        let mut out = quiet.clone();
        Limiter::new(RATE).run(&mut out);
        let look = (RATE * 0.002).round() as usize * 2;
        assert_eq!(&out[look..], &quiet[..quiet.len() - look]);
    }

    #[test]
    fn compressor_night_reduces_dynamic_range() {
        let mut loud = sine(440.0, 0.9, 0.5);
        let mut soft = sine(440.0, 0.05, 0.5);
        let before = rms(&loud) / rms(&soft);
        let mut c = Compressor::new(RATE, Normalize::Night);
        c.run(&mut loud);
        let mut c = Compressor::new(RATE, Normalize::Night);
        c.run(&mut soft);
        assert!(rms(&loud) / rms(&soft) < before / 2.0);
    }

    #[test]
    fn off_is_bit_exact_bypass() {
        let input = sine(1000.0, 0.7, 0.2);
        let mut out = input.clone();
        let mut fx = Fx::new(48000);
        fx.run(&mut out);
        assert_eq!(out, input);
    }

    #[test]
    fn eq_preset_applies_through_the_chain() {
        let mut fx = Fx::new(48000);
        fx.set(FxSettings { eq_db: [0.0, 0.0, 0.0, 6.0, 0.0, 0.0], ..FxSettings::OFF });
        let input = sine(1000.0, 0.1, 1.0);
        let mut out = input.clone();
        fx.run(&mut out);
        let g = 20.0 * (rms(&out) / rms(&input)).log10();
        assert!((g - 6.0).abs() <= 0.5, "{g} dB");
    }
}
