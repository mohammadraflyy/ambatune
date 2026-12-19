// Release builds are GUI-only on Windows: no empty console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod audio;
mod style;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Align, Key, Layout, Rect, RichText, Vec2};
use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu;
use reqwest::blocking::Client;
use shared::{Playlist, Track};

use api::Api;
use audio::Command;
use style::Icon;

fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("tunebox")
            .with_inner_size([1000.0, 680.0])
            .with_min_inner_size([640.0, 420.0])
            // A fixed 680pt height overflows high-DPI screens and hides the player bar.
            .with_maximized(true),
        ..Default::default()
    };
    // wgpu picks Vulkan first, which froze the window ("Not Responding") on the dev Windows box; DX12 does not.
    if cfg!(windows)
        && std::env::var_os("WGPU_BACKEND").is_none()
        && let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup
    {
        setup.instance_descriptor.backends = wgpu::Backends::DX12;
    }
    eframe::run_native(
        "tunebox",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            style::apply(&cc.egui_ctx);
            Ok(Box::new(App::new(cc.egui_ctx.clone())))
        }),
    )
}

#[derive(Clone)]
enum View {
    Search(String),
    Channel { id: String, name: String },
    Playlist(Playlist),
}

enum Load {
    Idle,
    Loading,
    Ready,
    Failed(String),
}

enum Msg {
    /// Tagged with the load sequence number so a slow, superseded request can't overwrite the list.
    Tracks(u64, Vec<Track>),
    TracksFailed(u64, String),
    Playlists(Vec<Playlist>),
    PlaylistsFailed(String),
    Status(String),
    Error(String),
}

struct App {
    ctx: egui::Context,
    http: Client,
    server: String,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    query: String,
    view: Option<View>,
    tracks: Vec<Track>,
    tracks_load: Load,
    seq: u64,

    playlists: Vec<Playlist>,
    playlists_load: Load,
    new_playlist: String,
    renaming: Option<(i64, String)>,
    confirm_delete: Option<i64>,
    creating: bool,

    queue: Vec<Track>,
    index: usize,
    audio: Sender<Command>,
    playback: Arc<Mutex<audio::Status>>,
    volume: f32,
    seek_drag: Option<f32>,
    status: String,
}

impl App {
    fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (audio, playback) = audio::spawn(ctx.clone());
        let mut app = Self {
            ctx,
            http: Client::new(),
            server: "http://localhost:7878".to_owned(),
            tx,
            rx,
            query: String::new(),
            view: None,
            tracks: Vec::new(),
            tracks_load: Load::Idle,
            seq: 0,
            playlists: Vec::new(),
            playlists_load: Load::Idle,
            new_playlist: String::new(),
            renaming: None,
            confirm_delete: None,
            creating: false,
            queue: Vec::new(),
            index: 0,
            audio,
            playback,
            volume: 1.0,
            seek_drag: None,
            status: String::new(),
        };
        app.load_playlists();
        app
    }

    fn api(&self) -> Api {
        Api::new(&self.server, self.http.clone())
    }

    /// Runs a blocking server call on a worker thread; the reply arrives as a `Msg`.
    fn request(&self, job: impl FnOnce(&Api) -> Msg + Send + 'static) {
        let api = self.api();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            // Fails only once the window has closed and nobody is left to show the reply to.
            let _ = tx.send(job(&api));
            ctx.request_repaint();
        });
    }

    fn open_view(&mut self, view: View) {
        self.seq += 1;
        let seq = self.seq;
        self.view = Some(view.clone());
        self.tracks.clear();
        self.tracks_load = Load::Loading;
        self.request(move |api| {
            let res = match &view {
                View::Search(q) => api.search(q),
                View::Channel { id, .. } => api.channel_tracks(id),
                View::Playlist(p) => api.playlist_tracks(p.id),
            };
            match res {
                Ok(tracks) => Msg::Tracks(seq, tracks),
                Err(e) => Msg::TracksFailed(seq, e),
            }
        });
    }

    fn search(&mut self) {
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        if q.chars().count() > 200 {
            self.status = "Search text is limited to 200 characters.".to_owned();
            return;
        }
        self.open_view(View::Search(q));
    }

    fn load_playlists(&mut self) {
        self.playlists_load = Load::Loading;
        self.request(|api| match api.playlists() {
            Ok(list) => Msg::Playlists(list),
            Err(e) => Msg::PlaylistsFailed(e),
        });
    }

    /// Runs a playlist mutation, then refetches the list so the sidebar shows the server's state.
    fn change_playlists(&mut self, change: impl FnOnce(&Api) -> Result<(), String> + Send + 'static) {
        self.request(move |api| match change(api).and_then(|()| api.playlists()) {
            Ok(list) => Msg::Playlists(list),
            Err(e) => Msg::Error(e),
        });
    }

    fn viewed_playlist(&self) -> Option<i64> {
        match &self.view {
            Some(View::Playlist(p)) => Some(p.id),
            _ => None,
        }
    }

    fn add_to_playlist(&mut self, playlist: &Playlist, track: Track) {
        let (id, name) = (playlist.id, playlist.name.clone());
        let refresh = (self.viewed_playlist() == Some(id)).then(|| {
            self.seq += 1;
            self.seq
        });
        self.request(move |api| {
            if let Err(e) = api.add_to_playlist(id, &track) {
                return Msg::Error(e);
            }
            match refresh {
                Some(seq) => match api.playlist_tracks(id) {
                    Ok(tracks) => Msg::Tracks(seq, tracks),
                    Err(e) => Msg::Error(e),
                },
                None => Msg::Status(format!("Added \"{}\" to {name}.", track.title)),
            }
        });
    }

    fn remove_from_playlist(&mut self, id: i64, position: usize) {
        self.seq += 1;
        let seq = self.seq;
        self.request(move |api| {
            match api.remove_from_playlist(id, position).and_then(|()| api.playlist_tracks(id)) {
                Ok(tracks) => Msg::Tracks(seq, tracks),
                Err(e) => Msg::Error(e),
            }
        });
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Tracks(seq, tracks) if seq == self.seq => {
                self.tracks = tracks;
                self.tracks_load = Load::Ready;
            }
            Msg::TracksFailed(seq, e) if seq == self.seq => self.tracks_load = Load::Failed(e),
            Msg::Tracks(..) | Msg::TracksFailed(..) => {}
            Msg::Playlists(list) => {
                if let Some(View::Playlist(viewed)) = &mut self.view {
                    match list.iter().find(|p| p.id == viewed.id) {
                        Some(p) => viewed.name = p.name.clone(),
                        None => {
                            self.view = None;
                            self.tracks.clear();
                            self.tracks_load = Load::Idle;
                        }
                    }
                }
                self.playlists = list;
                self.playlists_load = Load::Ready;
            }
            Msg::PlaylistsFailed(e) => self.playlists_load = Load::Failed(e),
            Msg::Status(s) => self.status = s,
            Msg::Error(e) => self.status = format!("Error: {e}"),
        }
    }

    fn send_audio(&mut self, cmd: Command) {
        if self.audio.send(cmd).is_err() {
            self.status = "Error: audio output is not available.".to_owned();
        }
    }

    fn current(&self) -> Option<&Track> {
        self.queue.get(self.index)
    }

    fn play_from(&mut self, tracks: Vec<Track>, index: usize) {
        self.queue = tracks;
        self.play_index(index);
    }

    fn play_index(&mut self, index: usize) {
        let Some(track) = self.queue.get(index) else {
            return;
        };
        self.index = index;
        let url = self.api().stream_url(&track.id);
        self.status.clear();
        self.seek_drag = None;
        self.send_audio(Command::Play(url));
    }

    fn next(&mut self) {
        if self.index + 1 < self.queue.len() {
            self.play_index(self.index + 1);
        }
    }

    fn prev(&mut self) {
        self.play_index(self.index.saturating_sub(1));
    }

    fn toggle_play(&mut self) {
        let (active, playing, loading) = {
            let s = self.playback.lock().unwrap();
            (s.active, s.playing, s.loading)
        };
        if loading || self.queue.is_empty() {
            return;
        }
        match (active, playing) {
            (true, true) => self.send_audio(Command::Pause),
            (true, false) => self.send_audio(Command::Resume),
            (false, _) => self.play_index(self.index),
        }
    }

    fn poll_playback(&mut self) {
        let (finished, error, notice, playing) = {
            let mut s = self.playback.lock().unwrap();
            (
                std::mem::take(&mut s.finished),
                s.error.take(),
                s.notice.take(),
                s.playing,
            )
        };
        if let Some(n) = notice {
            self.status = format!("Error: {n}");
        }
        if let Some(e) = error {
            let title = self.current().map(|t| t.title.clone()).unwrap_or_default();
            let last = self.index + 1 >= self.queue.len();
            self.next();
            self.status = if title.is_empty() {
                format!("Error: {e}")
            } else if last {
                format!("Couldn't play \"{title}\": {e}")
            } else {
                format!("Couldn't play \"{title}\": {e}. Skipped to the next track.")
            };
        }
        if finished {
            self.next();
        }
        if playing {
            self.ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn go_home(&mut self) {
        self.seq += 1;
        self.view = None;
        self.tracks.clear();
        self.tracks_load = Load::Idle;
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let on_search = matches!(self.view, Some(View::Search(_)));
        style::card(ui, false, |ui| {
            if nav_item(ui, Icon::Home, "Home", self.view.is_none()).clicked() {
                self.go_home();
            }
            if nav_item(ui, Icon::Search, "Search", on_search).clicked() {
                if !on_search {
                    self.go_home();
                }
                self.ctx.memory_mut(|m| m.request_focus(search_id()));
            }
        });
        ui.add_space(8.0);
        style::card(ui, true, |ui| self.library(ui));
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        let create_id = egui::Id::unique("new_playlist");
        // Fixed-size rows: a bare horizontal()/right_to_left made the resizable panel grow every frame.
        let row = Vec2::new(ui.available_width(), 32.0);
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
            let label = if self.creating { "Close new playlist" } else { "Create playlist" };
            let plus = style::icon_button(ui, rect, egui::Id::unique("create_toggle"), Icon::Plus, label, true);
            if plus.clicked() {
                self.creating = !self.creating;
                if self.creating {
                    self.ctx.memory_mut(|m| m.request_focus(create_id));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new("Your Library").size(16.0).color(style::TEXT));
            });
        });

        if self.creating {
            let row = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                let create = ui.add_enabled(!self.new_playlist.trim().is_empty(), egui::Button::new("Create"));
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.new_playlist)
                        .id(create_id)
                        .hint_text("Playlist name")
                        .desired_width(ui.available_width()),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (enter || create.clicked()) && !self.new_playlist.trim().is_empty() {
                    let name = std::mem::take(&mut self.new_playlist);
                    self.creating = false;
                    self.change_playlists(move |api| api.create_playlist(&name));
                }
                if edit.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.creating = false;
                }
            });
        }
        ui.add_space(4.0);

        egui::Panel::bottom("settings")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                top: 6,
                ..Default::default()
            }))
            .resizable(false)
            .show(ui, |ui| {
                egui::CollapsingHeader::new(RichText::new("Settings").color(style::SUBTLE)).show(ui, |ui| {
                    ui.label(RichText::new("Server address").color(style::SUBTLE));
                    let edit = ui.add(egui::TextEdit::singleline(&mut self.server).desired_width(f32::INFINITY));
                    if (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        | ui.button("Reconnect").clicked()
                    {
                        self.load_playlists();
                    }
                });
            });

        match &self.playlists_load {
            Load::Loading if self.playlists.is_empty() => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Loading playlists...").color(style::SUBTLE));
                });
            }
            Load::Failed(e) => {
                ui.label(RichText::new(format!("Couldn't load playlists: {e}")).color(style::SUBTLE));
                if ui.button("Retry").clicked() {
                    self.load_playlists();
                }
            }
            Load::Ready if self.playlists.is_empty() => {
                ui.label(RichText::new("No playlists yet. Press + above to create one.").color(style::SUBTLE));
            }
            _ => {}
        }

        let viewed = self.viewed_playlist();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for p in self.playlists.clone() {
                if let Some((id, name)) = &mut self.renaming
                    && *id == p.id
                {
                    let (id, valid) = (*id, !name.trim().is_empty());
                    let edit = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.horizontal(|ui| {
                        if (ui.add_enabled(valid, egui::Button::new("Save")).clicked() || (enter && valid))
                            && let Some((_, name)) = self.renaming.take()
                        {
                            self.change_playlists(move |api| api.rename_playlist(id, &name));
                        }
                        if ui.button("Cancel").clicked() {
                            self.renaming = None;
                        }
                    });
                    continue;
                }
                if self.confirm_delete == Some(p.id) {
                    ui.label(format!("Delete \"{}\"? Its track list is lost.", p.name));
                    ui.horizontal(|ui| {
                        if ui.button("Delete").clicked() {
                            self.confirm_delete = None;
                            let id = p.id;
                            self.change_playlists(move |api| api.delete_playlist(id));
                        }
                        if ui.button("Keep").clicked() {
                            self.confirm_delete = None;
                        }
                    });
                    continue;
                }
                let resp = playlist_row(ui, &p, viewed == Some(p.id));
                if resp.clicked() {
                    self.open_view(View::Playlist(p.clone()));
                }
                resp.context_menu(|ui| {
                    if ui.button("Rename").clicked() {
                        self.renaming = Some((p.id, p.name.clone()));
                    }
                    if ui.button("Delete").clicked() {
                        self.confirm_delete = Some(p.id);
                    }
                });
            }
        });
    }

    fn search_bar(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width().min(480.0);
        let focused = ui.memory(|m| m.has_focus(search_id()));
        let stroke = if focused {
            egui::Stroke::new(2.0, style::TEXT)
        } else {
            egui::Stroke::new(1.0, style::SELECTED)
        };
        egui::Frame::new()
            .fill(style::HOVER)
            .corner_radius(24)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .stroke(stroke)
            .show(ui, |ui| {
                ui.set_width(width - 28.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                    style::paint_icon(ui, rect, Icon::Search, style::SUBTLE);
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .id(search_id())
                            .frame(egui::Frame::NONE)
                            .hint_text("What do you want to play?")
                            .font(egui::FontId::proportional(15.0))
                            .desired_width(f32::INFINITY),
                    );
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.search();
                    }
                });
            });
    }

    fn track_list(&mut self, ui: &mut egui::Ui) {
        if matches!(self.view, None | Some(View::Search(_))) {
            self.search_bar(ui);
            ui.add_space(20.0);
        }

        let (kind, title) = match &self.view {
            None => ("", "Home".to_owned()),
            Some(View::Search(q)) => ("Search results", q.clone()),
            Some(View::Channel { name, .. }) => ("Channel", name.clone()),
            Some(View::Playlist(p)) => ("Playlist", p.name.clone()),
        };
        if !kind.is_empty() {
            ui.label(RichText::new(kind).small().color(style::SUBTLE));
        }
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(RichText::new(&title).size(30.0).color(style::TEXT)).truncate());
            if let Some(View::Playlist(p)) = self.view.clone() {
                ui.menu_button("More", |ui| {
                    if ui.button("Rename").clicked() {
                        self.renaming = Some((p.id, p.name.clone()));
                    }
                    if ui.button("Delete").clicked() {
                        self.confirm_delete = Some(p.id);
                    }
                })
                .response
                .on_hover_text("Rename or delete this playlist (also on right-click in Your Library)");
            }
        });
        if matches!(self.tracks_load, Load::Ready) && self.view.is_some() {
            let n = self.tracks.len();
            let songs = if n == 1 { "1 song".to_owned() } else { format!("{n} songs") };
            ui.label(RichText::new(songs).color(style::SUBTLE));
        }
        ui.add_space(12.0);

        let empty = match (&self.tracks_load, &self.view) {
            (Load::Loading, _) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Loading tracks from the server...").color(style::SUBTLE));
                });
                return;
            }
            (Load::Failed(e), _) => {
                ui.label(format!("Couldn't load tracks: {e}"));
                if let Some(view) = self.view.clone()
                    && ui.button("Try again").clicked()
                {
                    self.open_view(view);
                }
                return;
            }
            (_, None) => "Search for a song or artist above, or open a playlist from Your Library.",
            (_, Some(View::Search(_))) => "No playable tracks found. Live streams are left out; try other words.",
            (_, Some(View::Channel { .. })) => "This channel has no playable uploads.",
            (_, Some(View::Playlist(_))) => "This playlist is empty. Hover a track and press + to add it here.",
        };
        if self.tracks.is_empty() {
            ui.label(RichText::new(empty).color(style::SUBTLE));
            return;
        }

        let cols = Columns::new(ui.available_width());
        table_header(ui, &cols);

        let current_id = self.current().map(|t| t.id.clone());
        let playing = self.playback.lock().unwrap().playing;
        let viewed = self.viewed_playlist();
        let mut action = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, t) in self.tracks.iter().enumerate() {
                let state = match (current_id.as_deref() == Some(t.id.as_str()), playing) {
                    (true, true) => RowState::Playing,
                    (true, false) => RowState::Current,
                    (false, _) => RowState::Other,
                };
                if let Some(a) = track_row(ui, &cols, i, t, state, viewed, &self.playlists) {
                    action = Some(a);
                }
            }
        });

        match action {
            Some(RowAction::Play(i)) => self.play_from(self.tracks.clone(), i),
            Some(RowAction::Channel(id, name)) => self.open_view(View::Channel { id, name }),
            Some(RowAction::Add(p, t)) => self.add_to_playlist(&p, t),
            Some(RowAction::Remove(pid, i)) => self.remove_from_playlist(pid, i),
            None => {}
        }
    }

    fn now_playing(&mut self, ui: &mut egui::Ui) {
        let (active, playing, loading, position) = {
            let s = self.playback.lock().unwrap();
            (s.active, s.playing, s.loading, s.position)
        };
        let full = ui.available_rect_before_wrap();
        let side = (full.width() * 0.3).min(360.0);
        let left = Rect::from_min_size(full.min, Vec2::new(side, full.height()));
        let right = Rect::from_min_max(egui::pos2(full.right() - side, full.top()), full.max);
        let center = Rect::from_min_max(
            egui::pos2(left.right() + 16.0, full.top()),
            egui::pos2(right.left() - 16.0, full.bottom()),
        );

        let status = if loading { "Opening stream...".to_owned() } else { self.status.clone() };
        let mut open_channel = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.horizontal_centered(|ui| {
                let Some(t) = self.current() else {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Nothing playing").color(style::TEXT));
                        status_line(ui, &status, "Click a track to start.");
                    });
                    return;
                };
                ui.add(
                    egui::Image::new(t.thumbnail_url())
                        .fit_to_exact_size(Vec2::splat(56.0))
                        .maintain_aspect_ratio(false)
                        .corner_radius(4.0)
                        .alt_text(""),
                );
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(RichText::new(&t.title).color(style::TEXT)).truncate());
                    let channel = ui
                        .add(
                            egui::Label::new(RichText::new(&t.channel).small().color(style::SUBTLE))
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Show this channel's uploads");
                    if channel.clicked() {
                        open_channel = Some(View::Channel {
                            id: t.channel_id.clone(),
                            name: t.channel.clone(),
                        });
                    }
                    status_line(ui, &status, "");
                });
            });
        });
        if let Some(view) = open_channel {
            self.open_view(view);
        }

        let has_track = self.current().is_some();
        let controls = Rect::from_center_size(
            egui::pos2(center.center().x, center.top() + 22.0),
            Vec2::new(164.0, 40.0),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(controls)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                let can_prev = has_track && self.index > 0;
                if style::icon_button(ui, r, egui::Id::unique("prev"), Icon::Prev, "Previous track", can_prev).clicked() {
                    self.prev();
                }
                if style::play_button(ui, 40.0, playing, has_track && !loading).clicked() {
                    self.toggle_play();
                }
                let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                let can_next = self.index + 1 < self.queue.len();
                if style::icon_button(ui, r, egui::Id::unique("next"), Icon::Next, "Next track", can_next).clicked() {
                    self.next();
                }
            },
        );

        let duration = self.current().map_or(0, |t| t.duration) as f32;
        let mut pos = self.seek_drag.unwrap_or(position.as_secs_f32()).min(duration);
        let progress = Rect::from_min_max(
            egui::pos2(center.left(), center.top() + 48.0),
            egui::pos2(center.right(), center.top() + 68.0),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(progress)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                time_label(ui, pos, Align::Max);
                let width = ui.available_width() - 48.0;
                let seek = style::bar(ui, &mut pos, duration, 5.0, width, active, "Seek");
                if seek.is_pointer_button_down_on() {
                    self.seek_drag = Some(pos);
                } else if seek.changed() || seek.drag_stopped() || seek.clicked() {
                    self.seek_drag = None;
                    self.playback.lock().unwrap().position = Duration::from_secs_f32(pos);
                    self.send_audio(Command::Seek(Duration::from_secs_f32(pos)));
                }
                time_label(ui, duration, Align::Min);
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(right)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                if style::bar(ui, &mut self.volume, 1.0, 0.05, 120.0, true, "Volume").changed() {
                    let v = self.volume;
                    self.send_audio(Command::Volume(v));
                }
                let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                style::paint_icon(ui, r, Icon::Speaker, style::SUBTLE);
            },
        );
    }
}

fn search_id() -> egui::Id {
    egui::Id::unique("search_field")
}

/// m:ss in a fixed-width slot so the progress bar does not shift as the digits change.
fn time_label(ui: &mut egui::Ui, secs: f32, align: Align) {
    let layout = Layout::left_to_right(Align::Center).with_main_align(align);
    ui.allocate_ui_with_layout(Vec2::new(40.0, 16.0), layout, |ui| {
        ui.label(RichText::new(clock(secs as u32)).small().color(style::SUBTLE));
    });
}

/// Small grey line in the now-playing area; the full text is on hover when it gets cut.
fn status_line(ui: &mut egui::Ui, status: &str, idle: &str) {
    let text = if status.is_empty() { idle } else { status };
    if !text.is_empty() {
        ui.add(egui::Label::new(RichText::new(text).small().color(style::SUBTLE)).truncate())
            .on_hover_text(text);
    }
}

fn nav_item(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, label));
    let color = if active || resp.hovered() { style::TEXT } else { style::SUBTLE };
    if resp.has_focus() {
        style::focus_ring(ui, rect, 4);
    }
    let icon_rect = Rect::from_center_size(egui::pos2(rect.left() + 18.0, rect.center().y), Vec2::splat(22.0));
    style::paint_icon(ui, icon_rect, icon, color);
    ui.painter().text(
        egui::pos2(rect.left() + 44.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(16.0),
        color,
    );
    resp
}

fn playlist_row(ui: &mut egui::Ui, p: &Playlist, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &p.name));
    if resp.is_pointer_button_down_on() || selected {
        ui.painter().rect_filled(rect, 6, style::SELECTED);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 6, style::HOVER);
    }
    if resp.has_focus() {
        style::focus_ring(ui, rect, 6);
    }
    let art = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::splat(40.0));
    style::avatar(ui, art, p.id, &p.name);
    let text_x = art.right() + 12.0;
    let max = rect.right() - text_x - 8.0;
    let name_color = if selected { style::ACCENT } else { style::TEXT };
    let name = style::line(ui, &p.name, 15.0, name_color, max);
    let kind = style::line(ui, "Playlist", 12.5, style::SUBTLE, max);
    ui.painter()
        .galley(egui::pos2(text_x, rect.center().y - name.size().y), name, name_color);
    ui.painter()
        .galley(egui::pos2(text_x, rect.center().y + 2.0), kind, style::SUBTLE);
    resp.on_hover_text("Open; right-click to rename or delete")
}

/// Column widths of the track table; the channel column only appears when there is room for it.
struct Columns {
    index: f32,
    title: f32,
    channel: f32,
    actions: f32,
    duration: f32,
}

impl Columns {
    fn new(width: f32) -> Self {
        // Narrow tables give the action buttons the duration's place on hover instead of a column.
        let (index, actions, duration) = (44.0, if width >= 560.0 { 72.0 } else { 0.0 }, 64.0);
        let rest = width - index - actions - duration;
        let channel = if width >= 720.0 { rest * 0.35 } else { 0.0 };
        Self {
            index,
            title: rest - channel,
            channel,
            actions,
            duration,
        }
    }
}

fn table_header(ui: &mut egui::Ui, cols: &Columns) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), egui::Sense::hover());
    let y = rect.center().y;
    let font = egui::FontId::proportional(13.0);
    let painter = ui.painter();
    let at = |x: f32| egui::pos2(rect.left() + x, y);
    painter.text(at(cols.index / 2.0), egui::Align2::CENTER_CENTER, "#", font.clone(), style::SUBTLE);
    painter.text(at(cols.index), egui::Align2::LEFT_CENTER, "Title", font.clone(), style::SUBTLE);
    if cols.channel > 0.0 {
        painter.text(at(cols.index + cols.title), egui::Align2::LEFT_CENTER, "Channel", font, style::SUBTLE);
    }
    let clock = Rect::from_center_size(egui::pos2(rect.right() - 16.0 - 14.0, y), Vec2::splat(16.0));
    style::paint_icon(ui, clock, Icon::Clock, style::SUBTLE);
    ui.painter()
        .hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, style::HOVER));
    ui.add_space(8.0);
}

#[derive(PartialEq)]
enum RowState {
    Playing,
    Current,
    Other,
}

fn track_row(
    ui: &mut egui::Ui,
    cols: &Columns,
    i: usize,
    t: &Track,
    state: RowState,
    viewed: Option<i64>,
    playlists: &[Playlist],
) -> Option<RowAction> {
    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), egui::Sense::click());
    let label = format!("Play {} by {}", t.title, t.channel);
    row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let mut action = row.clicked().then_some(RowAction::Play(i));

    let base = ui.scope_id().with(("track", i));
    let (plus_id, minus_id) = (base.with("add"), base.with("remove"));
    let menu_open = egui::Popup::is_id_open(ui.ctx(), plus_id.with("popup"));
    let focus_inside = ui.memory(|m| m.has_focus(plus_id) || m.has_focus(minus_id));
    let hot = ui.rect_contains_pointer(rect) || row.has_focus() || focus_inside || menu_open;

    if row.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 4, style::SELECTED);
    } else if hot {
        ui.painter().rect_filled(rect, 4, style::HOVER);
    }
    if row.has_focus() {
        style::focus_ring(ui, rect, 4);
    }

    let cy = rect.center().y;
    let index_center = egui::pos2(rect.left() + cols.index / 2.0, cy);
    let glyph = Rect::from_center_size(index_center, Vec2::splat(14.0));
    let number = |color| {
        let font = egui::FontId::proportional(14.0);
        ui.painter()
            .text(index_center, egui::Align2::CENTER_CENTER, (i + 1).to_string(), font, color);
    };
    match (&state, hot) {
        (RowState::Playing, _) => style::paint_icon(ui, glyph, Icon::Bars, style::ACCENT),
        (_, true) => style::paint_icon(ui, glyph, Icon::Play, style::TEXT),
        (RowState::Current, false) => number(style::ACCENT),
        (RowState::Other, false) => number(style::SUBTLE),
    }

    let x = rect.left() + cols.index;
    let thumb = Rect::from_min_size(egui::pos2(x, cy - 20.0), Vec2::splat(40.0));
    ui.put(
        thumb,
        egui::Image::new(t.thumbnail_url())
            .fit_to_exact_size(Vec2::splat(40.0))
            .maintain_aspect_ratio(false)
            .corner_radius(4.0)
            .alt_text(""),
    );
    let text_x = thumb.right() + 12.0;
    let text_w = x + cols.title - text_x - 12.0;
    let title_color = if state == RowState::Other { style::TEXT } else { style::ACCENT };
    let channel_color = if hot { style::TEXT } else { style::SUBTLE };

    // The channel sits under the title, or in its own column when the table is wide enough.
    let (title_y, channel_pos, channel_w) = if cols.channel > 0.0 {
        (cy - 9.0, egui::pos2(x + cols.title, cy - 8.0), cols.channel - 16.0)
    } else {
        (cy - 18.0, egui::pos2(text_x, cy + 2.0), text_w)
    };
    let title = style::line(ui, &t.title, 15.0, title_color, text_w);
    ui.painter()
        .galley(egui::pos2(text_x, title_y), title, title_color);
    let channel = style::line(ui, &t.channel, 13.0, channel_color, channel_w);
    let channel_rect = Rect::from_min_size(channel_pos, channel.size());
    let link = ui
        .interact(channel_rect, base.with("channel"), egui::Sense::click())
        .on_hover_text("Show this channel's uploads");
    link.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &t.channel));
    if link.hovered() {
        ui.painter()
            .hline(channel_rect.x_range(), channel_rect.bottom(), egui::Stroke::new(1.0, channel_color));
    }
    if link.has_focus() {
        style::focus_ring(ui, channel_rect.expand(2.0), 2);
    }
    ui.painter().galley(channel_pos, channel, channel_color);
    if link.clicked() {
        action = Some(RowAction::Channel(t.channel_id.clone(), t.channel.clone()));
    }

    let actions_inline = hot && cols.actions == 0.0;
    if !actions_inline {
        ui.painter().text(
            egui::pos2(rect.right() - 16.0, cy),
            egui::Align2::RIGHT_CENTER,
            clock(t.duration),
            egui::FontId::proportional(14.0),
            style::SUBTLE,
        );
    }

    // Row actions show on hover or keyboard focus, so they stay reachable without a mouse.
    if hot {
        let actions_left = if actions_inline {
            rect.right() - 72.0
        } else {
            rect.right() - cols.duration - cols.actions
        };
        let plus_rect = Rect::from_center_size(egui::pos2(actions_left + 52.0, cy), Vec2::splat(30.0));
        let plus = style::icon_button(ui, plus_rect, plus_id, Icon::Plus, "Add to playlist", true);
        egui::Popup::menu(&plus).show(|ui| {
            ui.label(RichText::new("Add to playlist").small().color(style::SUBTLE));
            if playlists.is_empty() {
                ui.label("No playlists yet. Create one in Your Library.");
            }
            for p in playlists {
                if ui.button(&p.name).clicked() {
                    action = Some(RowAction::Add(p.clone(), t.clone()));
                    ui.close();
                }
            }
        });
        if let Some(pid) = viewed {
            let minus_rect = Rect::from_center_size(egui::pos2(actions_left + 18.0, cy), Vec2::splat(30.0));
            let minus = style::icon_button(ui, minus_rect, minus_id, Icon::Minus, "Remove from this playlist", true);
            if minus.clicked() {
                action = Some(RowAction::Remove(pid, i));
            }
        }
    }
    action
}

enum RowAction {
    Play(usize),
    Channel(String, String),
    Add(Playlist, Track),
    Remove(i64, usize),
}

fn clock(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg);
        }
        self.poll_playback();

        let nothing_focused = ui.ctx().memory(|m| m.focused().is_none());
        if nothing_focused && ui.input(|i| i.key_pressed(Key::Space)) {
            self.toggle_play();
        }

        egui::Panel::bottom("now_playing")
            .exact_size(88.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(style::BG).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui, |ui| self.now_playing(ui));
        // The black panel margins form the 8px gutter between the rounded cards.
        egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(300.0)
            .size_range(220.0..=420.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(style::BG).inner_margin(egui::Margin {
                left: 8,
                right: 0,
                top: 8,
                bottom: 0,
            }))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(style::BG).inner_margin(egui::Margin {
                left: 8,
                right: 8,
                top: 8,
                bottom: 0,
            }))
            .show(ui, |ui| style::card(ui, true, |ui| self.track_list(ui)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_formats() {
        assert_eq!(super::clock(5), "0:05");
        assert_eq!(super::clock(3674), "1:01:14");
        assert_eq!(super::clock(22258), "6:10:58");
    }
}
