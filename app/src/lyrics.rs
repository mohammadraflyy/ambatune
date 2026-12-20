//! Synced-lyrics timing (ported from app.js) and the eased scroll the UI thread drives per frame.

use std::time::{Duration, Instant};

use shared::LyricLine;

/// Highlights land slightly early; exactly on the timestamp they read as late.
pub const LEAD: f64 = 0.15;
/// The track glides to a new line in this long (CSS: transition .5s; the plan asks for 450 ms).
pub const GLIDE: Duration = Duration::from_millis(450);
/// After a wheel scroll the view stops following the song for this long.
pub const USER_SCROLL_HOLD: Duration = Duration::from_secs(3);

/// Adds an instrumental marker for a long intro and for very long gaps the LRC file leaves unmarked.
/// Slow songs often have 10-15 s between sung lines, so shorter gaps stay unmarked.
pub fn with_breaks(synced: &[LyricLine]) -> Vec<LyricLine> {
    let mut out = Vec::with_capacity(synced.len() + 4);
    if synced.first().is_some_and(|l| l.t > 5.0) {
        out.push(LyricLine { t: 0.0, line: String::new() });
    }
    for (i, l) in synced.iter().enumerate() {
        out.push(l.clone());
        // ponytail: assumes a sung line lasts ~6 s; timing per word would place the marker exactly.
        if let Some(next) = synced.get(i + 1)
            && !l.line.is_empty()
            && !next.line.is_empty()
            && next.t - l.t > 20.0
        {
            out.push(LyricLine { t: l.t + 6.0, line: String::new() });
        }
    }
    out
}

/// Last line whose timestamp has passed, or -1 before the first one.
pub fn line_at(times: &[f64], now: f64) -> i32 {
    times.partition_point(|&t| t <= now) as i32 - 1
}

/// CSS cubic-bezier(x1, y1, x2, y2) at progress `p` (0..=1): solve x(t) = p, return y(t).
pub fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, p: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    let coord = |a: f64, b: f64, t: f64| 3.0 * a * t * (1.0 - t).powi(2) + 3.0 * b * t * t * (1.0 - t) + t.powi(3);
    let slope = |a: f64, b: f64, t: f64| 3.0 * a * (1.0 - t).powi(2) + 6.0 * (b - a) * t * (1.0 - t) + 3.0 * (1.0 - b) * t * t;
    let mut t = p;
    for _ in 0..8 {
        let d = slope(x1, x2, t);
        if d.abs() < 1e-6 {
            break;
        }
        t = (t - (coord(x1, x2, t) - p) / d).clamp(0.0, 1.0);
    }
    // Bisection finishes the rare cases Newton leaves imprecise.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        if (coord(x1, x2, t) - p).abs() < 1e-7 {
            break;
        }
        if coord(x1, x2, t) < p { lo = t } else { hi = t }
        t = (lo + hi) / 2.0;
    }
    coord(y1, y2, t)
}

/// The lyrics glide: v0.4's `cubic-bezier(.22, .61, .36, 1)`.
pub fn ease(p: f64) -> f64 {
    cubic_bezier(0.22, 0.61, 0.36, 1.0, p)
}

/// The scroll offset of the lyric track: a value that eases towards a target over `GLIDE`.
pub struct Glide {
    pub value: f64,
    from: f64,
    to: f64,
    start: Option<Instant>,
}

impl Glide {
    pub fn new() -> Glide {
        Glide { value: 0.0, from: 0.0, to: 0.0, start: None }
    }

    /// Starts a glide from the current value (or jumps when `instant`).
    pub fn go(&mut self, to: f64, instant: bool) {
        if instant {
            self.value = to;
            self.to = to;
            self.start = None;
        } else if (to - self.to).abs() > 0.5 || self.start.is_none() && (to - self.value).abs() > 0.5 {
            self.from = self.value;
            self.to = to;
            self.start = Some(Instant::now());
        }
    }

    /// Advances to `now`; returns false once the glide has finished (the frame timer can stop).
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.start else { return false };
        let p = now.duration_since(start).as_secs_f64() / GLIDE.as_secs_f64();
        if p >= 1.0 {
            self.value = self.to;
            self.start = None;
            return false;
        }
        self.value = self.from + (self.to - self.from) * ease(p);
        true
    }

    pub fn running(&self) -> bool {
        self.start.is_some()
    }
}

/// Where the track's top goes so the active line's centre sits a third of the way down, clamped so
/// the first line never drops below that point and the end never lifts above it (setTrackOffset in app.js).
pub fn offset_for(center: f64, viewport: f64, track: f64) -> f64 {
    let max = viewport / 3.0;
    (max - center).clamp((max - track).min(max), max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t: f64, s: &str) -> LyricLine {
        LyricLine { t, line: s.into() }
    }

    #[test]
    fn breaks_for_long_intro_and_long_gaps() {
        let out = with_breaks(&[line(12.0, "a"), line(14.0, "b"), line(40.0, "c")]);
        let shape: Vec<(f64, &str)> = out.iter().map(|l| (l.t, l.line.as_str())).collect();
        assert_eq!(shape, vec![(0.0, ""), (12.0, "a"), (14.0, "b"), (20.0, ""), (40.0, "c")]);
    }

    #[test]
    fn line_at_is_last_passed() {
        let t = [0.0, 10.0, 20.0];
        assert_eq!(line_at(&t, -1.0), -1);
        assert_eq!(line_at(&t, 0.0), 0);
        assert_eq!(line_at(&t, 19.9), 1);
        assert_eq!(line_at(&t, 99.0), 2);
    }

    #[test]
    fn ease_matches_the_css_curve() {
        assert_eq!(ease(0.0), 0.0);
        assert!((ease(1.0) - 1.0).abs() < 1e-9);
        // Values from the browser's cubic-bezier(.22,.61,.36,1): fast start, long settle.
        assert!(ease(0.25) > 0.55 && ease(0.25) < 0.65, "{}", ease(0.25));
        assert!(ease(0.5) > 0.85 && ease(0.5) < 0.92, "{}", ease(0.5));
        let mut last = 0.0;
        for i in 0..=100 {
            let v = ease(i as f64 / 100.0);
            assert!(v >= last - 1e-9, "monotonic");
            last = v;
        }
    }

    #[test]
    fn glide_reaches_the_target() {
        let mut g = Glide::new();
        g.go(-300.0, false);
        let t0 = Instant::now();
        assert!(g.tick(t0 + GLIDE / 2));
        assert!(g.value < -200.0 && g.value > -300.0, "{}", g.value);
        assert!(!g.tick(t0 + GLIDE * 2));
        assert_eq!(g.value, -300.0);
    }

    #[test]
    fn offset_clamps_at_both_ends() {
        assert_eq!(offset_for(30.0, 600.0, 2000.0), 170.0);
        assert_eq!(offset_for(1990.0, 600.0, 2000.0), -1790.0);
        assert_eq!(offset_for(5000.0, 600.0, 2000.0), -1800.0);
    }
}
