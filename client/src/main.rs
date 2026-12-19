// Release builds are GUI-only on Windows: no empty console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod audio;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Align, Key, Layout, RichText, Slider, Vec2};
use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu;
use reqwest::blocking::Client;
use shared::{Playlist, Track};

use api::Api;
use audio::Command;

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

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        // One-line rows: a bare right_to_left layout would also claim all remaining height.
        let row = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
        egui::CollapsingHeader::new("Server").show(ui, |ui| {
            ui.label("Server address");
            let edit = ui.text_edit_singleline(&mut self.server);
            if (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                | ui.button("Reconnect").clicked()
            {
                self.load_playlists();
            }
        });
        ui.separator();

        ui.heading("Search");
        let edit = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Song, artist or album")
                .desired_width(f32::INFINITY),
        );
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.search();
        }
        if ui
            .add_enabled(!self.query.trim().is_empty(), egui::Button::new("Search"))
            .clicked()
        {
            self.search();
        }
        ui.separator();

        ui.heading("Playlists");
        // Button first, right to left, so the text field takes exactly the width that is left.
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            let create = ui.add_enabled(!self.new_playlist.trim().is_empty(), egui::Button::new("Create"));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.new_playlist)
                    .hint_text("New playlist name")
                    .desired_width(ui.available_width()),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (enter || create.clicked()) && !self.new_playlist.trim().is_empty() {
                let name = std::mem::take(&mut self.new_playlist);
                self.change_playlists(move |api| api.create_playlist(&name));
            }
        });

        match &self.playlists_load {
            Load::Loading if self.playlists.is_empty() => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading playlists...");
                });
            }
            Load::Failed(e) => {
                ui.label(format!("Couldn't load playlists: {e}"));
                if ui.button("Retry").clicked() {
                    self.load_playlists();
                }
            }
            Load::Ready if self.playlists.is_empty() => {
                ui.label("No playlists yet. Name one above and press Create.");
            }
            _ => {}
        }

        let viewed = self.viewed_playlist();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for p in self.playlists.clone() {
                if let Some((id, name)) = &mut self.renaming
                    && *id == p.id
                {
                    let (id, valid) = (*id, !name.trim().is_empty());
                    ui.text_edit_singleline(name);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(valid, egui::Button::new("Save")).clicked()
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
                // No outer horizontal(): its item spacing made the row wider than the panel,
                // and the resizable panel grew to fit it every frame.
                ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Delete").clicked() {
                        self.confirm_delete = Some(p.id);
                    }
                    if ui.small_button("Rename").clicked() {
                        self.renaming = Some((p.id, p.name.clone()));
                    }
                    let open = egui::Button::selectable(viewed == Some(p.id), p.name.as_str()).truncate();
                    if ui.add_sized([ui.available_width(), 0.0], open).clicked() {
                        self.open_view(View::Playlist(p.clone()));
                    }
                });
            }
        });
    }

    fn track_list(&mut self, ui: &mut egui::Ui) {
        match &self.view {
            Some(View::Search(q)) => ui.heading(format!("Results for \"{q}\"")),
            Some(View::Channel { name, .. }) => ui.heading(format!("Uploads from {name}")),
            Some(View::Playlist(p)) => ui.heading(&p.name),
            None => ui.heading("tunebox"),
        };
        ui.add_space(4.0);

        let empty = match (&self.tracks_load, &self.view) {
            (Load::Loading, _) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading tracks from the server...");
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
            (_, None) => "Search for a song or artist in the sidebar, or open a playlist.",
            (_, Some(View::Search(_))) => "No playable tracks found. Live streams are left out; try other words.",
            (_, Some(View::Channel { .. })) => "This channel has no playable uploads.",
            (_, Some(View::Playlist(_))) => "This playlist is empty. Use \"+ Add\" on any track to fill it.",
        };
        if self.tracks.is_empty() {
            ui.label(empty);
            return;
        }

        let playing_id = self.current().map(|t| t.id.clone());
        let viewed = self.viewed_playlist();
        let mut action = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, t) in self.tracks.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Image::new(t.thumbnail_url())
                            .fit_to_exact_size(Vec2::new(64.0, 36.0))
                            .corner_radius(2.0)
                            .alt_text(""),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(pid) = viewed
                            && ui.button("Remove").on_hover_text("Remove from this playlist").clicked()
                        {
                            action = Some(RowAction::Remove(pid, i));
                        }
                        ui.menu_button("+ Add", |ui| {
                            if self.playlists.is_empty() {
                                ui.label("No playlists yet. Create one in the sidebar.");
                            }
                            for p in &self.playlists {
                                if ui.button(&p.name).clicked() {
                                    action = Some(RowAction::Add(p.clone(), t.clone()));
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text("Add to a playlist");
                        ui.label(mmss(t.duration));
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            let title = egui::Button::selectable(playing_id.as_ref() == Some(&t.id), t.title.as_str())
                                .truncate();
                            if ui.add(title).on_hover_text("Play from here").clicked() {
                                action = Some(RowAction::Play(i));
                            }
                            if ui
                                .link(&t.channel)
                                .on_hover_text("Show this channel's uploads")
                                .clicked()
                            {
                                action = Some(RowAction::Channel(t.channel_id.clone(), t.channel.clone()));
                            }
                        });
                    });
                });
                ui.add_space(2.0);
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
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            match self.current() {
                Some(t) => {
                    ui.add(
                        egui::Image::new(t.thumbnail_url())
                            .fit_to_exact_size(Vec2::new(96.0, 54.0))
                            .corner_radius(2.0)
                            .alt_text(""),
                    );
                    ui.vertical(|ui| {
                        ui.set_width(220.0);
                        ui.add(egui::Label::new(RichText::new(&t.title).strong()).truncate());
                        ui.add(egui::Label::new(&t.channel).truncate());
                    });
                }
                None => {
                    ui.label("Nothing playing. Click a track title to start.");
                }
            }

            let has_track = self.current().is_some();
            if ui
                .add_enabled(has_track && self.index > 0, egui::Button::new("Prev"))
                .on_hover_text("Previous track")
                .clicked()
            {
                self.prev();
            }
            let label = if playing { "Pause" } else { "Play" };
            if ui
                .add_enabled(has_track && !loading, egui::Button::new(label))
                .on_hover_text("Play or pause (Space)")
                .clicked()
            {
                self.toggle_play();
            }
            if ui
                .add_enabled(self.index + 1 < self.queue.len(), egui::Button::new("Next"))
                .on_hover_text("Next track")
                .clicked()
            {
                self.next();
            }

            let duration = self.current().map_or(0, |t| t.duration) as f32;
            let mut pos = self
                .seek_drag
                .unwrap_or(position.as_secs_f32())
                .min(duration);
            ui.label(mmss(pos as u32));
            ui.spacing_mut().slider_width = (ui.available_width() - 260.0).max(80.0);
            let seek = ui
                .add_enabled(active, Slider::new(&mut pos, 0.0..=duration.max(1.0)).show_value(false))
                .on_hover_text("Seek");
            if seek.dragged() {
                self.seek_drag = Some(pos);
            }
            if seek.drag_stopped() || (seek.changed() && !seek.dragged()) {
                self.seek_drag = None;
                self.playback.lock().unwrap().position = Duration::from_secs_f32(pos);
                self.send_audio(Command::Seek(Duration::from_secs_f32(pos)));
            }
            ui.label(mmss(duration as u32));

            ui.spacing_mut().slider_width = 90.0;
            ui.label("Volume");
            if ui
                .add(Slider::new(&mut self.volume, 0.0..=1.0).show_value(false))
                .on_hover_text("Volume")
                .changed()
            {
                let v = self.volume;
                self.send_audio(Command::Volume(v));
            }
        });
        let line = if loading {
            "Opening stream..."
        } else {
            self.status.as_str()
        };
        ui.label(line);
        ui.add_space(4.0);
    }
}

enum RowAction {
    Play(usize),
    Channel(String, String),
    Add(Playlist, Track),
    Remove(i64, usize),
}

fn mmss(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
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

        egui::Panel::bottom("now_playing").show(ui, |ui| self.now_playing(ui));
        egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(260.0)
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().show(ui, |ui| self.track_list(ui));
    }
}
