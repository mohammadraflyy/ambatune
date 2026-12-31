//! Spike gate G2: exercises the engine against real tracks and prints PASS/FAIL per check.
//!
//! audio-probe all --a <src> --b <src> [--aac <src>] [--render-to-wav <dir>]
//!   <src> is a server stream URL (http://127.0.0.1:PORT/tracks/ID/stream) or a local
//!   .webm/.m4a file, which is then served over HTTP by the built-in range server so the
//!   same HttpRangeSource path is tested.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use audio::decode::Track;
use audio::source::HttpRangeSource;
use audio::{Engine, FxSettings, Input, Media};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

/// Local files go through the test range server so every check uses HttpRangeSource.
fn media(src: &str) -> Media {
    if src.starts_with("http") {
        return Media { input: Input::Url(src.to_string()), ext: None };
    }
    let ext = Path::new(src).extension().map(|e| e.to_string_lossy().into_owned());
    let body = std::fs::read(src).unwrap_or_else(|e| panic!("read {src}: {e}"));
    Media { input: Input::Url(audio::testserver::serve_bytes(body)), ext }
}

fn url(m: &Media) -> &str {
    match &m.input {
        Input::Url(u) => u,
        Input::File(_) => unreachable!("media() only builds URLs"),
    }
}

fn report(name: &str, ok: bool, detail: String) -> bool {
    println!("{} {name}: {detail}", if ok { "PASS" } else { "FAIL" });
    ok
}

fn read_wav(path: &Path) -> (u32, Vec<f32>) {
    let mut r = hound::WavReader::open(path).expect("open rendered wav");
    let rate = r.spec().sample_rate;
    (rate, r.samples::<f32>().map(|s| s.expect("wav sample")).collect())
}

/// Longest run of frames whose both channels stay under -80 dBFS, within `window` frames of `at`.
fn longest_silence(pcm: &[f32], at: usize, window: usize) -> usize {
    let frames = pcm.len() / 2;
    let (lo, hi) = (at.saturating_sub(window), (at + window).min(frames));
    let (mut best, mut run) = (0, 0);
    for f in lo..hi {
        if pcm[2 * f].abs() < 1e-4 && pcm[2 * f + 1].abs() < 1e-4 {
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    best
}

fn rms(pcm: &[f32]) -> f64 {
    (pcm.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / pcm.len().max(1) as f64).sqrt()
}

/// Decodes `m` from `from` for `secs` at `rate` with no engine: the reference the renders are compared to.
fn reference(m: &Media, rate: u32, from: f64, secs: f64) -> Vec<f32> {
    let mut t = Track::open(Box::new(HttpRangeSource::open(url(m)).expect("open")), m.ext.as_deref()).expect("track");
    if from > 0.0 {
        t.seek(from).expect("seek");
    }
    let mut rs = audio::resample::Resampler::new(t.sample_rate, rate).expect("resampler");
    let (mut dec, mut out) = (Vec::new(), Vec::new());
    while out.len() < (secs * rate as f64) as usize * 2 {
        dec.clear();
        if !t.decode_into(&mut dec).expect("decode") {
            rs.flush(&mut out).expect("flush");
            break;
        }
        rs.process(&dec, &mut out).expect("resample");
    }
    out.truncate((secs * rate as f64) as usize * 2);
    out
}

fn duration(m: &Media) -> f64 {
    let t = Track::open(Box::new(HttpRangeSource::open(url(m)).expect("open")), m.ext.as_deref()).expect("track");
    t.duration_secs.expect("track duration")
}

fn check_play(name: &str, m: &Media) -> bool {
    let engine = match Engine::start_device() {
        Ok(e) => e,
        Err(e) => return report(name, false, format!("no device: {e}")),
    };
    let started = Instant::now();
    if let Err(e) = engine.play(m, 30.0) {
        return report(name, false, e);
    }
    let cpu0 = cpu_secs();
    let mut last = 0.0;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok(audio::Event::Position(p)) = engine.events.recv_timeout(Duration::from_millis(200)) {
            last = p;
        }
    }
    let cpu = (cpu_secs() - cpu0) / started.elapsed().as_secs_f64() * 100.0 / cores();
    let ok = last > 33.0;
    report(name, ok, format!("position {last:.2}s after 5s from 30s; CPU {cpu:.2}% of machine; RSS {:.1} MB", rss_mb()))
}

fn check_seeks(m: &Media) -> bool {
    let dur = duration(m);
    let mut ok = true;
    for pct in [0.1, 0.5, 0.9] {
        let t0 = Instant::now();
        let mut t = Track::open(Box::new(HttpRangeSource::open(url(m)).expect("open")), m.ext.as_deref()).expect("track");
        let opened = t0.elapsed();
        let at = t.seek(dur * pct).expect("seek");
        let mut out = Vec::new();
        t.decode_into(&mut out).expect("decode after seek");
        let took = t0.elapsed() - opened;
        let accurate = (at - dur * pct).abs() < 0.05;
        ok &= report(
            &format!("seek {:.0}%", pct * 100.0),
            accurate && took < Duration::from_millis(500),
            format!("to {at:.3}s (asked {:.3}s) in {} ms (open {} ms)", dur * pct, took.as_millis(), opened.as_millis()),
        );
    }
    ok
}

fn check_gapless(a: &Media, b: &Media, out: &Path) -> bool {
    let rate = 48000;
    let tail = 3.0;
    let start = duration(a) - tail;
    let wav = out.join("gapless.wav");
    let mut e = Engine::start_wav(&wav, rate);
    e.play(a, start).expect("play a");
    e.queue(b).expect("queue b");
    e.render_wav(tail + 3.0).expect("render");
    let (_, render) = read_wav(&wav);
    let mut expect = reference(a, rate, start, tail + 1.0);
    let join = expect.len() / 2;
    // The reference stops where A's decode ended; anything shorter than `tail` means A ended early.
    expect.extend(reference(b, rate, 0.0, 3.0));
    let window = rate as usize / 2;
    let inserted = longest_silence(&render, join, window) as f64 - longest_silence(&expect, join, window) as f64;
    let inserted_ms = inserted.max(0.0) * 1000.0 / rate as f64;
    let raw_ms = longest_silence(&render, join, window) as f64 * 1000.0 / rate as f64;
    report(
        "gapless join",
        inserted_ms <= 5.0,
        format!("engine-inserted silence {inserted_ms:.2} ms; silence at the join incl. the tracks' own {raw_ms:.2} ms; wav {}", wav.display()),
    )
}

fn check_crossfade(a: &Media, b: &Media, out: &Path) -> bool {
    let rate = 48000u32;
    let fade = 8.0f32;
    let dur = duration(a);
    let wav = out.join("crossfade.wav");
    let mut e = Engine::start_wav(&wav, rate);
    e.set_crossfade(fade);
    let start = dur - 12.0;
    e.play(a, start).expect("play a");
    e.queue(b).expect("queue b");
    e.render_wav(16.0).expect("render");
    let (_, render) = read_wav(&wav);
    // Rebuild the expected mix from plain decodes with the mixer's own fade start rule:
    // the fade begins when A has `fade` seconds left by its stated duration.
    let mut probe = Track::open(Box::new(HttpRangeSource::open(url(a)).expect("open")), a.ext.as_deref()).expect("track");
    let at = probe.seek(start).expect("seek");
    let fade_frames = (fade * rate as f32) as usize;
    let begin = (dur * rate as f64) as usize - fade_frames - (at * rate as f64) as usize;
    let ra = reference(a, rate, start, 16.0);
    let rb = reference(b, rate, 0.0, 16.0);
    let mut worst = 0.0f32;
    for n in begin..begin + fade_frames {
        let t = (n - begin) as f32 / fade_frames as f32;
        let (ga, gb) = ((t * std::f32::consts::FRAC_PI_2).cos(), (t * std::f32::consts::FRAC_PI_2).sin());
        for c in 0..2 {
            let ea = ra.get(2 * n + c).copied().unwrap_or(0.0);
            let eb = rb.get(2 * (n - begin) + c).copied().unwrap_or(0.0);
            worst = worst.max((render[2 * n + c] - (ea * ga + eb * gb)).abs());
        }
    }
    report("8 s crossfade", worst <= 1e-4, format!("max deviation from the equal-power mix {worst:.2e} over {fade} s; wav {}", wav.display()))
}

fn check_fx(a: &Media, out: &Path) -> bool {
    let rate = 48000;
    let render = |name: &str, fx: FxSettings| {
        let wav = out.join(name);
        let mut e = Engine::start_wav(&wav, rate);
        e.set_fx(fx);
        e.play(a, 30.0).expect("play");
        e.render_wav(5.0).expect("render");
        read_wav(&wav).1
    };
    let bypass = render("fx-bypass.wav", FxSettings::OFF);
    let boosted = render(
        "fx-on.wav",
        FxSettings { eq_db: [6.0, 3.0, 0.0, 0.0, 3.0, 6.0], bass_db: 6.0, ..FxSettings::OFF },
    );
    let peak = boosted.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let diff_db = 20.0 * (rms(&boosted) / rms(&bypass)).log10();
    let reference = reference(a, rate, 30.0, 5.0);
    let bit_exact = bypass.len() == reference.len() && bypass == reference;
    report(
        "EQ + limiter vs bypass",
        bit_exact && peak <= 10f32.powf(-1.0 / 20.0) + 1e-3 && diff_db > 1.0,
        format!("bypass bit-exact {bit_exact}; boosted RMS {diff_db:+.2} dB; boosted peak {peak:.3} (ceiling 0.891)"),
    )
}

fn cores() -> f64 {
    std::thread::available_parallelism().map_or(1, |n| n.get()) as f64
}

#[cfg(windows)]
fn cpu_secs() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut c, mut x, mut k, mut u) = (z, z, z, z);
    // SAFETY: GetCurrentProcess is a pseudo-handle; all out-pointers are valid locals.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut x, &mut k, &mut u) };
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
    t(k) + t(u)
}

#[cfg(target_os = "linux")]
fn cpu_secs() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").expect("read /proc/self/stat");
    // utime and stime, in USER_HZ ticks: always 100 a second. The name before ")" may hold spaces.
    let after_name = stat.rsplit(')').next().unwrap_or_default();
    after_name.split_whitespace().skip(11).take(2).map(|t| t.parse::<f64>().expect("ticks")).sum::<f64>() / 100.0
}

#[cfg(windows)]
fn rss_mb() -> f64 {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: zeroed POD struct with cb set, as the API requires.
    let mut m: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) };
    m.WorkingSetSize as f64 / 1e6
}

#[cfg(target_os = "linux")]
fn rss_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    let kb = status.lines().find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()).expect("VmRSS");
    kb.parse::<f64>().expect("VmRSS in kB") * 1024.0 / 1e6
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(a), Some(b)) = (arg(&args, "--a"), arg(&args, "--b")) else {
        eprintln!("usage: audio-probe all --a <opus src> --b <src> [--aac <aac src>] [--render-to-wav <dir>]");
        std::process::exit(2);
    };
    let out = PathBuf::from(arg(&args, "--render-to-wav").unwrap_or_else(|| "target/probe".into()));
    std::fs::create_dir_all(&out).expect("create --render-to-wav dir");
    let (a, b) = (media(&a), media(&b));
    let mut ok = check_play("play A (opus/webm, itag 251)", &a);
    if let Some(aac) = arg(&args, "--aac") {
        let aac = media(&aac);
        ok &= check_play("play AAC (m4a, itag 140)", &aac);
        ok &= check_seeks(&aac);
    }
    ok &= check_seeks(&a);
    ok &= check_gapless(&a, &b, &out);
    ok &= check_crossfade(&a, &b, &out);
    ok &= check_fx(&a, &out);
    println!("{}", if ok { "G2: PASS" } else { "G2: FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}
