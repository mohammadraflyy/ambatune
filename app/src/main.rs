#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod sidecar;
mod single;
mod smtc;
mod thumbs;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use audio::{Engine, Event, Input, Media};
use shared::{Home, Lyrics, Track};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

slint::include_modules!();

/// Thumbnails are decoded at this many physical pixels (a Home card at 150 % scale).
const THUMB_PX: u32 = 256;
const THUMB_CAP: usize = 24 * 1024 * 1024;
const TABLE_ROWS: usize = 2000;

struct State {
    engine: Engine,
    server: String,
    tracks: Vec<Track>,
    current: Option<usize>,
    queued: Option<usize>,
    playing: bool,
    position: f64,
    lyric_times: Vec<f64>,
    smtc: Option<smtc::Smtc>,
    /// Held until SMTC is created; then the controls own a clone.
    smtc_tx: Option<std::sync::mpsc::Sender<souvlaki::MediaControlEvent>>,
    thumbs: thumbs::Lru<thumbs::Pixels>,
    last_smtc: f64,
}

fn data_dir() -> PathBuf {
    // An inherited AMBATUNE_DATA_DIR wins so measurements and the install-over test never touch the real library.
    if let Some(dir) = std::env::var_os("AMBATUNE_DATA_DIR") {
        return dir.into();
    }
    // Tauri's app_data_dir for identifier app.tunebox.desktop: the DB and downloads already live here.
    PathBuf::from(std::env::var_os("APPDATA").expect("APPDATA is set")).join("app.tunebox.desktop")
}

fn thumb_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set")).join("app.tunebox.desktop").join("thumbs")
}

fn fmt_duration(secs: u32) -> SharedString {
    format!("{}:{:02}", secs / 60, secs % 60).into()
}

/// Every track on Home once, in page order; the spike's Home grid and table draw from it.
fn home_tracks(home: &Home) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    home.recent
        .iter()
        .chain(home.daily.iter().chain(&home.mixes).chain(&home.playlists).flat_map(|m| &m.tracks))
        .filter(|t| seen.insert(t.id.clone()))
        .cloned()
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (show_tx, show_rx) = std::sync::mpsc::channel::<()>();
    if !single::claim("Ambatune", move || {
        show_tx.send(()).ok();
    }) {
        return Ok(());
    }

    let mut selector = slint::BackendSelector::new().backend_name("winit".into());
    if let Ok(r) = std::env::var("AMBATUNE_RENDERER") {
        selector = selector.renderer_name(r);
    }
    selector.select()?;

    let exe_dir = std::env::current_exe()?.parent().expect("exe has a folder").to_path_buf();
    let server = sidecar::start(&data_dir(), &exe_dir)?;
    let base = server.url();

    let ui = AppWindow::new()?;
    let tray = Tray::new()?;

    let state = Rc::new(RefCell::new(State {
        engine: Engine::start_device()?,
        server: base.clone(),
        tracks: Vec::new(),
        current: None,
        queued: None,
        playing: false,
        position: 0.0,
        lyric_times: Vec::new(),
        smtc: None,
        smtc_tx: None,
        thumbs: thumbs::Lru::new(THUMB_CAP),
        last_smtc: 0.0,
    }));

    // Home: fetch on a worker, decode thumbnails there, build slint::Images on the UI thread.
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let client = reqwest::blocking::Client::new();
        let home: Home = match client.get(format!("{base}/home")).send().and_then(|r| r.json()) {
            Ok(h) => h,
            Err(e) => return eprintln!("GET /home failed: {e}"),
        };
        let tracks = home_tracks(&home);
        let pixels: Vec<(String, Option<thumbs::Pixels>)> = tracks
            .iter()
            .take(50)
            .map(|t| {
                let px = thumbs::fetch(&client, &thumb_dir(), &t.id, &t.thumbnail_url())
                    .and_then(|b| thumbs::decode_scaled(&b, THUMB_PX))
                    .map_err(|e| eprintln!("thumbnail {}: {e}", t.id))
                    .ok();
                (t.id.clone(), px)
            })
            .collect();
        weak.upgrade_in_event_loop(move |ui| {
            let st = STATE.with(|s| s.borrow().clone()).expect("state registered");
            let mut st = st.borrow_mut();
            let cards: Vec<Card> = tracks
                .iter()
                .zip(&pixels)
                .map(|(t, (id, px))| {
                    if let Some(px) = px {
                        st.thumbs.put(id, px.clone(), px.as_bytes().len());
                    }
                    Card {
                        id: t.id.clone().into(),
                        title: t.title.clone().into(),
                        subtitle: t.channel.clone().into(),
                        art: px.clone().map(Image::from_rgba8).unwrap_or_default(),
                    }
                })
                .collect();
            let rows: Vec<Row> = (0..TABLE_ROWS)
                .map(|i| {
                    let t = &tracks[i % tracks.len().max(1)];
                    Row {
                        id: t.id.clone().into(),
                        title: format!("{} #{}", t.title, i + 1).into(),
                        channel: t.channel.clone().into(),
                        duration: fmt_duration(t.duration),
                    }
                })
                .collect();
            ui.set_cards(ModelRc::new(VecModel::from(cards)));
            ui.set_rows(ModelRc::new(VecModel::from(rows)));
            st.tracks = tracks;
        })
        .ok();
    });
    STATE.with(|s| *s.borrow_mut() = Some(state.clone()));

    let weak = ui.as_weak();
    ui.on_drag(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().with_winit_window(|w| w.drag_window().ok());
        }
    });
    let weak = ui.as_weak();
    ui.on_minimize(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    let weak = ui.as_weak();
    ui.on_toggle_maximize(move || {
        if let Some(ui) = weak.upgrade() {
            let w = ui.window();
            w.set_maximized(!w.is_maximized());
        }
    });
    // Close hides to the tray like v0.x; Quit in the tray menu exits.
    let (weak, st) = (ui.as_weak(), state.clone());
    ui.on_close_window(move || {
        if let Some(ui) = weak.upgrade() {
            hide(&ui, &st);
        }
    });

    let (weak, st) = (ui.as_weak(), state.clone());
    ui.on_play(move |id| {
        if let Some(ui) = weak.upgrade() {
            let idx = st.borrow().tracks.iter().position(|t| t.id == id.as_str());
            if let Some(i) = idx {
                play_index(&ui, &st, i);
            }
        }
    });
    let (weak, st) = (ui.as_weak(), state.clone());
    let toggle = move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut s = st.borrow_mut();
        if s.current.is_none() {
            return;
        }
        s.playing = !s.playing;
        let (playing, pos) = (s.playing, s.position);
        s.engine.pause(!playing);
        if let Some(m) = s.smtc.as_mut() {
            m.playback(playing, Duration::from_secs_f64(pos));
        }
        ui.set_playing(playing);
    };
    let toggle = Rc::new(toggle);
    let t = toggle.clone();
    ui.on_play_pause(move || t());
    let (weak, st) = (ui.as_weak(), state.clone());
    let next = Rc::new(move || {
        let Some(ui) = weak.upgrade() else { return };
        let queued = st.borrow().queued;
        if let Some(q) = queued {
            st.borrow().engine.skip();
            on_advanced(&ui, &st, q);
        }
    });
    let n = next.clone();
    ui.on_next(move || n());
    let st = state.clone();
    ui.on_seek(move |secs| {
        let mut s = st.borrow_mut();
        s.engine.seek(secs as f64);
        s.position = secs as f64;
        if let Some(m) = s.smtc.as_mut() {
            m.playback(true, Duration::from_secs_f64(secs as f64));
        }
    });

    let (weak, st) = (ui.as_weak(), state.clone());
    tray.on_toggle_window(move || {
        if let Some(ui) = weak.upgrade() {
            if ui.window().is_visible() { hide(&ui, &st) } else { show(&ui, &st) }
        }
    });
    let t = toggle.clone();
    tray.on_play_pause(move || t());
    tray.on_quit(|| {
        slint::quit_event_loop().ok();
    });

    // Engine events and second-launch requests, drained on the UI thread 10x a second.
    let (weak, st) = (ui.as_weak(), state.clone());
    let pump = Timer::default();
    pump.start(TimerMode::Repeated, Duration::from_millis(100), move || {
        let Some(ui) = weak.upgrade() else { return };
        if show_rx.try_recv().is_ok() {
            show(&ui, &st);
        }
        // SMTC needs the HWND, which winit creates a moment after the loop starts.
        let tx = st.borrow_mut().smtc_tx.take();
        if let Some(tx) = tx {
            let sender = tx.clone();
            match smtc::Smtc::new(ui.window(), move |e| {
                sender.send(e).ok();
            }) {
                Ok(m) => st.borrow_mut().smtc = Some(m),
                Err(e) => {
                    eprintln!("SMTC not ready: {e}");
                    st.borrow_mut().smtc_tx = Some(tx);
                }
            }
        }
        let events: Vec<Event> = st.borrow().engine.events.try_iter().collect();
        for e in events {
            match e {
                Event::Position(p) => {
                    let mut s = st.borrow_mut();
                    s.position = p;
                    let line = s.lyric_times.partition_point(|&t| t <= p).saturating_sub(1);
                    ui.set_position(p as f32);
                    ui.set_lyric_line(line as i32);
                    // The overlay does not extrapolate; refresh its timeline every 5 s.
                    if (p - s.last_smtc).abs() >= 5.0 {
                        s.last_smtc = p;
                        if let Some(m) = s.smtc.as_mut() {
                            m.playback(true, Duration::from_secs_f64(p));
                        }
                    }
                }
                Event::Advanced => {
                    let q = st.borrow().queued;
                    if let Some(q) = q {
                        on_advanced(&ui, &st, q);
                    }
                }
                Event::Ended => {
                    st.borrow_mut().playing = false;
                    ui.set_playing(false);
                }
                Event::Error(e) => eprintln!("audio: {e}"),
            }
        }
    });

    let toggle_smtc = toggle.clone();
    let next_smtc = next.clone();
    let (smtc_tx, smtc_rx) = std::sync::mpsc::channel::<souvlaki::MediaControlEvent>();
    state.borrow_mut().smtc_tx = Some(smtc_tx);
    let smtc_pump = Timer::default();
    smtc_pump.start(TimerMode::Repeated, Duration::from_millis(50), move || {
        for e in smtc_rx.try_iter() {
            match e {
                souvlaki::MediaControlEvent::Play
                | souvlaki::MediaControlEvent::Pause
                | souvlaki::MediaControlEvent::Toggle => toggle_smtc(),
                souvlaki::MediaControlEvent::Next => next_smtc(),
                _ => {}
            }
        }
    });

    ui.show()?;
    slint::run_event_loop_until_quit()?;
    drop(tray);
    drop(server);
    Ok(())
}

// upgrade_in_event_loop closures must be Send, so they cannot capture the Rc; they find it here.
thread_local! {
    static STATE: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

fn hide(ui: &AppWindow, st: &Rc<RefCell<State>>) {
    ui.hide().ok();
    // Drop decoded pixels while hidden: the model's images go too, so the memory is really freed.
    st.borrow_mut().thumbs.clear();
    let cards = ui.get_cards();
    for i in 0..cards.row_count() {
        if let Some(mut c) = cards.row_data(i) {
            c.art = Image::default();
            cards.set_row_data(i, c);
        }
    }
}

fn show(ui: &AppWindow, st: &Rc<RefCell<State>>) {
    ui.show().ok();
    let cards = ui.get_cards();
    let mut s = st.borrow_mut();
    for i in 0..cards.row_count() {
        let Some(mut c) = cards.row_data(i) else { continue };
        let px = s.thumbs.get(&c.id).or_else(|| {
            let bytes = std::fs::read(thumb_dir().join(format!("{}.jpg", c.id))).ok()?;
            let px = thumbs::decode_scaled(&bytes, THUMB_PX).ok()?;
            s.thumbs.put(&c.id, px.clone(), px.as_bytes().len());
            Some(px)
        });
        if let Some(px) = px {
            c.art = Image::from_rgba8(px);
            cards.set_row_data(i, c);
        }
    }
}

fn media(server: &str, t: &Track) -> Media {
    Media { input: Input::Url(format!("{server}/tracks/{}/stream", t.id)), ext: None }
}

fn play_index(ui: &AppWindow, st: &Rc<RefCell<State>>, i: usize) {
    let mut s = st.borrow_mut();
    let t = s.tracks[i].clone();
    if let Err(e) = s.engine.play(&media(&s.server, &t), 0.0) {
        return eprintln!("play {}: {e}", t.id);
    }
    // Queue the following track so the hand-over is gapless.
    let next = (i + 1) % s.tracks.len();
    let n = s.tracks[next].clone();
    s.queued = s.engine.queue(&media(&s.server, &n)).map(|()| next).ok();
    s.current = Some(i);
    s.playing = true;
    drop(s);
    now_playing(ui, st, &t);
}

fn on_advanced(ui: &AppWindow, st: &Rc<RefCell<State>>, i: usize) {
    let mut s = st.borrow_mut();
    let t = s.tracks[i].clone();
    let next = (i + 1) % s.tracks.len();
    let n = s.tracks[next].clone();
    s.queued = s.engine.queue(&media(&s.server, &n)).map(|()| next).ok();
    s.current = Some(i);
    s.playing = true;
    drop(s);
    now_playing(ui, st, &t);
}

fn now_playing(ui: &AppWindow, st: &Rc<RefCell<State>>, t: &Track) {
    ui.set_now_playing(format!("{} — {}", t.title, t.channel).into());
    ui.set_playing(true);
    ui.set_duration(t.duration as f32);
    ui.set_lyrics(ModelRc::default());
    let mut s = st.borrow_mut();
    s.lyric_times.clear();
    s.last_smtc = 0.0;
    if let Some(m) = s.smtc.as_mut() {
        m.now_playing(&t.title, &t.channel, &t.thumbnail_url(), Duration::from_secs(t.duration as u64));
        m.playback(true, Duration::ZERO);
    }
    let (base, t, weak) = (s.server.clone(), t.clone(), ui.as_weak());
    std::thread::spawn(move || {
        let lyrics: Option<Lyrics> = reqwest::blocking::Client::new()
            .get(format!("{base}/tracks/{}/lyrics", t.id))
            .query(&[("title", t.title.as_str()), ("channel", t.channel.as_str()), ("duration", &t.duration.to_string())])
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json())
            .ok();
        let synced = lyrics.and_then(|l| l.synced).unwrap_or_default();
        weak.upgrade_in_event_loop(move |ui| {
            let lines: Vec<SharedString> = synced.iter().map(|l| l.line.clone().into()).collect();
            ui.set_lyrics(ModelRc::new(VecModel::from(lines)));
            if let Some(st) = STATE.with(|s| s.borrow().clone()) {
                st.borrow_mut().lyric_times = synced.iter().map(|l| l.t).collect();
            }
        })
        .ok();
    });
}
