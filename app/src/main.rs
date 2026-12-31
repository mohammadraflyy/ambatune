#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod api;
mod backend;
mod color;
mod discord;
mod extras;
mod google;
mod i18n;
mod images;
mod library;
mod lyrics;
mod migrate;
mod player;
mod prefs;
mod profiles;
mod runtime;
mod settings;
#[cfg_attr(target_os = "linux", path = "single_linux.rs")]
mod single;
mod smtc;
mod sync;
mod thumbs;
mod updater;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod win;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use audio::{Engine, Event, Input, Media};
use shared::{ChannelResult, Download, Home, Lyrics, Mix, NewListen, Playlist, PlaylistResult, SongMeta, Track};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use api::{Api, enc};
use i18n::{Lang, Strings, Text};
use images::{Images, LARGE, MEDIUM, SMALL, yt};
use player::{Queue, Repeat};
use settings::{Session, Settings};

slint::include_modules!();

/// Autoplay asks for more songs once this many or fewer are left in the queue, the current one included.
const RADIO_AHEAD: usize = 2;

fn data_dir() -> PathBuf {
    // An inherited AMBATUNE_DATA_DIR wins so measurements and test runs never touch the real library.
    if let Some(dir) = std::env::var_os("AMBATUNE_DATA_DIR") {
        return dir.into();
    }
    // Tauri's app_data_dir for identifier app.tunebox.desktop: the DB and downloads already live here.
    #[cfg(windows)]
    return PathBuf::from(std::env::var_os("APPDATA").expect("APPDATA is set")).join("app.tunebox.desktop");
    #[cfg(target_os = "linux")]
    xdg_dir("XDG_DATA_HOME", ".local/share")
}

/// An XDG base folder; the spec says to ignore a relative value.
#[cfg(target_os = "linux")]
fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("HOME is set")).join(fallback))
        .join("app.tunebox.desktop")
}

/// The folder that holds runtime/. On Linux not the exe's: that one is read-only or shared, like ~/.local/bin.
fn tools_home() -> PathBuf {
    #[cfg(windows)]
    return std::env::current_exe().expect("exe path").parent().expect("exe has a folder").to_path_buf();
    #[cfg(target_os = "linux")]
    data_dir()
}

/// yt-dlp and deno (runtime::dir).
fn tools_dir() -> PathBuf {
    runtime::dir(&tools_home())
}

fn thumb_dir() -> PathBuf {
    #[cfg(windows)]
    let cache = PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set")).join("app.tunebox.desktop");
    #[cfg(target_os = "linux")]
    let cache = xdg_dir("XDG_CACHE_HOME", ".cache");
    cache.join("thumbs")
}

fn clock(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// What a list view shows and where its songs come from.
#[derive(Clone)]
enum Load {
    Given,
    Search(String),
    Channel(String),
    Recent,
    Liked,
    Downloads,
    Yt(String),
}

#[derive(Clone)]
struct ListV {
    kind: &'static str,
    title: String,
    subtitle: String,
    tracks: Option<Vec<Track>>,
    error: Option<String>,
    load: Load,
    playlist_id: Option<i64>,
    key: String,
}

#[derive(Clone)]
enum GridItem {
    Channel(ChannelResult),
    Playlist(PlaylistResult),
}

#[derive(Clone)]
struct GridV {
    q: String,
    kind: i32,
    items: Option<Vec<GridItem>>,
    error: Option<String>,
}

#[derive(Clone)]
enum View {
    Home,
    List(ListV),
    Grid(GridV),
    Lyrics,
    Settings,
    Stats,
}

/// What the shared confirm dialog does when the user agrees.
enum Confirm {
    AddDuplicate(i64, Track),
    Reset(String),
    ResetAll,
    Delete(i64),
    SignOut(String),
    Remove(String),
    /// First sign-in with this account: OK moves the library without an account into it,
    /// Cancel starts it empty.
    Adopt(String),
}

/// The playlist open in "Edit details": a new cover (bytes, MIME type) or its removal.
struct EditState {
    id: i64,
    cover: Option<(Vec<u8>, &'static str)>,
    remove_cover: bool,
}

/// Fills `{name}` slots in a UI string.
fn fill(template: &str, vars: &[(&str, &str)]) -> String {
    vars.iter().fold(template.to_string(), |s, (k, v)| s.replace(&format!("{{{k}}}"), v))
}

enum Toast {
    None,
    OpenPlaylist(i64),
    /// Update banner: stays until dismissed and opens the update dialog.
    Update,
}

struct LyricsState {
    track_id: String,
    /// 0 no track, 1 loading, 2 synced, 3 plain, 4 none, 5 error
    state: i32,
    times: Vec<f64>,
    active: i32,
    glide: lyrics::Glide,
    center: f64,
    viewport: f64,
    track_h: f64,
    /// False once the user scrolls the lyrics; the Sync lyrics button (or a seek, a new song,
    /// reopening the view) turns it back on.
    following: bool,
    break_started: Instant,
}

struct Listen {
    track: Option<Track>,
    started_at: i64,
    heard: f64,
    last: Option<f64>,
}

struct App {
    ui: slint::Weak<AppWindow>,
    api: Option<Api>,
    /// The in-process server, restarted on another library's folder by an account switch.
    server: Option<backend::Server>,
    settings: Settings,
    /// The data folder: shared settings, the library without an account, and profiles/.
    root: PathBuf,
    switching: bool,
    /// The account just left is still syncing on its old server; switching waits for it.
    leaving: bool,
    /// Signing out of or removing the open account waits until it has been left.
    after_switch: Option<Confirm>,
    text: Text,
    images: Images,
    images_dirty: bool,
    history: Vec<View>,
    idx: usize,
    home: Option<Home>,
    home_error: String,
    playlists: Option<Vec<(Playlist, Vec<Track>)>>,
    playlists_error: String,
    likes: HashSet<String>,
    engine: Option<Engine>,
    q: Queue,
    epoch: u64,
    queued_pos: Option<usize>,
    /// The genre picker's choice until it is saved.
    genre_draft: Vec<String>,
    playing: bool,
    loading: bool,
    position: f64,
    duration: f64,
    failures: u32,
    radio_busy: bool,
    lyrics: LyricsState,
    lyrics_return: Option<View>,
    lyric_lines: Vec<shared::LyricLine>,
    panel: i32,
    recent: Option<Result<Vec<Track>, String>>,
    toasts: Vec<(i32, String, bool, String, Toast)>,
    toast_id: i32,
    menu_acts: Vec<library::Act>,
    menu_track: Option<Track>,
    confirm: Option<Confirm>,
    /// UI copy for the current language; Rust-built strings fill its `{name}` templates.
    s: Strings,
    hidden: Vec<shared::HiddenItem>,
    downloads: Vec<Download>,
    dl_polling: bool,
    rename_target: Option<i64>,
    edit: Option<EditState>,
    cover_version: u32,
    import_job: Option<String>,
    import_text: String,
    discord_state: std::sync::Arc<std::sync::Mutex<String>>,
    contrast_clamped: bool,
    bg_epoch: u64,
    server_error: String,
    bundled_server: Option<String>,
    update: Option<updater::Update>,
    update_status: String,
    stats: Option<shared::Stats>,
    stats_range: usize,
    stats_error: String,
    sleep_until: Option<Instant>,
    sleep_end: bool,
    sleep_scale: f32,
    sleep_timer: Timer,
    mini_saved: Option<(slint::PhysicalSize, slint::PhysicalPosition, bool)>,
    smtc: Option<smtc::Smtc>,
    discord: std::sync::mpsc::Sender<discord::Msg>,
    meta: HashMap<String, SongMeta>,
    quality: HashMap<String, String>,
    volume: f32,
    last_volume: f32,
    visible: bool,
    clicks: win::ClickTimer,
    listen: Listen,
    last_save: Instant,
    last_smtc: f64,
    sync: account::SyncUi,
}

thread_local! {
    static APP: RefCell<Option<Rc<RefCell<App>>>> = const { RefCell::new(None) };
    static PUMP: Timer = Timer::default();
    static GLIDE: Timer = Timer::default();
    static IMAGES: Timer = Timer::default();
    static PUMP_UNTIL: std::cell::Cell<Instant> = std::cell::Cell::new(Instant::now());
}

/// Runs `f` with the app on the UI thread; worker threads reach it through this.
fn with_app(f: impl FnOnce(&mut App) + Send + 'static) {
    let used = api::thread_generation();
    slint::invoke_from_event_loop(move || {
        if used.is_some_and(|g| g != api::generation()) {
            return;
        }
        if let Some(app) = APP.with(|a| a.borrow().clone()) {
            f(&mut app.borrow_mut());
        }
    })
    .ok();
}

fn app_rc() -> Rc<RefCell<App>> {
    APP.with(|a| a.borrow().clone()).expect("app registered")
}

/// Keeps frames coming for `ms`: Slint's own animations stalled between input events (spike G3), so
/// hover fades, popups and the spinner get explicit redraws while they can be running.
/// Never borrows the app: it is called from inside App methods and from winit events.
fn kick_pump(ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    PUMP_UNTIL.with(|u| u.set(u.get().max(until)));
    PUMP.with(|t| {
        if t.running() {
            return;
        }
        t.start(TimerMode::Repeated, Duration::from_millis(16), || {
            let Some(app) = APP.with(|a| a.borrow().clone()) else { return };
            let loading = app.try_borrow().map(|a| a.loading).unwrap_or(false);
            if let Ok(a) = app.try_borrow()
                && let Some(ui) = a.ui.upgrade()
            {
                ui.window().request_redraw();
            }
            if Instant::now() >= PUMP_UNTIL.with(|u| u.get()) && !loading {
                PUMP.with(|t| t.stop());
            }
        });
    });
}

/// Runs `f` on the app now, or on the next turn of the event loop when the app is already borrowed
/// (Slint can call back into Rust while an App method is running).
fn soon(f: impl FnOnce(&mut App) + 'static) {
    let app = app_rc();
    match app.try_borrow_mut() {
        Ok(mut a) => f(&mut a),
        Err(_) => Timer::single_shot(Duration::ZERO, move || f(&mut app_rc().borrow_mut())),
    }
}

/// Eases a float property from `from` to `to` over `ms` (ease-out cubic) on a 16 ms timer that stops
/// when done. Slint's `animate` did not repaint these state-driven changes without input (spike G3),
/// so they are driven from Rust like the lyrics glide. Animations off: jumps straight to `to`.
fn tween(ui: &AppWindow, set: fn(&AppWindow, f32), from: f32, to: f32, ms: u64) {
    let off = ui.global::<Theme>().get_reduce_motion();
    if off || ms == 0 {
        set(ui, to);
        return;
    }
    set(ui, from);
    let start = Instant::now();
    let weak = ui.as_weak();
    let timer = Rc::new(Timer::default());
    let keep = timer.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        let Some(ui) = weak.upgrade() else { return };
        let p = (start.elapsed().as_secs_f32() / (ms as f32 / 1000.0)).min(1.0);
        let eased = 1.0 - (1.0 - p).powi(3);
        let v = from + (to - from) * eased;
        if std::env::var_os("AMBATUNE_ANIM_LOG").is_some() {
            eprintln!("tween {:.3} {v:.2}", now_ms() as f64 / 1000.0);
        }
        set(&ui, v);
        ui.window().request_redraw();
        if p >= 1.0 {
            keep.stop();
        }
    });
}

/// Fades and scales something in (menus, dialogs, toasts, pages).
fn pop_in(ui: &AppWindow, set: fn(&AppWindow, f32)) {
    tween(ui, set, 0.0, 1.0, 150);
}

fn vm<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

impl App {
    fn ui(&self) -> AppWindow {
        self.ui.upgrade().expect("window alive")
    }

    fn err_text(&self, e: &str) -> String {
        if let Some(url) = e.strip_prefix("unreachable:") {
            self.text.server_unreachable(url)
        } else if let Some(code) = e.strip_prefix("status:") {
            self.text.server_replied(code.parse().unwrap_or(0))
        } else {
            e.to_string()
        }
    }

    fn save_settings(&self) {
        profiles::save_settings(&self.root, self.settings.profile.as_deref(), &self.settings);
    }

    /// The open library's folder.
    fn profile_dir(&self) -> PathBuf {
        profiles::dir(&self.root, self.settings.profile.as_deref())
    }

    // ---- appearance and language

    fn apply_theme(&self) {
        let ui = self.ui();
        let th = ui.global::<Theme>();
        th.set_mode(match self.settings.theme.as_str() {
            "black" => ThemeMode::Black,
            "light" => ThemeMode::Light,
            _ => ThemeMode::Dark,
        });
        let (dark, light, on_dark, on_light, _adjusted) = if let Some((d, l)) = color::named_accent(&self.settings.accent) {
            (color::parse_hex(d).unwrap(), color::parse_hex(l).unwrap(), [0.0; 3], [255.0; 3], false)
        } else {
            let c = color::parse_hex(&self.settings.accent_custom).unwrap_or([30.0, 215.0, 96.0]);
            let a = color::derive_accent(c);
            (a.dark, a.light, a.on_dark, a.on_light, a.adjusted)
        };
        th.set_accent_dark(color::to_slint(dark));
        th.set_accent_light(color::to_slint(light));
        th.set_on_accent_dark(color::to_slint(on_dark));
        th.set_on_accent_light(color::to_slint(on_light));
    }

    fn lang(&self) -> Lang {
        self.settings.lang.as_deref().map_or_else(Lang::system, Lang::from_code)
    }

    fn apply_lang(&mut self) {
        let lang = self.lang();
        self.text = Text { lang };
        self.s = i18n::strings(lang);
        let ui = self.ui();
        i18n::apply(&ui.global::<L>(), &self.s);
        self.render_all();
    }

    // ---- navigation

    fn view(&self) -> &View {
        &self.history[self.idx]
    }

    fn go(&mut self, view: View) {
        self.history.truncate(self.idx + 1);
        self.history.push(view);
        self.idx = self.history.len() - 1;
        self.enter();
    }

    fn enter(&mut self) {
        let ui = self.ui();
        ui.set_can_back(self.idx > 0);
        ui.set_can_forward(self.idx + 1 < self.history.len());
        match self.view().clone() {
            View::Home => {
                ui.set_view(0);
                self.load_home();
            }
            View::List(v) => {
                ui.set_view(1);
                if v.tracks.is_none() && v.error.is_none() {
                    self.load_list();
                }
                ui.invoke_list_top();
            }
            View::Grid(g) => {
                ui.set_view(2);
                if g.items.is_none() && g.error.is_none() && !g.q.is_empty() {
                    self.load_grid();
                }
            }
            View::Lyrics => ui.set_view(3),
            View::Settings => {
                ui.set_view(4);
                ui.set_settings_page(self.settings.settings_section);
                self.render_settings();
            }
            View::Stats => ui.set_view(5),
        }
        self.render_view();
        self.render_sidebar();
        pop_in(&ui, AppWindow::set_view_fade);
    }

    fn back(&mut self) {
        if self.idx > 0 {
            self.idx -= 1;
            self.enter();
        }
    }

    fn forward(&mut self) {
        if self.idx + 1 < self.history.len() {
            self.idx += 1;
            self.enter();
        }
    }

    fn render_all(&mut self) {
        self.render_view();
        self.render_sidebar();
        self.render_now();
        self.render_panel();
    }

    fn render_view(&mut self) {
        match self.view().clone() {
            View::Home => self.render_home(),
            View::List(v) => self.render_list(&v),
            View::Grid(g) => self.render_grid(&g),
            View::Lyrics => self.render_lyrics(),
            View::Settings => self.render_settings(),
            View::Stats => self.render_stats(),
        }
        let ui = self.ui();
        let v = self.view();
        ui.set_recent_current(matches!(v, View::List(l) if l.kind == "Recent"));
        ui.set_downloads_current(matches!(v, View::List(l) if l.kind == "Downloads"));
    }

    // ---- covers

    fn cover(&mut self, tracks: &[Track], name: &str, large: bool) -> Cover {
        let mut ids: Vec<&str> = Vec::new();
        for t in tracks {
            if !ids.contains(&t.id.as_str()) {
                ids.push(&t.id);
                if ids.len() == 4 {
                    break;
                }
            }
        }
        let initial = name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        if ids.len() >= 4 {
            let px = if large { MEDIUM } else { SMALL };
            Cover {
                mosaic: true,
                a: self.images.want(&yt(ids[0]), px),
                b: self.images.want(&yt(ids[1]), px),
                c: self.images.want(&yt(ids[2]), px),
                d: self.images.want(&yt(ids[3]), px),
                initial: initial.into(),
                ..Default::default()
            }
        } else if let Some(id) = ids.first() {
            Cover { a: self.images.want(&yt(id), if large { LARGE } else { SMALL }), ..Default::default() }
        } else {
            Cover { initial: initial.into(), ..Default::default() }
        }
    }

    fn playlist_cover(&mut self, p: &Playlist, tracks: &[Track], large: bool) -> Cover {
        if p.has_cover
            && let Some(api) = &self.api
        {
            // The account is in the URL because covers are cached on disk by URL.
            let url = format!("{}/playlists/{}/cover?v={}&p={}", api.base, p.id, self.cover_version, self.settings.profile.as_deref().unwrap_or(""));
            return Cover { a: self.images.want(&url, if large { LARGE } else { SMALL }), ..Default::default() };
        }
        self.cover(tracks, &p.name, large)
    }

    // ---- home

    fn load_home(&mut self) {
        let Some(api) = self.api.clone() else { return };
        let path = format!("/home?genres={}", self.settings.genres.join(","));
        std::thread::spawn(move || {
            let res = api.get::<Home>(&path);
            // The server keeps fetching the sections it left out; they are in its cache soon.
            if res.as_ref().is_ok_and(|h| h.partial) {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_secs(1));
                    with_app(|app| app.load_home());
                });
            }
            with_app(move |app| {
                match res {
                    Ok(h) => {
                        app.home = Some(h);
                        app.home_error.clear();
                    }
                    Err(e) if app.home.is_some() => {
                        let msg = app.text.home_refresh_error(&app.err_text(&e));
                        app.toast(msg, true, Toast::None);
                    }
                    Err(e) => app.home_error = app.err_text(&e),
                }
                if matches!(app.view(), View::Home) {
                    app.render_home();
                }
            });
        });
    }

    fn card(&mut self, m: &Mix, kind: &str) -> CardData {
        CardData {
            key: format!("{kind}:{}", m.title).into(),
            title: m.title.clone().into(),
            subtitle: m.subtitle.clone().into(),
            cover: self.cover(&m.tracks, &m.title, true),
            count: m.tracks.len() as i32,
        }
    }

    fn render_home(&mut self) {
        let ui = self.ui();
        let hour = chrono_hour();
        ui.set_greeting(self.text.greeting(hour).into());
        ui.set_home_error(self.home_error.clone().into());
        ui.set_home_loading(self.home.is_none() && self.home_error.is_empty());
        let Some(home) = self.home.clone() else { return };
        let tiles: Vec<TileData> = home
            .recent
            .iter()
            .take(8)
            .map(|t| TileData { id: t.id.clone().into(), title: t.title.clone().into(), art: self.images.want(&yt(&t.id), SMALL) })
            .collect();
        let daily: Vec<CardData> = home.daily.iter().map(|m| self.card(m, "Mix")).collect();
        let mixes: Vec<CardData> = home.mixes.iter().map(|m| self.card(m, "Mix")).collect();
        let lists: Vec<CardData> = home.playlists.iter().map(|m| self.card(m, "Playlist")).collect();
        ui.set_tiles(vm(tiles));
        ui.set_daily(vm(daily));
        ui.set_mixes(vm(mixes));
        ui.set_recommended(vm(lists));
        let genres: Vec<CardData> = home.genres.iter().map(|m| self.card(m, "Playlist")).collect();
        ui.set_genre_cards(vm(genres));
        ui.set_genres_picked(!self.settings.genres.is_empty());
        // First Home on this device: offer the genre picker once, unless they synced from another.
        let shown = self.settings.look.home_sections.iter().any(|(id, on)| id == "genres" && *on);
        if shown && self.settings.genres.is_empty() && !self.settings.genres_asked {
            self.open_genres();
        }
    }

    // ---- list views

    fn open_list(&mut self, kind: &'static str, title: String, subtitle: String, tracks: Option<Vec<Track>>, load: Load, key: String) {
        self.go(View::List(ListV { kind, title, subtitle, tracks, error: None, load, playlist_id: None, key }));
    }

    fn open_channel(&mut self, name: &str, id: &str) {
        self.open_list("Channel", name.into(), String::new(), None, Load::Channel(id.into()), format!("Channel:{name}"));
    }

    fn open_recent(&mut self) {
        let title = self.text_recent();
        self.open_list("Recent", title, String::new(), None, Load::Recent, "recent".into());
    }

    fn text_recent(&self) -> String {
        i18n::strings(self.text.lang).recently_played.to_string()
    }

    fn open_liked(&mut self) {
        let title = i18n::strings(self.text.lang).liked_songs.to_string();
        self.open_list("Liked", title, String::new(), None, Load::Liked, "liked".into());
    }

    fn open_playlist(&mut self, id: i64) {
        let Some((p, tracks)) = self.playlists.as_ref().and_then(|ps| ps.iter().find(|(p, _)| p.id == id)).cloned() else { return };
        self.go(View::List(ListV {
            kind: "Playlist",
            title: p.name.clone(),
            subtitle: p.description.clone().unwrap_or_default(),
            tracks: Some(tracks),
            error: None,
            load: Load::Given,
            playlist_id: Some(id),
            key: format!("playlist:{id}"),
        }));
    }

    fn search(&mut self, q: String, kind: i32) {
        if q.trim().is_empty() {
            return;
        }
        self.settings.remember_search(&q);
        self.save_settings();
        self.ui().set_history(vm(self.settings.search_history.iter().map(SharedString::from).collect()));
        if kind == 0 {
            self.open_list("Search", q.clone(), String::new(), None, Load::Search(q), String::new());
        } else {
            self.go(View::Grid(GridV { q, kind, items: None, error: None }));
        }
    }

    fn load_list(&mut self) {
        let (Some(api), View::List(v)) = (self.api.clone(), self.view().clone()) else { return };
        let idx = self.idx;
        let load = v.load.clone();
        std::thread::spawn(move || {
            let res: Result<Vec<Track>, String> = match load {
                Load::Given => return,
                Load::Search(q) => api.get(&format!("/search?q={}&kind=tracks", enc(&q))),
                Load::Channel(id) => api.get(&format!("/channels/{}/tracks", enc(&id))),
                Load::Recent => api.get("/history"),
                Load::Liked => api.get("/likes"),
                Load::Downloads => return,
                Load::Yt(id) => api.get(&format!("/yt-playlists/{}/tracks", enc(&id))),
            };
            with_app(move |app| {
                let msg = res.as_ref().err().map(|e| app.err_text(e));
                if let Some(View::List(v)) = app.history.get_mut(idx) {
                    match res {
                        Ok(t) => v.tracks = Some(t),
                        Err(_) => v.error = msg,
                    }
                }
                if app.idx == idx {
                    app.render_view();
                }
            });
        });
    }

    fn render_list(&mut self, v: &ListV) {
        let ui = self.ui();
        let tracks = v.tracks.clone().unwrap_or_default();
        let header_cover = match (v.playlist_id, &v.tracks) {
            (Some(id), Some(t)) => match self.playlists.as_ref().and_then(|ps| ps.iter().find(|(p, _)| p.id == id)).map(|(p, _)| p.clone()) {
                Some(p) => self.playlist_cover(&p, t, true),
                None => self.cover(t, &v.title, true),
            },
            (_, Some(t)) if v.kind == "Liked" => {
                let _ = t;
                Cover { liked: true, ..Default::default() }
            }
            (_, Some(t)) => self.cover(t, &v.title, true),
            _ => Cover::default(),
        };
        let tint = tracks
            .first()
            .and_then(|t| self.images.tint(&yt(&t.id)))
            .map(color::header_tint)
            .unwrap_or_else(|| color::fallback_tint(&v.title));
        let meta = match &v.tracks {
            None => i18n::strings(self.text.lang).loading.to_string(),
            Some(t) if !t.is_empty() && v.kind != "Recent" => {
                format!("{} · {}", self.text.songs(t.len()), self.text.length(t.iter().map(|x| x.duration as u64).sum()))
            }
            Some(t) => self.text.songs(t.len()),
        };
        let s = i18n::strings(self.text.lang);
        ui.set_head(ListHead {
            kind: self.text.kind(v.kind).into(),
            title: v.title.clone().into(),
            subtitle: if v.kind == "Downloads" { self.downloads_size().into() } else { v.subtitle.clone().into() },
            meta: meta.into(),
            cover: header_cover,
            tint: color::to_slint(tint),
            loading: v.tracks.is_none() && v.error.is_none(),
            error_title: if v.kind == "Search" { s.search_failed.clone() } else { s.list_error.clone() },
            error: v.error.clone().unwrap_or_default().into(),
            empty: if v.tracks.as_ref().is_some_and(|t| t.is_empty()) { self.text.empty(v.kind, &v.title).into() } else { SharedString::new() },
            search: v.kind == "Search",
            search_kind: 0,
            extra_head: if v.kind == "Downloads" { self.s.dl_status.clone() } else { SharedString::new() },
            reorderable: v.kind == "Playlist",
            yt: matches!(v.load, Load::Yt(_)),
            key: self.view_key(v).into(),
        });
        // Row 0 is the header placeholder; thumbnails arrive per row through row-art.
        let rows: Vec<TrackRow> = std::iter::once(TrackRow::default())
            .chain(tracks.iter().map(|t| TrackRow {
                id: t.id.clone().into(),
                title: t.title.clone().into(),
                channel: t.channel.clone().into(),
                duration: clock(t.duration).into(),
                art: self.images.peek(&yt(&t.id), SMALL).unwrap_or_default(),
                dl: self.dl_mark(&t.id),
                extra: if v.kind == "Downloads" { self.download_extra(&t.id).into() } else { SharedString::new() },
            }))
            .collect();
        ui.set_rows(vm(rows));
    }

    fn view_key(&self, v: &ListV) -> String {
        if !v.key.is_empty() { v.key.clone() } else { format!("{}:{}", v.kind, v.title) }
    }

    fn row_art(&mut self, i: usize) {
        let ui = self.ui();
        let rows = ui.get_rows();
        if let Some(mut r) = rows.row_data(i)
            && r.art.size().width == 0
            && !r.id.is_empty()
        {
            r.art = self.images.want(&yt(&r.id), SMALL);
            if r.art.size().width > 0 {
                rows.set_row_data(i, r);
            }
        }
    }

    // ---- search grid

    fn load_grid(&mut self) {
        let (Some(api), View::Grid(g)) = (self.api.clone(), self.view().clone()) else { return };
        let idx = self.idx;
        std::thread::spawn(move || {
            let res: Result<Vec<GridItem>, String> = if g.kind == 1 {
                api.get::<Vec<ChannelResult>>(&format!("/search?q={}&kind=channels", enc(&g.q))).map(|v| v.into_iter().map(GridItem::Channel).collect())
            } else {
                api.get::<Vec<PlaylistResult>>(&format!("/search?q={}&kind=playlists", enc(&g.q))).map(|v| v.into_iter().map(GridItem::Playlist).collect())
            };
            with_app(move |app| {
                let msg = res.as_ref().err().map(|e| app.err_text(e));
                if let Some(View::Grid(g)) = app.history.get_mut(idx) {
                    match res {
                        Ok(items) => g.items = Some(items),
                        Err(_) => g.error = msg,
                    }
                }
                if app.idx == idx {
                    app.render_view();
                }
            });
        });
    }

    fn render_grid(&mut self, g: &GridV) {
        let ui = self.ui();
        ui.set_grid_query(g.q.clone().into());
        ui.set_grid_kind(g.kind);
        ui.set_grid_loading(g.items.is_none() && g.error.is_none() && !g.q.is_empty());
        ui.set_grid_error(g.error.clone().unwrap_or_default().into());
        let empty = g.items.as_ref().is_some_and(|i| i.is_empty());
        ui.set_grid_empty(if empty { self.text.empty("Search", &g.q).into() } else { SharedString::new() });
        let s = i18n::strings(self.text.lang);
        let cards: Vec<CardData> = g
            .items
            .clone()
            .unwrap_or_default()
            .iter()
            .map(|it| match it {
                GridItem::Channel(c) => CardData {
                    key: SharedString::new(),
                    title: c.name.clone().into(),
                    subtitle: s.kind_channel.clone(),
                    cover: Cover {
                        round: true,
                        a: c.thumbnail.as_deref().map(|u| self.images.want(u, LARGE)).unwrap_or_default(),
                        initial: c.name.chars().next().map(|x| x.to_uppercase().to_string()).unwrap_or_default().into(),
                        ..Default::default()
                    },
                    count: 0,
                },
                GridItem::Playlist(p) => CardData {
                    key: SharedString::new(),
                    title: p.title.clone().into(),
                    subtitle: p.channel.clone().into(),
                    cover: Cover { a: p.thumbnail.as_deref().map(|u| self.images.want(&small_thumb(u), LARGE)).unwrap_or_default(), ..Default::default() },
                    count: 0,
                },
            })
            .collect();
        ui.set_grid_cards(vm(cards));
    }

    // ---- sidebar

    fn load_playlists(&mut self) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.get::<Vec<Playlist>>("/playlists").and_then(|list| {
                list.into_iter().map(|p| api.get::<Vec<Track>>(&format!("/playlists/{}/tracks", p.id)).map(|t| (p, t))).collect::<Result<Vec<_>, _>>()
            });
            with_app(move |app| {
                match res {
                    Ok(p) => {
                        app.playlists = Some(p);
                        app.playlists_error.clear();
                    }
                    Err(e) => app.playlists_error = app.err_text(&e),
                }
                app.render_sidebar();
            });
        });
    }

    fn load_likes(&mut self) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let ids = api.get::<Vec<String>>("/likes/ids").unwrap_or_default();
            with_app(move |app| {
                app.likes = ids.into_iter().collect();
                app.render_sidebar();
                app.render_now();
            });
        });
    }

    fn render_sidebar(&mut self) {
        let ui = self.ui();
        let active_pl = match self.view() {
            View::List(v) => v.playlist_id,
            _ => None,
        };
        let liked_active = matches!(self.view(), View::List(v) if v.kind == "Liked");
        let s = i18n::strings(self.text.lang);
        ui.set_liked(PlRow {
            id: -1,
            key: "liked".into(),
            name: s.liked_songs.clone(),
            meta: self.text.playlist_meta(self.likes.len()).into(),
            cover: Cover { liked: true, ..Default::default() },
            count: self.likes.len() as i32,
            active: liked_active,
        });
        ui.set_playlists_loading(self.playlists.is_none() && self.playlists_error.is_empty());
        ui.set_playlists_error(if self.playlists.is_none() { self.playlists_error.clone().into() } else { SharedString::new() });
        let rows: Vec<PlRow> = self
            .playlists
            .clone()
            .unwrap_or_default()
            .iter()
            .map(|(p, t)| PlRow {
                id: p.id as i32,
                key: format!("playlist:{}", p.id).into(),
                name: p.name.clone().into(),
                meta: self.text.playlist_meta(t.len()).into(),
                cover: self.playlist_cover(p, t, false),
                count: t.len() as i32,
                active: active_pl == Some(p.id),
            })
            .collect();
        ui.set_playlists(vm(rows));
        let rail = self.settings.sidebar == "collapsed";
        let want = if rail { 72.0 } else { self.settings.look.sidebar_width.clamp(220, 480) as f32 };
        let have = ui.get_side_w();
        if (have - want).abs() > 0.5 {
            // Collapse/expand eases the width; the rail content switches at the start (or end) of it.
            tween(&ui, AppWindow::set_side_w, have, want, 250);
        }
        ui.set_rail(rail);
    }

    // ---- images arriving

    fn images_arrived(&mut self) {
        if !self.images_dirty || !self.visible {
            return;
        }
        self.images_dirty = false;
        match self.view().clone() {
            View::Home => self.render_home(),
            View::Grid(g) => self.render_grid(&g),
            View::List(v) => {
                // Header cover and tint; rows fill in place so the list keeps its scroll position.
                let ui = self.ui();
                let mut head = ui.get_head();
                let rows = ui.get_rows();
                if let Some(t) = &v.tracks {
                    head.cover = match v.playlist_id.and_then(|id| self.playlists.as_ref()?.iter().find(|(p, _)| p.id == id).map(|(p, _)| p.clone())) {
                        Some(p) => self.playlist_cover(&p, t, true),
                        None if v.kind == "Liked" => Cover { liked: true, ..Default::default() },
                        None => self.cover(t, &v.title, true),
                    };
                    if let Some(avg) = t.first().and_then(|x| self.images.tint(&yt(&x.id))) {
                        head.tint = color::to_slint(color::header_tint(avg));
                    }
                    ui.set_head(head);
                }
                for i in 1..rows.row_count() {
                    if let Some(mut r) = rows.row_data(i)
                        && r.art.size().width == 0
                        && let Some(img) = self.images.peek(&yt(&r.id), SMALL)
                    {
                        r.art = img;
                        rows.set_row_data(i, r);
                    }
                }
            }
            View::Lyrics => self.render_lyrics(),
            View::Settings => {}
            View::Stats => self.render_stats(),
        }
        self.render_sidebar();
        self.render_now();
        self.render_panel();
    }

    // ---- toasts

    fn toast(&mut self, text: String, error: bool, action: Toast) {
        self.toast_id += 1;
        let id = self.toast_id;
        let label = match action {
            Toast::None => String::new(),
            Toast::OpenPlaylist(_) => self.s.view.to_string(),
            Toast::Update => self.s.update_now.to_string(),
        };
        let sticky = matches!(action, Toast::Update);
        self.toasts.push((id, text, error, label, action));
        while self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
        self.render_toasts();
        pop_in(&self.ui(), AppWindow::set_toast_pop);
        if sticky {
            return;
        }
        Timer::single_shot(Duration::from_secs(6), move || {
            if let Some(app) = APP.with(|a| a.borrow().clone()) {
                let mut a = app.borrow_mut();
                a.toasts.retain(|t| t.0 != id);
                a.render_toasts();
            }
        });
    }

    fn render_toasts(&self) {
        let items: Vec<ToastData> = self
            .toasts
            .iter()
            .map(|(id, text, error, label, _)| ToastData { id: *id, text: text.clone().into(), error: *error, action: label.clone().into() })
            .collect();
        self.ui().set_toasts(vm(items));
    }

    // ---- playback

    /// The open playlist's id when the current view is one of the user's playlists.
    fn list_playlist(&self) -> Option<i64> {
        match self.view() {
            View::List(v) if v.kind == "Playlist" => v.playlist_id,
            _ => None,
        }
    }

    /// Drag or Alt+arrow in the queue panel: moves an upcoming song by `delta` songs.
    fn queue_reorder(&mut self, pos: usize, delta: i32) {
        let first = self.q.pos + 1;
        if pos < first || pos >= self.q.order.len() {
            return;
        }
        let to = (pos as i64 + delta as i64).clamp(first as i64, self.q.order.len() as i64 - 1) as usize;
        if to == pos {
            return;
        }
        let entry = self.q.order.remove(pos);
        self.q.order.insert(to, entry);
        self.forget_queued();
        if !self.loading {
            self.queue_next();
        }
        self.render_panel();
    }

    fn quality(&self) -> &'static str {
        if self.settings.quality == "saver" { "saver" } else { "high" }
    }

    fn media(&self, t: &Track) -> Option<Media> {
        let api = self.api.as_ref()?;
        Some(Media { input: Input::Url(format!("{}/tracks/{}/stream?quality={}", api.base, enc(&t.id), self.quality())), ext: None })
    }

    /// Opens the current song on a worker (HTTP + probe can take seconds) and starts it when ready.
    fn start_current(&mut self, from: f64, paused: bool) {
        let Some(t) = self.q.current().cloned() else { return };
        let Some(media) = self.media(&t) else { return };
        let Some(rate) = self.engine.as_ref().map(|e| e.rate) else { return };
        self.flush_listen();
        self.listen = Listen { track: Some(t.clone()), started_at: now_ms() / 1000, heard: 0.0, last: None };
        self.q.played.insert(t.id.clone());
        self.forget_queued();
        self.loading = true;
        self.playing = !paused;
        self.position = from;
        self.duration = t.duration as f64;
        let epoch = self.epoch;
        std::thread::spawn(move || {
            let res = audio::deck::spawn(&media, rate, from);
            with_app(move |app| app.opened(epoch, res, paused));
        });
        self.now_changed(&t);
        kick_pump(200);
    }

    fn opened(&mut self, epoch: u64, res: Result<audio::deck::DeckFeed, String>, paused: bool) {
        if epoch != self.epoch {
            return;
        }
        self.loading = false;
        let Some(t) = self.q.current().cloned() else { return };
        match res {
            Ok(feed) => {
                self.failures = 0;
                if let Some(d) = feed.duration_frames.zip(self.engine.as_ref().map(|e| e.rate)) {
                    self.duration = d.0 as f64 / d.1 as f64;
                }
                if let Some(e) = &self.engine {
                    e.pause(paused);
                    e.play_feed(feed);
                }
                self.playing = !paused;
                if !paused {
                    self.report_history(&t);
                }
                self.queue_next();
            }
            Err(e) => {
                eprintln!("open {}: {e}", t.id);
                self.failures += 1;
                self.playing = false;
                if self.failures == 1 && self.try_alternative(t.clone(), paused) {
                    // Retried with another upload; its outcome lands here again.
                } else if self.failures >= 3 {
                    let msg = self.text.play_failed_stop(&t.title);
                    self.toast(msg, true, Toast::None);
                } else {
                    let msg = self.text.play_failed_skip(&t.title);
                    self.toast(msg, true, Toast::None);
                    self.next(false);
                }
            }
        }
        self.render_now();
        self.sync_os();
    }

    /// The pre-opened song no longer follows (new song, queue edited): the engine drops it too, or
    /// it would hand over to it while the app still shows the old one.
    fn forget_queued(&mut self) {
        self.epoch += 1;
        self.queued_pos = None;
        if let Some(e) = &self.engine {
            e.unqueue();
        }
    }

    /// Pre-opens the following song on a worker so the engine can hand over gaplessly or crossfade.
    fn queue_next(&mut self) {
        let pos = if self.q.repeat == Repeat::One { Some(self.q.pos) } else { self.q.next_pos() };
        let Some(pos) = pos else {
            self.prefetch_radio();
            return;
        };
        if self.q.order.len() - self.q.pos <= RADIO_AHEAD {
            self.prefetch_radio();
        }
        let (Some(t), Some(rate)) = (self.q.track_at(pos).cloned(), self.engine.as_ref().map(|e| e.rate)) else { return };
        let Some(media) = self.media(&t) else { return };
        let epoch = self.epoch;
        std::thread::spawn(move || {
            let res = audio::deck::spawn(&media, rate, 0.0);
            with_app(move |app| {
                if epoch != app.epoch {
                    return;
                }
                if let (Ok(feed), Some(e)) = (res, &app.engine) {
                    e.queue_feed(feed);
                    app.queued_pos = Some(pos);
                }
            });
        });
        self.prefetch(&t);
    }

    /// The engine already switched decks (natural end, gapless or crossfaded).
    fn advanced(&mut self) {
        let Some(pos) = self.queued_pos.take() else { return };
        self.q.pos = pos;
        self.epoch += 1;
        self.position = 0.0;
        let Some(t) = self.q.current().cloned() else { return };
        self.flush_listen();
        self.listen = Listen { track: Some(t.clone()), started_at: now_ms() / 1000, heard: 0.0, last: None };
        self.q.played.insert(t.id.clone());
        self.duration = t.duration as f64;
        self.playing = true;
        self.report_history(&t);
        self.now_changed(&t);
        self.queue_next();
    }

    fn next(&mut self, user: bool) {
        if self.q.current().is_none() {
            return;
        }
        let want = self.q.next_pos();
        if want.is_some() && want == self.queued_pos && self.q.repeat != Repeat::One {
            // The next song is open already: the engine skips to it at once.
            if let Some(e) = &self.engine {
                e.pause(false);
                e.skip();
            }
            return;
        }
        if self.q.advance() {
            self.start_current(0.0, false);
        } else if !self.radio_busy && self.settings.autoplay != "off" {
            let seed = self.q.current().cloned().expect("checked above");
            self.load_radio(seed, true);
        } else if !user {
            self.playing = false;
            self.render_now();
        }
    }

    fn prev(&mut self) {
        if self.q.current().is_none() {
            return;
        }
        if self.position > 3.0 || self.q.pos == 0 {
            self.seek(0.0);
            return;
        }
        self.q.back();
        self.start_current(0.0, false);
    }

    fn seek(&mut self, secs: f64) {
        if let Some(e) = &self.engine {
            e.seek(secs);
        }
        self.position = secs;
        self.listen.last = None;
        self.set_lyrics_following(true);
        self.sync_lyrics(true);
        self.render_progress();
        self.sync_os();
    }

    fn toggle_play(&mut self) {
        if self.q.current().is_none() {
            return;
        }
        if self.loading {
            return;
        }
        self.playing = !self.playing;
        if let Some(e) = &self.engine {
            e.pause(!self.playing);
        }
        self.listen.last = None;
        self.render_now();
        self.sync_os();
        self.tick_lyrics_anim();
    }

    fn play_list(&mut self, tracks: Vec<Track>, start: usize, label: String, key: String) {
        if tracks.is_empty() {
            return;
        }
        self.q.start(&tracks, start, &label, &key);
        self.radio_busy = false;
        self.start_current(0.0, false);
        self.render_panel();
    }

    /// A search result plays alone and pulls similar songs in behind it.
    fn play_radio(&mut self, t: Track) {
        let label = self.text.radio_label(&t.title);
        self.q.start(std::slice::from_ref(&t), 0, &label, "");
        self.radio_busy = false;
        self.start_current(0.0, false);
        self.load_radio(t, false);
    }

    fn prefetch_radio(&mut self) {
        if self.settings.autoplay == "off" || self.q.repeat != Repeat::Off || self.radio_busy {
            return;
        }
        if let Some(last) = self.q.order.last().and_then(|&i| self.q.queue.get(i)).cloned() {
            self.load_radio(last, false);
        }
    }

    /// Appends songs like `seed`; `then_next` continues playback once they arrive (queue had ended).
    fn load_radio(&mut self, seed: Track, then_next: bool) {
        if !self.q.radio_seeds.insert(seed.id.clone()) {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.radio_busy = true;
        self.render_panel();
        let session = self.q.session;
        let artist = self.q.artist.clone();
        std::thread::spawn(move || {
            let artist = artist.map(|a| format!("?artist={}", enc(&a))).unwrap_or_default();
            let res = api.get::<Vec<Track>>(&format!("/tracks/{}/radio{artist}", enc(&seed.id)));
            with_app(move |app| {
                app.radio_busy = false;
                if session != app.q.session {
                    return;
                }
                match res {
                    Ok(tracks) => {
                        let label = app.text.radio_label(&seed.title);
                        let tracks: Vec<Track> = tracks.into_iter().filter(|t| !app.is_hidden(t)).collect();
                        let added = app.q.append(tracks, &label, false);
                        if added == 0 {
                            let msg = app.text.no_more_like(&seed.title);
                            app.toast(msg, false, Toast::None);
                        } else if then_next {
                            app.next(false);
                        } else if app.queued_pos.is_none() && !app.loading {
                            app.queue_next();
                        }
                    }
                    Err(e) => {
                        let msg = app.text.radio_error(&seed.title, &app.err_text(&e));
                        app.toast(msg, true, Toast::None);
                    }
                }
                app.render_panel();
            });
        });
    }

    /// Asks for another verified upload of `t` and plays it in its place; false when that can't start.
    fn try_alternative(&mut self, t: Track, paused: bool) -> bool {
        let Some(api) = self.api.clone() else { return false };
        let (session, pos) = (self.q.session, self.q.pos);
        self.loading = true;
        std::thread::spawn(move || {
            let q = format!("title={}&channel={}", enc(&t.title), enc(&t.channel));
            let res = api.get::<Option<Track>>(&format!("/tracks/{}/alternative?{q}", enc(&t.id)));
            with_app(move |app| {
                if session != app.q.session || pos != app.q.pos {
                    return;
                }
                app.loading = false;
                match (res, app.q.order.get(pos).copied()) {
                    (Ok(Some(alt)), Some(idx)) => {
                        app.q.queue[idx] = alt;
                        app.start_current(0.0, paused);
                    }
                    _ => {
                        let msg = app.text.play_failed_skip(&t.title);
                        app.toast(msg, true, Toast::None);
                        app.next(false);
                    }
                }
            });
        });
        true
    }

    /// Artist playback: the artist's albums in turn with related artists mixed in; autoplay
    /// keeps the artist in the lead.
    fn play_artist(&mut self, channel_id: String, name: String, key: String) {
        let Some(api) = self.api.clone() else { return };
        self.radio_busy = true;
        self.render_panel();
        let session = self.q.session;
        std::thread::spawn(move || {
            let res = api.get::<Vec<Track>>(&format!("/channels/{}/radio", enc(&channel_id)));
            with_app(move |app| {
                app.radio_busy = false;
                // Something else started playing while the artist loaded.
                if session != app.q.session {
                    app.render_panel();
                    return;
                }
                match res {
                    Ok(tracks) => {
                        let tracks: Vec<Track> = tracks.into_iter().filter(|t| !app.is_hidden(t)).collect();
                        let label = app.text.radio_label(&name);
                        app.play_list(tracks, 0, label, key);
                        app.q.artist = Some(channel_id);
                    }
                    Err(e) => {
                        let msg = app.text.radio_error(&name, &app.err_text(&e));
                        app.toast(msg, true, Toast::None);
                        app.render_panel();
                    }
                }
            });
        });
    }

    fn add_to_queue(&mut self, t: Track) {
        let label = self.text.next_in_queue();
        if self.q.current().is_none() {
            self.play_list(vec![t], 0, label, String::new());
            return;
        }
        self.q.add_next(t, &label);
        // The pre-opened next song may no longer be next.
        self.forget_queued();
        self.queue_next();
        self.render_panel();
        let msg = self.text.added_to_queue();
        self.toast(msg, false, Toast::None);
    }

    fn report_history(&mut self, t: &Track) {
        let Some(api) = self.api.clone() else { return };
        let t = t.clone();
        std::thread::spawn(move || {
            // History feeds Home recommendations; a failed write must not interrupt playback.
            if api.post::<_, serde_json::Value>("/history", &t).is_ok() {
                with_app(|app| {
                    if app.panel == 1 {
                        app.load_recent_panel();
                    }
                });
            }
        });
    }

    fn take_listen(&mut self) -> Option<NewListen> {
        let track = self.listen.track.take()?;
        // Seeking back and replaying can add up past the song's length, which the server refuses.
        let heard = if track.duration > 0 { self.listen.heard.min(f64::from(track.duration)) } else { self.listen.heard };
        (heard >= 1.0).then(|| NewListen { track, started_at: self.listen.started_at, seconds: heard.round() })
    }

    fn flush_listen(&mut self) {
        let Some(body) = self.take_listen() else { return };
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            api.post::<_, serde_json::Value>("/listens", &body).ok();
        });
    }

    fn prefetch(&mut self, t: &Track) {
        let Some(api) = self.api.clone() else { return };
        if self.meta.contains_key(&t.id) {
            return;
        }
        let t = t.clone();
        std::thread::spawn(move || {
            let q = format!("title={}&channel={}&duration={}", enc(&t.title), enc(&t.channel), t.duration);
            if let Ok(m) = api.get::<SongMeta>(&format!("/tracks/{}/meta?{q}", enc(&t.id))) {
                with_app(move |app| {
                    app.meta.insert(t.id.clone(), m);
                    if app.q.current().is_some_and(|c| c.id == t.id) {
                        app.sync_os();
                    }
                });
            }
        });
    }

    /// Title bar, lyrics, quality badge, SMTC and Discord follow a new current song.
    fn now_changed(&mut self, t: &Track) {
        self.render_now();
        self.render_panel();
        self.prefetch(t);
        self.load_lyrics(t);
        if !self.quality.contains_key(&t.id)
            && let Some(api) = self.api.clone()
        {
            let id = t.id.clone();
            let q = self.quality();
            std::thread::spawn(move || {
                let f = api.get::<serde_json::Value>(&format!("/tracks/{}/format?quality={q}", enc(&id)));
                with_app(move |app| {
                    if let Ok(f) = f {
                        let codec = f["codec"].as_str().unwrap_or("").to_uppercase();
                        let kbps = f["bitrate_kbps"].as_f64().unwrap_or(0.0).round();
                        app.quality.insert(id, format!("{codec} · {kbps} kbps"));
                        app.render_now();
                    }
                });
            });
        }
        if let Some(m) = self.smtc.as_mut() {
            m.now_playing(&t.title, &t.channel, &images::yt(&t.id), Duration::from_secs(t.duration as u64));
        }
        self.sync_os();
    }

    fn render_now(&mut self) {
        let ui = self.ui();
        let t = self.q.current().cloned();
        ui.set_has_track(t.is_some());
        ui.set_is_playing(self.playing && !self.loading && t.is_some());
        ui.set_loading(self.loading);
        ui.set_playing_id(t.as_ref().map(|t| t.id.clone()).unwrap_or_default().into());
        ui.set_context_key(self.q.context_key.clone().into());
        ui.set_shuffle(self.q.shuffle);
        ui.set_repeat(match self.q.repeat {
            Repeat::Off => 0,
            Repeat::All => 1,
            Repeat::One => 2,
        });
        ui.set_volume(self.volume);
        if let Some(t) = t {
            ui.set_now(NowPlaying {
                id: t.id.clone().into(),
                title: t.title.clone().into(),
                channel: t.channel.clone().into(),
                art: if self.visible { self.images.want(&yt(&t.id), SMALL) } else { Image::default() },
                quality: self.quality.get(&t.id).cloned().unwrap_or_default().into(),
                liked: self.likes.contains(&t.id),
            });
        }
        self.render_progress();
    }

    fn render_progress(&self) {
        let ui = self.ui();
        ui.set_position(self.position as f32);
        ui.set_duration(self.duration as f32);
    }

    /// The sleep timer's fade multiplies the user's volume without changing the saved setting.
    fn apply_volume(&self) {
        if let Some(e) = &self.engine {
            e.set_volume(self.volume * self.sleep_scale);
        }
    }

    fn set_volume(&mut self, v: f32) {
        self.volume = (v * 100.0).round().clamp(0.0, 100.0) / 100.0;
        if self.volume > 0.0 {
            self.last_volume = self.volume;
        }
        self.apply_volume();
        self.settings.volume = self.volume;
        self.ui().set_volume(self.volume);
    }

    /// SMTC, Discord and the tray tooltip.
    fn sync_os(&mut self) {
        let t = self.q.current().cloned();
        let live = self.playing && !self.loading;
        if let Some(m) = self.smtc.as_mut() {
            m.playback(live, Duration::from_secs_f64(self.position));
        }
        match t {
            Some(t) if live && self.settings.discord != "off" => {
                let (song, artist) = self.song_info(&t);
                let start = now_ms() - (self.position * 1000.0) as i64;
                let thumb = self.meta.get(&t.id).and_then(|m| m.artwork.clone()).unwrap_or_else(|| yt(&t.id));
                self.discord
                    .send(discord::Msg::Update(discord::Now {
                        title: song,
                        artist,
                        thumbnail: thumb,
                        video_id: t.id.clone(),
                        start_ms: start,
                        end_ms: start + (self.duration * 1000.0) as i64,
                    }))
                    .ok();
            }
            _ => {
                self.discord.send(discord::Msg::Clear).ok();
            }
        }
    }

    fn song_info(&self, t: &Track) -> (String, String) {
        if let Some(m) = self.meta.get(&t.id) {
            return (m.song.clone(), m.artist.clone());
        }
        song_info(&t.title, &t.channel)
    }

    // ---- likes and playlists

    fn toggle_like(&mut self, t: Track) {
        let Some(api) = self.api.clone() else { return };
        let was = self.likes.contains(&t.id);
        if was {
            self.likes.remove(&t.id);
        } else {
            self.likes.insert(t.id.clone());
            let ui = self.ui();
            ui.set_like_pop(true);
            let weak = ui.as_weak();
            Timer::single_shot(Duration::from_millis(150), move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_like_pop(false);
                }
            });
            kick_pump(400);
        }
        self.render_now();
        self.render_sidebar();
        std::thread::spawn(move || {
            let res = if was { api.delete(&format!("/likes/{}", enc(&t.id))) } else { api.put(&format!("/likes/{}", enc(&t.id)), &t) };
            with_app(move |app| {
                match res {
                    Ok(()) => {
                        if !was && app.settings.auto_download == "on" && app.download_status(&t.id).is_none() {
                            app.download(t.clone());
                        }
                        let msg = app.text.liked(!was);
                        app.toast(msg, false, Toast::None);
                        if matches!(app.view(), View::List(v) if v.kind == "Liked") {
                            if let View::List(v) = &mut app.history[app.idx] {
                                v.tracks = None;
                            }
                            app.load_list();
                            app.render_view();
                        }
                    }
                    Err(e) => {
                        if was {
                            app.likes.insert(t.id.clone());
                        } else {
                            app.likes.remove(&t.id);
                        }
                        let msg = app.text.like_error(&app.err_text(&e));
                        app.toast(msg, true, Toast::None);
                    }
                }
                app.render_now();
                app.render_sidebar();
            });
        });
    }

    fn create_playlist(&mut self, name: String, with: Option<Track>) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.post::<_, Playlist>("/playlists", &shared::NewPlaylist { name, description: None }).and_then(|p| {
                if let Some(t) = &with {
                    api.post::<_, serde_json::Value>(&format!("/playlists/{}/tracks", p.id), t)?;
                }
                Ok(p)
            });
            with_app(move |app| match res {
                Ok(p) => {
                    app.load_playlists();
                    if with.is_some() {
                        let msg = app.text.added_to(&p.name);
                        app.toast(msg, false, Toast::OpenPlaylist(p.id));
                    } else {
                        app.go(View::List(ListV {
                            kind: "Playlist",
                            title: p.name.clone(),
                            subtitle: String::new(),
                            tracks: Some(Vec::new()),
                            error: None,
                            load: Load::Given,
                            playlist_id: Some(p.id),
                            key: format!("playlist:{}", p.id),
                        }));
                    }
                }
                Err(e) => {
                    let msg = app.text.create_error(&app.err_text(&e));
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    fn add_to_playlist(&mut self, id: i64, t: Track, confirmed: bool) {
        let Some((p, tracks)) = self.playlists.as_ref().and_then(|ps| ps.iter().find(|(p, _)| p.id == id)).cloned() else { return };
        if !confirmed && tracks.iter().any(|x| x.id == t.id) {
            let s = self.s.clone();
            let text = self.text.already_added(&t.title, &p.name);
            self.confirm_dialog(&s.already_added_title, &text, &s.add_anyway, false, Confirm::AddDuplicate(id, t));
            return;
        }
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.post::<_, serde_json::Value>(&format!("/playlists/{id}/tracks"), &t);
            with_app(move |app| match res {
                Ok(_) => {
                    let msg = app.text.added_to(&p.name);
                    app.toast(msg, false, Toast::None);
                    app.refresh_playlist(id);
                }
                Err(e) => {
                    let msg = app.text.add_error(&p.name, &app.err_text(&e));
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    fn remove_from_playlist(&mut self, id: i64, index: usize) {
        let Some(api) = self.api.clone() else { return };
        let name = self.playlists.as_ref().and_then(|ps| ps.iter().find(|(p, _)| p.id == id)).map(|(p, _)| p.name.clone()).unwrap_or_default();
        std::thread::spawn(move || {
            let res = api.delete(&format!("/playlists/{id}/tracks/{index}"));
            with_app(move |app| match res {
                Ok(()) => {
                    let msg = app.text.removed_from(&name);
                    app.toast(msg, false, Toast::None);
                    app.refresh_playlist(id);
                }
                Err(e) => {
                    let msg = app.text.remove_error(&app.err_text(&e));
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    fn refresh_playlist(&mut self, id: i64) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.get::<Vec<Track>>(&format!("/playlists/{id}/tracks"));
            with_app(move |app| {
                let Ok(tracks) = res else { return };
                if let Some(entry) = app.playlists.as_mut().and_then(|ps| ps.iter_mut().find(|(p, _)| p.id == id)) {
                    entry.1 = tracks.clone();
                }
                let idx = app.idx;
                if let View::List(v) = &mut app.history[idx]
                    && v.playlist_id == Some(id)
                {
                    v.tracks = Some(tracks);
                    app.render_view();
                }
                app.render_sidebar();
            });
        });
    }

    fn save_yt(&mut self) {
        let (Some(api), View::List(v)) = (self.api.clone(), self.view().clone()) else { return };
        let Load::Yt(id) = v.load else { return };
        std::thread::spawn(move || {
            let res = api.post::<_, Playlist>("/playlists/import", &shared::ImportPlaylist { url: format!("https://www.youtube.com/playlist?list={id}") });
            with_app(move |app| match res {
                Ok(p) => {
                    app.load_playlists();
                    let msg = app.text.saved_playlist(&p.name);
                    app.toast(msg, false, Toast::OpenPlaylist(p.id));
                }
                Err(e) => {
                    let msg = app.text.import_error(&app.err_text(&e));
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    // ---- side panel

    fn set_panel(&mut self, p: i32) {
        self.panel = p;
        let ui = self.ui();
        ui.set_panel(p);
        if p >= 0 {
            ui.set_last_panel(p);
        }
        let have = ui.get_panel_open();
        let want = if p >= 0 { 1.0 } else { 0.0 };
        if have != want {
            tween(&ui, AppWindow::set_panel_open, have, want, 250);
        }
        if p == 1 {
            self.load_recent_panel();
        }
        self.render_panel();
    }

    fn load_recent_panel(&mut self) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.get::<Vec<Track>>("/history");
            with_app(move |app| {
                app.recent = Some(res.map_err(|e| app.err_text(&e)));
                app.render_panel();
            });
        });
    }

    fn qitem(&mut self, kind: i32, text: String) -> QItem {
        QItem { kind, text: text.into(), pos: -1, ..Default::default() }
    }

    fn song_item(&mut self, t: &Track, pos: usize, current: bool, removable: bool) -> QItem {
        QItem {
            kind: 1,
            id: t.id.clone().into(),
            title: t.title.clone().into(),
            channel: t.channel.clone().into(),
            art: if self.visible { self.images.want(&yt(&t.id), SMALL) } else { Image::default() },
            pos: pos as i32,
            current,
            removable,
            ..Default::default()
        }
    }

    fn render_panel(&mut self) {
        if self.panel < 0 {
            return;
        }
        let s = i18n::strings(self.text.lang);
        let ui = self.ui();
        if self.panel == 0 {
            let mut items = Vec::new();
            match self.q.current().cloned() {
                None => items.push(self.qitem(2, s.queue_empty.to_string())),
                Some(cur) => {
                    items.push(self.qitem(0, s.now_playing.to_string()));
                    let cur_item = self.song_item(&cur, self.q.pos, true, false);
                    items.push(cur_item);
                    let from = self.q.labels[self.q.order[self.q.pos]].clone();
                    let next_label = self.q.order.get(self.q.pos + 1).map(|&i| self.q.labels[i].clone());
                    if next_label.as_deref() != Some(from.as_str()) {
                        let mut note = self.qitem(2, self.text.playing_from(&from));
                        note.pos = -2;
                        items.push(note);
                    }
                    let mut group: Option<String> = None;
                    for pos in self.q.pos + 1..self.q.order.len() {
                        let idx = self.q.order[pos];
                        let label = self.q.labels[idx].clone();
                        if group.as_deref() != Some(label.as_str()) {
                            let head = if self.q.manual.contains(&idx) { label.clone() } else { self.text.next_from(&label) };
                            items.push(self.qitem(0, head));
                            group = Some(label);
                        }
                        let t = self.q.queue[idx].clone();
                        let it = self.song_item(&t, pos, false, true);
                        items.push(it);
                    }
                    if self.radio_busy {
                        items.push(self.qitem(2, s.finding_similar.to_string()));
                    } else if group.is_none() {
                        items.push(self.qitem(0, s.next_up.to_string()));
                        let note = if self.q.repeat == Repeat::Off { s.nothing_after.to_string() } else { s.queue_restarts.to_string() };
                        items.push(self.qitem(2, note));
                    }
                }
            }
            ui.set_queue_items(vm(items));
        } else {
            let items = match self.recent.clone() {
                None => vec![self.qitem(2, s.loading.to_string())],
                Some(Err(e)) => vec![self.qitem(2, self.text.recent_load_error(&e))],
                Some(Ok(t)) if t.is_empty() => vec![self.qitem(2, s.empty_recent.to_string())],
                Some(Ok(t)) => t.iter().enumerate().map(|(i, t)| self.song_item(t, i, false, false)).collect(),
            };
            ui.set_recent_items(vm(items));
        }
    }

    // ---- lyrics

    fn load_lyrics(&mut self, t: &Track) {
        if self.lyrics.track_id == t.id {
            return;
        }
        self.lyrics.track_id = t.id.clone();
        self.set_lyrics_following(true);
        self.lyrics.state = 1;
        self.lyrics.active = -1;
        self.lyric_lines.clear();
        self.lyrics.times.clear();
        self.render_lyrics();
        let Some(api) = self.api.clone() else { return };
        let t = t.clone();
        std::thread::spawn(move || {
            let q = format!("title={}&channel={}&duration={}", enc(&t.title), enc(&t.channel), t.duration);
            let res = api.get::<Lyrics>(&format!("/tracks/{}/lyrics?{q}", enc(&t.id)));
            with_app(move |app| {
                if app.lyrics.track_id != t.id {
                    return;
                }
                let ui = app.ui();
                match res {
                    Ok(Lyrics { synced: Some(s), .. }) if !s.is_empty() => {
                        app.lyric_lines = lyrics::with_breaks(&s);
                        app.lyrics.times = app.lyric_lines.iter().map(|l| l.t).collect();
                        app.lyrics.state = 2;
                    }
                    Ok(Lyrics { plain: Some(p), .. }) if !p.is_empty() => {
                        ui.set_lyric_plain(p.into());
                        app.lyrics.state = 3;
                    }
                    Ok(_) => app.lyrics.state = 4,
                    Err(e) if e == "status:404" => app.lyrics.state = 4,
                    Err(e) => {
                        ui.set_lyric_error(app.err_text(&e).into());
                        app.lyrics.state = 5;
                    }
                }
                app.render_lyrics();
            });
        });
    }

    fn render_lyrics(&mut self) {
        let ui = self.ui();
        let has = self.q.current().is_some();
        ui.set_lyric_state(if has { self.lyrics.state } else { 0 });
        let dur = self.duration;
        let lines: Vec<LyricLine> = self
            .lyric_lines
            .iter()
            .enumerate()
            .map(|(i, l)| LyricLine {
                text: l.line.clone().into(),
                gap: if l.line.is_empty() { (self.lyric_lines.get(i + 1).map_or(dur, |n| n.t) - l.t).max(1.0) as f32 } else { 0.0 },
            })
            .collect();
        ui.set_lyric_lines(vm(lines));
        let tint = self
            .q
            .current()
            .and_then(|t| self.images.tint(&yt(&t.id)))
            .map(color::header_tint)
            .unwrap_or_else(|| color::fallback_tint(&self.q.current().map(|t| t.title.clone()).unwrap_or_default()));
        ui.set_lyric_tint(color::to_slint(tint));
        if let Some(t) = self.q.current().cloned() {
            // Samples the cover colour for the background.
            self.images.want(&yt(&t.id), SMALL);
        }
        self.lyrics.active = -1;
        self.sync_lyrics(true);
    }

    /// Moves the highlight when the song crosses a line; the glide itself runs in `tick_lyrics_anim`.
    fn sync_lyrics(&mut self, jump: bool) {
        if self.lyrics.state != 2 {
            return;
        }
        let idx = lyrics::line_at(&self.lyrics.times, self.position + lyrics::LEAD);
        if idx == self.lyrics.active && !jump {
            return;
        }
        if idx != self.lyrics.active {
            self.lyrics.break_started = Instant::now();
        }
        self.lyrics.active = idx;
        let ui = self.ui();
        ui.set_lyric_active(idx);
        ui.set_lyric_break_elapsed(0.0);
        if jump {
            self.lyrics.center = -1.0;
        }
        kick_pump(400);
    }

    /// Slint reports the active line's centre (or -1 on a resize); the track eases there.
    fn lyric_target(&mut self, center: f32, viewport: f32, track: f32) {
        if center >= 0.0 {
            let jump = self.lyrics.center < 0.0;
            self.lyrics.center = center as f64;
            self.lyrics.viewport = viewport as f64;
            self.lyrics.track_h = track as f64;
            if !self.lyrics.following {
                return;
            }
            let to = lyrics::offset_for(self.lyrics.center, self.lyrics.viewport, self.lyrics.track_h);
            self.lyrics.glide.go(to, jump || viewport <= 0.0);
        } else {
            self.lyrics.viewport = viewport as f64;
            self.lyrics.track_h = track as f64;
            if self.lyrics.center >= 0.0 {
                let to = lyrics::offset_for(self.lyrics.center, self.lyrics.viewport, self.lyrics.track_h);
                self.lyrics.glide.go(to, true);
            }
        }
        self.ui().set_lyric_offset(self.lyrics.glide.value as f32);
        self.tick_lyrics_anim();
    }

    fn set_lyrics_following(&mut self, on: bool) {
        self.lyrics.following = on;
        self.ui().set_lyric_following(on);
    }

    /// The Sync lyrics button: glides back to the current line and follows the song again.
    fn resync_lyrics(&mut self) {
        self.set_lyrics_following(true);
        if self.lyrics.center >= 0.0 {
            let to = lyrics::offset_for(self.lyrics.center, self.lyrics.viewport, self.lyrics.track_h);
            let instant = self.ui().global::<Theme>().get_reduce_motion();
            self.lyrics.glide.go(to, instant);
            self.ui().set_lyric_offset(self.lyrics.glide.value as f32);
            self.tick_lyrics_anim();
        }
    }

    /// A manual scroll (wheel, touchpad, drag, Page Up/Down) stops following until Sync lyrics.
    fn lyric_wheel(&mut self, dy: f32) {
        self.set_lyrics_following(false);
        let max = self.lyrics.viewport / 3.0;
        let v = (self.lyrics.glide.value + dy as f64).clamp((max - self.lyrics.track_h).min(max), max);
        self.lyrics.glide.go(v, true);
        self.ui().set_lyric_offset(v as f32);
    }

    /// Runs the 16 ms frame timer only while the glide or the instrumental dots are moving.
    fn tick_lyrics_anim(&mut self) {
        GLIDE.with(|t| {
            if t.running() {
                return;
            }
            t.start(TimerMode::Repeated, Duration::from_millis(16), || {
                let app = app_rc();
                let mut a = app.borrow_mut();
                let now = Instant::now();
                let gliding = a.lyrics.glide.tick(now);
                let ui = a.ui();
                ui.set_lyric_offset(a.lyrics.glide.value as f32);
                let on_break = a.lyrics.state == 2
                    && a.playing
                    && a.lyrics.active >= 0
                    && a.lyric_lines.get(a.lyrics.active as usize).is_some_and(|l| l.line.is_empty())
                    && matches!(a.view(), View::Lyrics)
                    && a.visible;
                if on_break {
                    ui.set_lyric_break_elapsed(now.duration_since(a.lyrics.break_started).as_secs_f32());
                }
                if std::env::var_os("AMBATUNE_LYRICS_LOG").is_some() && gliding {
                    eprintln!("lyrics {:.3} offset {:.1}", now_ms() as f64 / 1000.0, a.lyrics.glide.value);
                }
                ui.window().request_redraw();
                if !gliding && !on_break {
                    GLIDE.with(|t| t.stop());
                }
            });
        });
    }

    // ---- engine events

    fn on_engine(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Position(p) => {
                    if self.loading {
                        continue;
                    }
                    if self.playing
                        && let Some(last) = self.listen.last
                        && p > last
                        && p - last < 1.0
                    {
                        self.listen.heard += p - last;
                    }
                    self.listen.last = Some(p);
                    self.position = p;
                    if self.visible {
                        self.render_progress();
                        if matches!(self.view(), View::Lyrics) {
                            self.sync_lyrics(false);
                            if self.lyrics.glide.running() {
                                self.tick_lyrics_anim();
                            }
                        }
                    }
                    // The overlay does not extrapolate; refresh its timeline every 5 s.
                    if (p - self.last_smtc).abs() >= 5.0 {
                        self.last_smtc = p;
                        if let Some(m) = self.smtc.as_mut() {
                            m.playback(true, Duration::from_secs_f64(p));
                        }
                    }
                    if self.last_save.elapsed() >= Duration::from_secs(5) {
                        self.save_session();
                    }
                }
                Event::Advanced if self.queued_pos.is_some() => {
                    self.advanced();
                    if self.take_sleep_end() {
                        if let Some(e) = &self.engine {
                            e.pause(true);
                            e.seek(0.0);
                        }
                        self.playing = false;
                        self.render_now();
                        self.sync_os();
                    }
                }
                // A hand-over to a song dropped just before it started counts as the track ending.
                Event::Ended | Event::Advanced => {
                    if self.take_sleep_end() {
                        self.playing = false;
                        self.render_now();
                        self.sync_os();
                    } else if self.q.repeat == Repeat::One {
                        self.start_current(0.0, false);
                    } else if self.radio_busy || self.q.next_pos().is_some() {
                        self.next(false);
                    } else if self.settings.autoplay != "off" && self.q.current().is_some() {
                        let seed = self.q.current().cloned().expect("checked");
                        self.load_radio(seed, true);
                    } else {
                        self.playing = false;
                        self.render_now();
                        self.sync_os();
                    }
                }
                Event::Error(e) => eprintln!("audio: {e}"),
            }
        }
    }

    fn save_session(&mut self) {
        self.last_save = Instant::now();
        if self.settings.resume == "off" || self.q.current().is_none() {
            return;
        }
        self.settings.session = Some(Session {
            queue: self.q.queue.clone(),
            labels: self.q.labels.clone(),
            order: self.q.order.clone(),
            pos: self.q.pos,
            context: self.q.context.clone(),
            context_key: self.q.context_key.clone(),
            manual: self.q.manual.iter().copied().collect(),
            time: self.position,
        });
        self.save_settings();
    }

    /// Loads the saved queue and cues the song at its old position without starting playback.
    fn restore_session(&mut self) {
        if self.settings.resume == "off" {
            return;
        }
        let Some(s) = self.settings.session.clone().filter(Session::valid) else { return };
        self.q.queue = s.queue;
        self.q.labels = s.labels;
        self.q.order = s.order;
        self.q.pos = s.pos;
        self.q.context = s.context;
        self.q.context_key = s.context_key;
        self.q.manual = s.manual.into_iter().collect();
        self.start_current(s.time, true);
    }

    /// Opens the audio device with the current volume and crossfade.
    fn start_audio(&mut self) {
        match Engine::start_device() {
            Ok(e) => {
                e.set_volume(self.volume);
                e.set_crossfade(self.settings.crossfade);
                self.engine = Some(e);
            }
            Err(e) => {
                let msg = format!("Audio output: {e}");
                self.toast(msg, true, Toast::None);
            }
        }
    }

    /// Stops playback and forgets everything shown from the library being left. Dropping the
    /// engine closes its streams from the old server.
    fn stop_library(&mut self) {
        self.engine = None;
        self.q = Queue { shuffle: self.q.shuffle, repeat: self.q.repeat, session: self.q.session + 1, ..Queue::default() };
        self.epoch += 1;
        self.queued_pos = None;
        self.playing = false;
        self.loading = false;
        self.position = 0.0;
        self.duration = 0.0;
        self.radio_busy = false;
        self.home = None;
        self.home_error.clear();
        self.playlists = None;
        self.playlists_error.clear();
        self.likes.clear();
        self.hidden.clear();
        self.downloads.clear();
        self.recent = None;
        self.stats = None;
        self.import_job = None;
        self.edit = None;
        self.rename_target = None;
        self.menu_track = None;
        self.history = vec![View::Home];
        self.idx = 0;
        self.images.clear();
        self.sync_os();
        self.enter();
        self.render_now();
        self.render_panel();
    }

    // ---- window

    fn close(&mut self) {
        if self.settings.close_to_tray == "0" {
            slint::quit_event_loop().ok();
        } else if win::tray_ready() {
            self.hide();
        } else {
            self.ui().window().set_minimized(true);
        }
    }

    fn hide(&mut self) {
        let ui = self.ui();
        ui.hide().ok();
        self.visible = false;
        self.save_session();
        // Drop every decoded image: models first so the pixel buffers are really freed.
        ui.set_tiles(ModelRc::default());
        ui.set_daily(ModelRc::default());
        ui.set_mixes(ModelRc::default());
        ui.set_recommended(ModelRc::default());
        ui.set_grid_cards(ModelRc::default());
        ui.set_playlists(ModelRc::default());
        ui.set_queue_items(ModelRc::default());
        ui.set_recent_items(ModelRc::default());
        ui.set_rows(ModelRc::default());
        let mut head = ui.get_head();
        head.cover = Cover::default();
        ui.set_head(head);
        let mut now = ui.get_now();
        now.art = Image::default();
        ui.set_now(now);
        self.images.clear();
        // Give the renderer a moment to drop its caches, then hand the pages back to Windows.
        Timer::single_shot(Duration::from_millis(800), win::trim_working_set);
    }

    fn show(&mut self) {
        let ui = self.ui();
        // Wayland can't un-minimize a window, only map it again.
        #[cfg(target_os = "linux")]
        if self.visible {
            ui.hide().ok();
        }
        self.visible = true;
        ui.show().ok();
        ui.window().set_minimized(false);
        self.render_all();
        kick_pump(300);
    }
}

#[cfg(windows)]
fn chrono_hour() -> u32 {
    let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: writes the local time into the struct.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    t.wHour as u32
}

#[cfg(target_os = "linux")]
fn chrono_hour() -> u32 {
    use chrono::Timelike;
    chrono::Local::now().hour()
}

fn watch_url(t: &Track) -> String {
    format!("https://www.youtube.com/watch?v={}", t.id)
}

/// Search returns large hq720 frames for playlists; the mqdefault of the same video is enough for a card.
fn small_thumb(url: &str) -> String {
    url.split("i.ytimg.com/vi/")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .filter(|id| id.len() == 11)
        .map_or_else(|| url.to_string(), yt)
}

/// "TULUS - Monokrom (Official Music Video)" -> ("Monokrom", "TULUS"), for Discord when the
/// catalogue has no match (songInfo in app.js, without its regexes).
fn song_info(title: &str, channel: &str) -> (String, String) {
    fn strip(s: &str) -> String {
        let mut out = String::new();
        let mut depth = 0;
        for ch in s.chars() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = (depth - 1).max(0),
                _ if depth == 0 => out.push(ch),
                _ => {}
            }
        }
        let out = out.split('|').next().unwrap_or("").trim().to_string();
        let lower = out.to_lowercase();
        for suffix in ["official music video", "official video", "music video", "lyric video", "lyrics", "lirik", "audio", "mv", "hd"] {
            if lower.ends_with(suffix) {
                return out[..out.len() - suffix.len()].trim().to_string();
            }
        }
        out
    }
    let artist_ch = channel.trim_end_matches(" - Topic").trim_end_matches("VEVO").trim().to_string();
    for sep in [" - ", " – ", " — "] {
        if let Some((l, r)) = title.split_once(sep) {
            let key = |x: &str| x.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
            if !key(channel).is_empty() && key(&strip(r)).contains(&key(channel)) {
                return (strip(l), strip(r));
            }
            let song = strip(r);
            if !song.is_empty() {
                let artist = strip(l);
                return (song, if artist.is_empty() { artist_ch } else { artist });
            }
        }
    }
    let song = strip(title);
    (if song.is_empty() { title.to_string() } else { song }, artist_ch)
}

/// Puts yt-dlp and deno in place (on first launch Home shows the download), then starts the server
/// on the open library. Ambatune 2.3's one signed-in account first gets its own library: the
/// library it synced moves into that account's folder.
fn start_server(root: PathBuf, profile: Option<String>) {
    std::thread::spawn(move || {
        let tools = tools_dir();
        let shown_mb = std::cell::Cell::new(u64::MAX);
        let ready = runtime::prepare(&tools_home(), &tools, |done, total| {
            if shown_mb.replace(done >> 20) == done >> 20 {
                return;
            }
            with_app(move |app| {
                let ui = app.ui();
                ui.set_setup_active(true);
                ui.set_setup_error(SharedString::new());
                ui.set_setup_progress(done as f32 / total.max(1) as f32);
                ui.set_setup_detail(format!("{} / {} MB", done >> 20, total >> 20).into());
            });
        });
        if let Err(e) = ready {
            with_app(move |app| {
                let msg = if e == runtime::OFFLINE { app.s.setup_offline.to_string() } else { fill(&app.s.setup_failed, &[("msg", &e)]) };
                let ui = app.ui();
                ui.set_setup_active(true);
                ui.set_setup_error(msg.into());
            });
            return;
        }
        let legacy = move_legacy_account(&root, profile.is_none());
        let pictures = root.clone();
        std::thread::spawn(move || {
            for id in profiles::list(&pictures) {
                profiles::fetch_avatar(&pictures, &id);
            }
            with_app(|a| {
                let root = a.root.clone();
                a.sync.refresh(&root);
                a.render_account();
            });
        });
        let open = legacy.clone().or(profile);
        let res = backend::start(&profiles::dir(&root, open.as_deref()), &tools, open.is_none());
        slint::invoke_from_event_loop(move || {
            let app = app_rc();
            let mut a = app.borrow_mut();
            a.ui().set_setup_active(false);
            if legacy.is_some() {
                a.enter_profile(legacy, true);
            }
            match res {
                Ok(server) => {
                    let url = server.url.clone();
                    a.server = Some(server);
                    let base = a.settings.server.clone().unwrap_or_else(|| url.clone());
                    a.bundled_server = Some(url);
                    a.api = Some(Api::new(base));
                    a.load_hidden();
                    a.load_downloads();
                    a.load_home();
                    a.load_playlists();
                    a.load_likes();
                    a.restore_session();
                    a.run_sync();
                    if let View::List(_) | View::Grid(_) = a.view() {
                        a.enter();
                    }
                }
                Err(e) => {
                    a.home_error = e;
                    a.render_home();
                }
            }
        })
        .ok();
    });
}

/// Ambatune 2.3's sign-in, when there is one and no account has a library yet: it moves under its
/// account's name and the library it synced moves into that account's folder. Offline, nothing
/// changes and the next launch tries again. Returns the account's sub.
fn move_legacy_account(root: &Path, local_open: bool) -> Option<String> {
    if !local_open || !profiles::list(root).is_empty() {
        return None;
    }
    let oauth = google::OAuth::google()?;
    let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).build().ok()?;
    let id = google::take_legacy(&oauth, &http).map_err(|e| eprintln!("2.3 sign-in not moved yet: {e:?}")).ok()??;
    if let Err(e) = profiles::save_identity(root, &id) {
        eprintln!("account.json: {e}");
    }
    // A failed move leaves the library here; the account's starts empty and fills from Drive.
    if let Err(e) = profiles::adopt_root_library(root, &id.sub, true) {
        eprintln!("library not moved to the account: {e}");
    }
    Some(id.sub)
}

/// A windowed exe has no stderr: send it, and so every eprintln of the app and its server, to a
/// log file. Past 1 MiB at startup it moves to ambatune.log.old, replacing the older one.
#[cfg(not(debug_assertions))]
fn log_to_file(path: &std::path::Path) {
    use std::io::Write;
    if std::fs::metadata(path).is_ok_and(|m| m.len() > 1 << 20) {
        std::fs::rename(path, path.with_extension("log.old")).ok();
    }
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    writeln!(f, "[{}] Ambatune {} started", now_ms(), env!("CARGO_PKG_VERSION")).ok();
    // SAFETY: a plain Win32 call with a valid file handle, deliberately kept open for the life of
    // the process.
    #[cfg(windows)]
    unsafe {
        use std::os::windows::io::IntoRawHandle;
        windows_sys::Win32::System::Console::SetStdHandle(windows_sys::Win32::System::Console::STD_ERROR_HANDLE, f.into_raw_handle());
    }
    // SAFETY: both descriptors are open; stderr keeps its own copy of the file's.
    #[cfg(target_os = "linux")]
    if unsafe { libc::dup2(std::os::fd::AsRawFd::as_raw_fd(&f), 2) } < 0 {
        eprintln!("ambatune.log: {}", std::io::Error::last_os_error());
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).ok();
    // A windowed exe has no console, so a panic would vanish without a trace: keep it in crash.log.
    let crash_log = dir.join("crash.log");
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let bt = std::backtrace::Backtrace::force_capture();
        let entry = format!("[{}] Ambatune {}: {info}\n{bt}\n", now_ms(), env!("CARGO_PKG_VERSION"));
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&crash_log) {
            f.write_all(entry.as_bytes()).ok();
        }
        default_hook(info);
    }));

    let (show_tx, show_rx) = std::sync::mpsc::channel::<()>();
    if !single::claim("Ambatune", move || {
        show_tx.send(()).ok();
    }) {
        return Ok(());
    }
    #[cfg(not(debug_assertions))]
    log_to_file(&dir.join("ambatune.log"));

    let mut selector = slint::BackendSelector::new().backend_name("winit".into());
    if let Ok(r) = std::env::var("AMBATUNE_RENDERER") {
        selector = selector.renderer_name(r);
    }
    selector.select()?;
    // Matches the desktop entry, so Wayland shells show the app's name and icon.
    #[cfg(target_os = "linux")]
    slint::set_xdg_app_id("io.github.mohammadraflyy.Ambatune")?;

    let settings_path = dir.join("settings.json");
    // First launch after the update from v0.4: carry its settings over (best effort).
    let shared = migrate::first_launch(&settings_path).unwrap_or_else(|| Settings::load(&settings_path));
    let profile = shared.profile.clone().filter(|sub| google::valid_sub(sub) && profiles::exists(&dir, sub));
    let mut settings = profiles::load_settings(&dir, profile.as_deref());
    settings.profile = profile.clone();

    let ui = AppWindow::new()?;
    let tray = Tray::new()?;

    let images = Images::new(thumb_dir(), |done| {
        with_app(move |app| {
            app.images.finish(done);
            app.images_dirty = true;
            // Coalesce a burst of arrivals into one refresh.
            IMAGES.with(|t| {
                if !t.running() {
                    t.start(TimerMode::SingleShot, Duration::from_millis(120), || {
                        if let Some(app) = APP.with(|a| a.borrow().clone()) {
                            app.borrow_mut().images_arrived();
                        }
                    });
                }
            });
        });
    });

    let volume = settings.volume.clamp(0.0, 1.0);
    let discord_state = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let app = Rc::new(RefCell::new(App {
        ui: ui.as_weak(),
        api: None,
        server: None,
        settings,
        root: dir.clone(),
        switching: false,
        leaving: false,
        after_switch: None,
        text: Text { lang: Lang::En },
        images,
        images_dirty: false,
        history: vec![View::Home],
        idx: 0,
        home: None,
        home_error: String::new(),
        playlists: None,
        playlists_error: String::new(),
        likes: HashSet::new(),
        engine: None,
        q: Queue::default(),
        epoch: 0,
        queued_pos: None,
        genre_draft: Vec::new(),
        playing: false,
        loading: false,
        position: 0.0,
        duration: 0.0,
        failures: 0,
        radio_busy: false,
        lyrics: LyricsState {
            track_id: String::new(),
            state: 0,
            times: Vec::new(),
            active: -1,
            glide: lyrics::Glide::new(),
            center: -1.0,
            viewport: 0.0,
            track_h: 0.0,
            following: true,
            break_started: Instant::now(),
        },
        lyrics_return: None,
        lyric_lines: Vec::new(),
        panel: -1,
        recent: None,
        toasts: Vec::new(),
        toast_id: 0,
        menu_acts: Vec::new(),
        menu_track: None,
        confirm: None,
        s: i18n::strings(Lang::En),
        hidden: Vec::new(),
        downloads: Vec::new(),
        dl_polling: false,
        rename_target: None,
        edit: None,
        cover_version: 0,
        import_job: None,
        import_text: String::new(),
        discord_state: discord_state.clone(),
        contrast_clamped: false,
        bg_epoch: 0,
        server_error: String::new(),
        bundled_server: None,
        update: None,
        update_status: String::new(),
        stats: None,
        stats_range: 1,
        stats_error: String::new(),
        sleep_until: None,
        sleep_end: false,
        sleep_scale: 1.0,
        sleep_timer: Timer::default(),
        mini_saved: None,
        smtc: None,
        discord: discord::start(discord_state),
        meta: HashMap::new(),
        quality: HashMap::new(),
        volume,
        last_volume: if volume > 0.0 { volume } else { 1.0 },
        visible: true,
        clicks: win::ClickTimer::new(),
        listen: Listen { track: None, started_at: 0, heard: 0.0, last: None },
        last_save: Instant::now(),
        last_smtc: 0.0,
        sync: account::SyncUi::new(&dir, profile.as_deref()),
    }));
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    {
        let mut a = app.borrow_mut();
        a.apply_lang();
        ui.set_history(vm(a.settings.search_history.iter().map(SharedString::from).collect()));
        a.render_all();
    }

    wire(&ui, &tray);

    // The window shows at once with skeletons; the server starts (or is found) in the background.
    start_server(dir, profile);

    // The audio device opens once the window is up; SMTC and the maximize fix wait for the HWND (pump below).
    let (smtc_tx, smtc_rx) = std::sync::mpsc::channel::<souvlaki::MediaControlEvent>();
    Timer::single_shot(Duration::ZERO, move || {
        let app = app_rc();
        let mut a = app.borrow_mut();
        a.start_audio();
        a.apply_look();
        a.apply_fx();
        let panel = match a.settings.look.right_panel.as_str() {
            "queue" => 0,
            "recent" => 1,
            _ => -1,
        };
        if panel >= 0 {
            a.set_panel(panel);
        }
    });

    // Update checks: 10 s after launch, then every 6 hours (updater.js in v0.4).
    let update_timer = Timer::default();
    Timer::single_shot(Duration::from_secs(10), || {
        soon(|a| {
            if a.updates_enabled() {
                a.check_updates(true);
            }
        })
    });
    update_timer.start(TimerMode::Repeated, Duration::from_secs(6 * 3600), || {
        soon(|a| {
            if a.updates_enabled() {
                a.check_updates(true);
            }
        })
    });

    let sync_timer = Timer::default();
    sync_timer.start(TimerMode::Repeated, Duration::from_secs(5), || soon(|a| a.sync_tick()));

    // Engine events, second-launch requests and media keys, drained on the UI thread.
    let weak = ui.as_weak();
    let pump = Timer::default();
    let mut smtc_tries = 0;
    pump.start(TimerMode::Repeated, Duration::from_millis(50), move || {
        let Some(ui) = weak.upgrade() else { return };
        let app = app_rc();
        let mut a = app.borrow_mut();
        if show_rx.try_recv().is_ok() {
            a.show();
        }
        // SMTC needs the HWND, which winit creates a moment after the loop starts.
        smtc_tries += 1;
        if a.smtc.is_none() && a.visible && smtc_tries <= 100 {
            let tx = smtc_tx.clone();
            match smtc::Smtc::new(ui.window(), move |e| {
                tx.send(e).ok();
            }) {
                Ok(m) => {
                    a.smtc = Some(m);
                    win::fix_maximize(ui.window());
                }
                // On Linux nothing has to be waited for: the session bus is there or it isn't.
                Err(e) if smtc_tries == 100 || cfg!(target_os = "linux") => {
                    eprintln!("media controls: {e}");
                    smtc_tries = 100;
                }
                Err(_) => {}
            }
        }
        let events: Vec<Event> = a.engine.as_ref().map(|e| e.events.try_iter().collect()).unwrap_or_default();
        if !events.is_empty() {
            a.on_engine(events);
        }
        for e in smtc_rx.try_iter() {
            match e {
                souvlaki::MediaControlEvent::Play | souvlaki::MediaControlEvent::Pause | souvlaki::MediaControlEvent::Toggle => {
                    a.toggle_play()
                }
                souvlaki::MediaControlEvent::Next => a.next(true),
                souvlaki::MediaControlEvent::Previous => a.prev(),
                souvlaki::MediaControlEvent::Raise => a.show(),
                souvlaki::MediaControlEvent::Quit => {
                    slint::quit_event_loop().ok();
                }
                _ => {}
            }
        }
    });

    // Every window event keeps frames coming briefly so input-triggered animations finish.
    let weak = ui.as_weak();
    ui.window().on_winit_window_event(move |_, ev| {
        use slint::winit_030::winit::event::WindowEvent as W;
        match ev {
            W::Resized(_) => {
                if let Some(ui) = weak.upgrade() {
                    ui.set_is_max(ui.window().is_maximized());
                }
                kick_pump(200);
            }
            W::CursorMoved { .. } | W::MouseInput { .. } | W::MouseWheel { .. } | W::KeyboardInput { .. } | W::CursorLeft { .. } => kick_pump(400),
            _ => {}
        }
        slint::winit_030::EventResult::Propagate
    });
    ui.window().on_close_requested(|| {
        app_rc().borrow_mut().close();
        slint::CloseRequestResponse::KeepWindowShown
    });

    ui.show()?;
    slint::run_event_loop_until_quit()?;
    {
        let mut a = app.borrow_mut();
        a.flush_listen();
        a.save_session();
        a.sync_on_exit();
        a.discord.send(discord::Msg::Clear).ok();
    }
    // Let the last listen POST and the presence clear go out before the process (and its server) ends.
    std::thread::sleep(Duration::from_millis(300));
    drop(tray);
    Ok(())
}

/// Connects every UI callback to the app.
fn wire(ui: &AppWindow, tray: &Tray) {
    fn on<F: Fn(&mut App) + Clone + 'static>(f: F) -> impl Fn() + 'static {
        move || {
            let f = f.clone();
            soon(move |a| f(a))
        }
    }

    let weak = ui.as_weak();
    ui.on_drag(move || {
        let Some(ui) = weak.upgrade() else { return };
        let double = app_rc().borrow_mut().clicks.press();
        if double {
            let w = ui.window();
            w.set_maximized(!w.is_maximized());
        } else {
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
    ui.on_close_window(on(|a| a.close()));
    ui.on_back(on(|a| a.back()));
    ui.on_forward(on(|a| a.forward()));
    ui.on_home(on(|a| a.go(View::Home)));
    ui.on_search(|q| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let ui = a.ui();
        let kind = if let View::Grid(g) = a.view() { g.kind } else { 0 };
        ui.set_query(q.clone());
        a.search(q.to_string(), kind);
    });
    ui.on_history_remove(|q| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        a.settings.search_history.retain(|x| x != q.as_str());
        a.save_settings();
        a.ui().set_history(vm(a.settings.search_history.iter().map(SharedString::from).collect()));
    });
    ui.on_history_clear(on(|a| {
        a.settings.search_history.clear();
        a.save_settings();
        a.ui().set_history(ModelRc::default());
    }));
    ui.on_open_settings(on(|a| {
        if !matches!(a.view(), View::Settings) {
            a.go(View::Settings);
        }
    }));
    ui.on_toggle_rail(on(|a| {
        a.settings.sidebar = if a.settings.sidebar == "collapsed" { "expanded".into() } else { "collapsed".into() };
        a.save_settings();
        a.render_sidebar();
    }));
    ui.on_create_playlist(|name| app_rc().borrow_mut().create_playlist(name.trim().to_string(), None));
    ui.on_open_recent(on(|a| a.open_recent()));
    ui.on_open_downloads(on(|a| a.open_downloads()));
    ui.on_open_liked(on(|a| a.open_liked()));
    ui.on_open_playlist(|id| app_rc().borrow_mut().open_playlist(id as i64));
    ui.on_play_playlist(|id| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let key = if id < 0 { "liked".to_string() } else { format!("playlist:{id}") };
        if a.q.context_key == key && a.q.current().is_some() {
            a.toggle_play();
            return;
        }
        if id < 0 {
            let Some(api) = a.api.clone() else { return };
            let label = i18n::strings(a.text.lang).liked_songs.to_string();
            std::thread::spawn(move || {
                if let Ok(t) = api.get::<Vec<Track>>("/likes") {
                    with_app(move |a| a.play_list(t, 0, label, "liked".into()));
                }
            });
        } else if let Some((p, t)) = a.playlists.as_ref().and_then(|ps| ps.iter().find(|(p, _)| p.id == id as i64)).cloned() {
            a.play_list(t, 0, p.name, key);
        }
    });
    ui.on_retry_playlists(on(|a| {
        a.playlists_error.clear();
        a.render_sidebar();
        a.load_playlists();
    }));
    ui.on_play_tile(|i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let Some(recent) = a.home.as_ref().map(|h| h.recent.iter().take(8).cloned().collect::<Vec<_>>()) else { return };
        let Some(t) = recent.get(i as usize) else { return };
        if a.q.current().is_some_and(|c| c.id == t.id) {
            a.toggle_play();
        } else {
            let label = a.text_recent();
            a.play_list(recent, i as usize, label, "recent".into());
        }
    });
    let home_mix = |a: &App, s: i32, i: i32| -> Option<(Mix, &'static str)> {
        let h = a.home.as_ref()?;
        let list = match s {
            0 => &h.daily,
            1 => &h.mixes,
            2 => &h.playlists,
            _ => &h.genres,
        };
        list.get(i as usize).cloned().map(|m| (m, if s >= 2 { "Playlist" } else { "Mix" }))
    };
    ui.on_open_card(move |s, i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if let Some((m, kind)) = home_mix(&a, s, i) {
            let key = format!("{kind}:{}", m.title);
            a.open_list(kind, m.title, m.subtitle, Some(m.tracks), Load::Given, key);
        }
    });
    ui.on_play_card(move |s, i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if let Some((m, kind)) = home_mix(&a, s, i) {
            let key = format!("{kind}:{}", m.title);
            if a.q.context_key == key && a.q.current().is_some() {
                a.toggle_play();
            } else {
                a.play_list(m.tracks, 0, m.title, key);
            }
        }
    });
    ui.on_retry_home(on(|a| {
        a.home_error.clear();
        a.render_home();
        a.load_home();
    }));
    ui.on_retry_setup(on(|a| {
        a.ui().set_setup_error(SharedString::new());
        start_server(a.root.clone(), a.settings.profile.clone());
    }));
    let list_track = |a: &App, i: i32| -> Option<(ListV, Track)> {
        let View::List(v) = a.view() else { return None };
        let t = v.tracks.as_ref()?.get(i as usize)?.clone();
        Some((v.clone(), t))
    };
    ui.on_play_row(move |i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let Some((v, t)) = list_track(&a, i) else { return };
        if v.kind == "Search" {
            a.play_radio(t);
        } else {
            let key = a.view_key(&v);
            let artist = if let Load::Channel(id) = &v.load { Some(id.clone()) } else { None };
            a.play_list(v.tracks.unwrap_or_default(), i as usize, v.title, key);
            a.q.artist = artist;
        }
    });
    ui.on_toggle_row(move |i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let Some((_, t)) = list_track(&a, i) else { return };
        if a.q.current().is_some_and(|c| c.id == t.id) {
            a.toggle_play();
        } else {
            // play_row borrows the app mutably: no borrow, not even a temporary one, may outlive this call.
            let ui = a.ui();
            drop(a);
            ui.invoke_play_row(i);
        }
    });
    ui.on_open_channel(move |i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if let Some((_, t)) = list_track(&a, i) {
            a.open_channel(&t.channel, &t.channel_id);
        }
    });
    ui.on_row_menu(move |i, x, y| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if let Some((_, t)) = list_track(&a, i) {
            let pl = a.list_playlist().map(|id| (id, i as usize));
            a.track_menu(t, pl, x, y);
        }
    });
    ui.on_row_art(|i| soon(move |a| a.row_art(i as usize)));
    ui.on_play_all(on(|a| {
        let View::List(v) = a.view().clone() else { return };
        let key = a.view_key(&v);
        if a.q.context_key == key && a.q.current().is_some() {
            a.toggle_play();
            return;
        }
        let tracks = v.tracks.clone().unwrap_or_default();
        if v.kind == "Search" {
            if let Some(t) = tracks.first() {
                a.play_radio(t.clone());
            }
        } else if let Load::Channel(id) = &v.load {
            a.play_artist(id.clone(), v.title.clone(), key);
        } else {
            a.play_list(tracks, 0, v.title, key);
        }
    }));
    ui.on_save_yt(on(|a| a.save_yt()));
    ui.on_search_kind(|k| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let q = match a.view() {
            View::List(v) if v.kind == "Search" => v.title.clone(),
            View::Grid(g) if g.kind != k => g.q.clone(),
            _ => return,
        };
        if k == 0 && matches!(a.view(), View::List(_)) {
            return;
        }
        a.search(q, k);
    });
    ui.on_retry_list(on(|a| {
        let idx = a.idx;
        match &mut a.history[idx] {
            View::List(v) => {
                v.error = None;
                v.tracks = None;
                a.render_view();
                a.load_list();
            }
            View::Grid(g) => {
                g.error = None;
                g.items = None;
                a.render_view();
                a.load_grid();
            }
            _ => {}
        }
    }));
    ui.on_open_grid(|i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let View::Grid(g) = a.view().clone() else { return };
        match g.items.as_ref().and_then(|v| v.get(i as usize)).cloned() {
            Some(GridItem::Channel(c)) => a.open_channel(&c.name, &c.id),
            Some(GridItem::Playlist(p)) => {
                let key = format!("YtPlaylist:{}", p.title);
                a.open_list("YtPlaylist", p.title.clone(), p.channel.clone(), None, Load::Yt(p.id.clone()), key);
            }
            None => {}
        }
    });
    ui.on_lyric_seek(|i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if let Some(t) = a.lyric_lines.get(i as usize).map(|l| l.t) {
            a.seek(t);
        }
    });
    ui.on_lyric_wheel(|d| app_rc().borrow_mut().lyric_wheel(d));
    ui.on_lyric_page(|dir| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let dy = -dir as f32 * a.lyrics.viewport as f32 * 0.8;
        a.lyric_wheel(dy);
    });
    ui.on_lyric_resync(on(|a| a.resync_lyrics()));
    ui.on_lyric_target(|c, v, t| soon(move |a| a.lyric_target(c, v, t)));
    ui.on_play_pause(on(|a| a.toggle_play()));
    ui.on_next(on(|a| a.next(true)));
    ui.on_prev(on(|a| a.prev()));
    ui.on_toggle_shuffle(on(|a| {
        a.q.toggle_shuffle();
        a.forget_queued();
        if a.q.current().is_some() && !a.loading {
            a.queue_next();
        }
        a.render_now();
        a.render_panel();
    }));
    ui.on_cycle_repeat(on(|a| {
        a.q.cycle_repeat();
        a.forget_queued();
        if a.q.current().is_some() && !a.loading {
            a.queue_next();
        }
        a.render_now();
        a.render_panel();
    }));
    ui.on_seek(|v| app_rc().borrow_mut().seek(v as f64));
    ui.on_seek_by(|d| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if a.q.current().is_some() {
            let to = (a.position + d as f64).clamp(0.0, a.duration.max(0.0));
            a.seek(to);
        }
    });
    ui.on_set_volume(|v| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        a.set_volume(v);
        a.save_settings();
    });
    ui.on_volume_by(|d| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let v = a.volume + d;
        a.set_volume(v);
        a.save_settings();
    });
    ui.on_toggle_mute(on(|a| {
        let v = if a.volume > 0.0 { 0.0 } else { a.last_volume };
        a.set_volume(v);
        a.save_settings();
    }));
    ui.on_toggle_like(on(|a| {
        if let Some(t) = a.q.current().cloned() {
            a.toggle_like(t);
        }
    }));
    ui.on_open_now_channel(on(|a| {
        if let Some(t) = a.q.current().cloned() {
            a.open_channel(&t.channel, &t.channel_id);
        }
    }));
    ui.on_toggle_lyrics(on(|a| {
        if matches!(a.view(), View::Lyrics) {
            let back = a.lyrics_return.take().unwrap_or(View::Home);
            a.go(back);
        } else {
            a.lyrics_return = Some(a.view().clone());
            a.lyrics.center = -1.0;
            a.set_lyrics_following(true);
            a.go(View::Lyrics);
        }
    }));
    ui.on_set_panel(|p| app_rc().borrow_mut().set_panel(p));
    ui.on_mini(on(|a| a.toggle_mini()));
    ui.on_queue_play(|pos| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if pos as usize == a.q.pos {
            a.toggle_play();
        } else if (pos as usize) < a.q.order.len() {
            a.q.pos = pos as usize;
            a.start_current(0.0, false);
        }
    });
    ui.on_queue_remove(|pos| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        a.q.remove(pos as usize);
        a.forget_queued();
        if !a.loading {
            a.queue_next();
        }
        a.render_panel();
    });
    ui.on_queue_menu(|pos, x, y| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if let Some(t) = a.q.track_at(pos as usize).cloned() {
            a.track_menu(t, None, x, y);
        }
    });
    ui.on_recent_play(|i| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let Some(Ok(tracks)) = a.recent.clone() else { return };
        if tracks.get(i as usize).is_some_and(|t| a.q.current().is_some_and(|c| c.id == t.id)) {
            a.toggle_play();
        } else {
            let label = a.text_recent();
            a.play_list(tracks, i as usize, label, "recent".into());
        }
    });
    ui.on_recent_menu(|i, x, y| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        if let Some(Ok(t)) = a.recent.clone()
            && let Some(t) = t.get(i as usize).cloned()
        {
            a.track_menu(t, None, x, y);
        }
    });
    ui.on_menu_pick(|i| app_rc().borrow_mut().menu_pick(i as usize));
    // Deferred until the menu has closed, so a confirm dialog it opens keeps the focus.
    ui.on_sub_pick(|i| Timer::single_shot(Duration::ZERO, move || app_rc().borrow_mut().sub_pick(i as usize)));
    ui.on_toast_dismiss(|id| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        a.toasts.retain(|t| t.0 != id);
        a.render_toasts();
    });
    ui.on_toast_action(|id| {
        let app = app_rc();
        let mut a = app.borrow_mut();
        let action = a.toasts.iter().position(|t| t.0 == id).map(|i| a.toasts.remove(i).4);
        a.render_toasts();
        match action {
            Some(Toast::OpenPlaylist(pid)) => a.open_playlist(pid),
            Some(Toast::Update) => a.open_update(),
            _ => {}
        }
    });
    ui.on_confirm_done(|ok| soon(move |a| a.confirmed(ok)));
    ui.on_pref(|k, v| soon(move |a| a.pref(&k, &v)));
    ui.on_settings_page_pick(|i| {
        soon(move |a| {
            a.settings.settings_section = i.clamp(0, 10);
            a.save_settings();
            let ui = a.ui();
            ui.set_settings_page(a.settings.settings_section);
            pop_in(&ui, AppWindow::set_settings_fade);
        })
    });
    ui.on_reset_section(|n| soon(move |a| a.ask_reset(Some(n.to_string()))));
    ui.on_reset_all(on(|a| a.ask_reset(None)));
    ui.on_move_home(|f, t| soon(move |a| a.move_home(f as usize, t as usize)));
    ui.on_unhide(|i| soon(move |a| a.unhide(i as usize)));
    ui.on_pick_bg_image(on(|a| a.pick_bg_image()));
    ui.on_check_updates(on(|a| a.check_updates(false)));
    ui.on_update_install(on(|a| a.install_update()));
    // From Settings: the update dialog carries the download progress.
    ui.on_choose_genres(on(|a| a.open_genres()));
    ui.on_genre_toggle(|i| soon(move |a| a.toggle_genre(i as usize)));
    ui.on_genre_save(on(|a| a.save_genres()));
    ui.on_genre_dismiss(on(|a| a.close_genres()));
    ui.on_install_update(on(|a| {
        a.open_update();
        a.install_update();
    }));
    ui.on_feedback(on(|a| a.feedback()));
    ui.on_sign_in(on(|a| a.sign_in()));
    ui.on_cancel_sign_in(on(|a| a.cancel_sign_in()));
    ui.on_sync_now(on(|a| a.run_sync()));
    ui.on_open_sync(on(|a| a.open_account()));
    ui.on_account_menu(on(|a| a.open_account_menu()));
    ui.on_account_pick(|i| soon(move |a| a.account_menu_pick(i as usize)));
    ui.on_account_action(|sub, act| soon(move |a| a.account_action(&sub, act)));
    ui.on_open_stats(on(|a| {
        let r = a.stats_range;
        a.open_stats(r);
    }));
    ui.on_stats_range_pick(|r| soon(move |a| a.open_stats(r as usize)));
    ui.on_stats_retry(on(|a| {
        let r = a.stats_range;
        a.open_stats(r);
    }));
    ui.on_stats_play(|i| soon(move |a| a.stats_play(i as usize)));
    ui.on_stats_artist(|i| soon(move |a| a.stats_artist(i as usize)));
    ui.on_playlist_menu(|id, x, y| soon(move |a| a.playlist_menu(id as i64, x, y)));
    ui.on_new_menu(|x, y| soon(move |a| a.new_menu(x, y)));
    ui.on_resize_sidebar(|d| {
        soon(move |a| {
            a.settings.look.sidebar_width = (a.settings.look.sidebar_width + d.round() as i32).clamp(220, 480);
            a.ui().global::<Theme>().set_side(a.settings.look.sidebar_width as f32);
            a.ui().set_side_w(a.settings.look.sidebar_width as f32);
            a.save_settings();
        })
    });
    ui.on_reorder(|f, t| soon(move |a| a.reorder_playlist(f as usize, t as usize)));
    ui.on_queue_reorder(|pos, d| soon(move |a| a.queue_reorder(pos as usize, d)));
    ui.on_fx(on(|a| a.toggle_fx()));
    ui.on_sleep(|x, y| soon(move |a| a.sleep_menu(x, y)));
    ui.on_edit_choose_cover(on(|a| a.edit_choose_cover()));
    ui.on_edit_remove_cover(on(|a| a.edit_remove_cover()));
    ui.on_edit_save(|n, d| soon(move |a| a.edit_save(n.to_string(), d.to_string())));
    ui.on_rename_save(|n| soon(move |a| a.rename_save(n.to_string())));
    ui.on_import_url_edited(|u| soon(move |a| a.import_url_edited(&u)));
    ui.on_import_choose_file(on(|a| a.import_choose_file()));
    ui.on_import_start(on(|a| a.import_start()));
    ui.on_import_cancel(on(|a| a.import_cancel()));
    ui.on_import_copy(on(|a| a.import_copy()));
    ui.on_dialog_closed(on(|a| a.edit = None));

    tray.on_toggle_window(on(|a| if a.visible { a.hide() } else { a.show() }));
    tray.on_show_window(on(|a| a.show()));
    tray.on_play_pause(on(|a| a.toggle_play()));
    tray.on_next(on(|a| a.next(true)));
    tray.on_prev(on(|a| a.prev()));
    tray.on_quit(|| {
        slint::quit_event_loop().ok();
    });
}
