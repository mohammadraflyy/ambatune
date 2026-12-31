//! Menus and library management: the track ⋯ menu, playlist menu, "+" menu, hidden songs and
//! channels, offline downloads, playlist edit/rename/delete/cover, reordering, sharing and import.

use std::time::Duration;

use shared::{ChannelSource, Download, DownloadStatus, HiddenItem, HiddenKind, ImportJob, ImportStatus, NewHidden, NewImport, Playlist, Track};
use slint::{ComponentHandle, Image, SharedString};

use crate::api::enc;
use crate::{App, Confirm, Cover, IconData, Icons, ListV, Load, MenuEntry, Toast, View, fill, vm, watch_url, win, with_app};

#[derive(Clone)]
pub enum Act {
    None,
    Sub,
    Queue(Track),
    Like(Track),
    Download(Track),
    RemoveDownload(Track),
    HideSong(Track),
    HideChannel(Track),
    ChannelSource(Track, &'static str),
    Channel(Track),
    YouTube(Track),
    Copy(Track),
    RemoveFromPlaylist(i64, usize),
    Rename(i64),
    Edit(i64),
    Export(i64),
    CopyText(i64),
    Delete(i64),
    NewPlaylist,
    ImportPlaylist,
    ImportFile,
    Sleep(u32),
    SleepEnd,
    SleepOff,
}

const FORMAT: &str = "ambatune-playlist";

#[derive(serde::Serialize, serde::Deserialize)]
struct PlaylistFile {
    format: String,
    version: u32,
    name: String,
    description: Option<String>,
    tracks: Vec<Track>,
}

/// Reads an Ambatune playlist export; anything else is rejected (share.js parsePlaylistFile).
fn parse_playlist_file(text: &str) -> Option<PlaylistFile> {
    let f: PlaylistFile = serde_json::from_str(text).ok()?;
    let valid_id = |id: &str| id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    (f.format == FORMAT && f.version == 1 && f.tracks.iter().all(|t| valid_id(&t.id))).then_some(f)
}

pub fn playlist_as_text(name: &str, tracks: &[Track]) -> String {
    std::iter::once(name.to_string())
        .chain(tracks.iter().enumerate().map(|(i, t)| format!("{}. {} ({}) {}", i + 1, t.title, t.channel, watch_url(t))))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Which service a pasted import link points at (importer.js serviceOf).
pub fn service_of(text: &str) -> Option<&'static str> {
    let rest = text.trim().strip_prefix("https://").or_else(|| text.trim().strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.to_lowercase();
    let is = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    Some(if is("spotify.com") || is("spotify.link") {
        "Spotify"
    } else if is("music.apple.com") {
        "Apple Music"
    } else if is("deezer.com") || is("deezer.page.link") {
        "Deezer"
    } else if is("music.youtube.com") {
        "YouTube Music"
    } else if is("youtube.com") || is("youtu.be") {
        "YouTube"
    } else {
        ""
    })
}

impl App {
    fn entry(&self, kind: i32, label: &SharedString, icon: IconData, danger: bool) -> MenuEntry {
        MenuEntry { kind, label: label.clone(), icon, danger }
    }

    /// Shows the shared popup menu at (x, y) with one action per entry.
    pub fn show_menu(&mut self, items: Vec<(MenuEntry, Act)>, x: f32, y: f32) {
        let ui = self.ui();
        let h: f32 = items.iter().map(|(i, _)| if i.kind == 1 { 9.0 } else { 40.0 }).sum::<f32>() + 8.0;
        let (entries, acts): (Vec<MenuEntry>, Vec<Act>) = items.into_iter().unzip();
        ui.set_menu_items(vm(entries));
        ui.set_menu_h(h);
        self.menu_acts = acts;
        ui.invoke_open_menu(x, y);
        crate::pop_in(&ui, crate::AppWindow::set_pop);
    }

    fn sep(&self) -> (MenuEntry, Act) {
        (MenuEntry { kind: 1, ..Default::default() }, Act::None)
    }

    /// The track ⋯ menu (trackMenu in app.js); `playlist` offers removal from that playlist.
    pub fn track_menu(&mut self, t: Track, playlist: Option<(i64, usize)>, x: f32, y: f32) {
        let s = self.s.clone();
        let ui = self.ui();
        let ic = ui.global::<Icons>();
        let liked = self.likes.contains(&t.id);
        let downloaded = self.download_status(&t.id).is_some();
        let mut items = vec![
            (self.entry(2, &s.add_to_playlist, ic.get_plus(), false), Act::Sub),
            (self.entry(0, &s.add_to_queue, ic.get_queue(), false), Act::Queue(t.clone())),
            (
                self.entry(0, if liked { &s.unlike } else { &s.like }, if liked { ic.get_heart_filled() } else { ic.get_heart() }, false),
                Act::Like(t.clone()),
            ),
            if downloaded {
                (self.entry(0, &s.remove_download, ic.get_trash(), false), Act::RemoveDownload(t.clone()))
            } else {
                (self.entry(0, &s.download, ic.get_download(), false), Act::Download(t.clone()))
            },
            self.sep(),
            (self.entry(0, &s.hide_song, ic.get_hide(), false), Act::HideSong(t.clone())),
            (self.entry(0, &fill(&s.hide_channel, &[("channel", &t.channel)]).into(), ic.get_hide(), false), Act::HideChannel(t.clone())),
            self.sep(),
            (self.entry(0, &s.mark_official, ic.get_person(), false), Act::ChannelSource(t.clone(), "official")),
            (self.entry(0, &s.mark_unofficial, ic.get_hide(), false), Act::ChannelSource(t.clone(), "rejected")),
            self.sep(),
            (self.entry(0, &s.go_to_channel, ic.get_person(), false), Act::Channel(t.clone())),
            (self.entry(0, &s.open_on_youtube, ic.get_forward(), false), Act::YouTube(t.clone())),
            (self.entry(0, &s.copy_link, ic.get_edit(), false), Act::Copy(t.clone())),
        ];
        if let Some((id, index)) = playlist {
            items.push(self.sep());
            items.push((self.entry(0, &s.remove_from_playlist, ic.get_minus(), true), Act::RemoveFromPlaylist(id, index)));
        }
        let mut sub = vec![self.entry(0, &s.new_playlist, ic.get_plus(), false)];
        let lists = self.playlists.clone().unwrap_or_default();
        if !lists.is_empty() {
            sub.push(MenuEntry { kind: 1, ..Default::default() });
        }
        sub.extend(lists.iter().map(|(p, _)| self.entry(0, &p.name.clone().into(), ic.get_library(), false)));
        ui.set_sub_items(vm(sub));
        self.menu_track = Some(t);
        self.show_menu(items, x, y);
    }

    pub fn playlist_menu(&mut self, id: i64, x: f32, y: f32) {
        let s = self.s.clone();
        let ui = self.ui();
        let ic = ui.global::<Icons>();
        let items = vec![
            (self.entry(0, &s.rename, ic.get_edit(), false), Act::Rename(id)),
            (self.entry(0, &s.edit_details, ic.get_edit(), false), Act::Edit(id)),
            (self.entry(0, &s.export_playlist, ic.get_download(), false), Act::Export(id)),
            (self.entry(0, &s.copy_as_text, ic.get_edit(), false), Act::CopyText(id)),
            self.sep(),
            (self.entry(0, &s.delete, ic.get_trash(), true), Act::Delete(id)),
        ];
        self.show_menu(items, x, y);
    }

    pub fn new_menu(&mut self, x: f32, y: f32) {
        let s = self.s.clone();
        let ui = self.ui();
        let ic = ui.global::<Icons>();
        let items = vec![
            (self.entry(0, &s.create_playlist, ic.get_plus(), false), Act::NewPlaylist),
            (self.entry(0, &s.import_playlist, ic.get_library(), false), Act::ImportPlaylist),
            (self.entry(0, &s.import_playlist_file, ic.get_download(), false), Act::ImportFile),
        ];
        self.show_menu(items, x, y);
    }

    pub fn menu_pick(&mut self, i: usize) {
        let Some(act) = self.menu_acts.get(i).cloned() else { return };
        match act {
            Act::None | Act::Sub => {}
            Act::Queue(t) => self.add_to_queue(t),
            Act::Like(t) => self.toggle_like(t),
            Act::Download(t) => self.download(t),
            Act::RemoveDownload(t) => self.remove_download(t),
            Act::HideSong(t) => self.hide_item(HiddenKind::Track, t.id.clone(), t.title.clone()),
            Act::HideChannel(t) => self.hide_item(HiddenKind::Channel, t.channel_id.clone(), t.channel.clone()),
            Act::ChannelSource(t, kind) => self.mark_channel(t, kind),
            Act::Channel(t) => self.open_channel(&t.channel, &t.channel_id),
            Act::YouTube(t) => {
                if let Err(e) = win::open_url(&watch_url(&t)) {
                    let msg = self.text.open_error(&e);
                    self.toast(msg, true, Toast::None);
                }
            }
            Act::Copy(t) => self.copy(&watch_url(&t), self.text.link_copied()),
            Act::RemoveFromPlaylist(id, index) => self.remove_from_playlist(id, index),
            Act::Rename(id) => {
                let Some(p) = self.playlist(id).map(|x| x.0) else { return };
                let ui = self.ui();
                ui.set_rename_title(fill(&self.s.new_name_for, &[("name", &p.name)]).into());
                ui.set_rename_name(p.name.into());
                self.rename_target = Some(id);
                ui.invoke_show_rename();
                crate::pop_in(&ui, crate::AppWindow::set_pop);
            }
            Act::Edit(id) => self.open_editor(id),
            Act::Export(id) => self.export_playlist(id),
            Act::CopyText(id) => {
                if let Some((p, t)) = self.playlist(id) {
                    let msg = self.s.copied.to_string();
                    self.copy(&playlist_as_text(&p.name, &t), msg);
                }
            }
            Act::Delete(id) => {
                let Some((p, t)) = self.playlist(id) else { return };
                let s = self.s.clone();
                let text = fill(&s.delete_text, &[("name", &p.name), ("songs", &self.text.songs(t.len()))]);
                self.confirm_dialog(&s.delete_title, &text, &s.delete, true, Confirm::Delete(id));
            }
            Act::NewPlaylist => {
                if self.settings.sidebar == "collapsed" {
                    self.settings.sidebar = "expanded".into();
                    self.render_sidebar();
                }
                self.ui().invoke_start_create();
            }
            Act::ImportPlaylist => self.open_import(),
            Act::ImportFile => self.import_playlist_file(),
            Act::Sleep(m) => self.sleep_minutes(m),
            Act::SleepEnd => self.sleep_end_of_track(),
            Act::SleepOff => self.sleep_off(),
        }
    }

    pub fn sub_pick(&mut self, i: usize) {
        let Some(t) = self.menu_track.clone() else { return };
        if i == 0 {
            let name = self.song_info(&t).0;
            self.create_playlist(if name.is_empty() { t.title.clone() } else { name }, Some(t));
        } else if let Some((p, _)) = self.playlists.clone().unwrap_or_default().get(i - 2) {
            self.add_to_playlist(p.id, t, false);
        }
    }

    pub fn playlist(&self, id: i64) -> Option<(Playlist, Vec<Track>)> {
        self.playlists.as_ref()?.iter().find(|(p, _)| p.id == id).cloned()
    }

    fn copy(&mut self, text: &str, ok: String) {
        let msg = match win::copy_text(text) {
            Ok(()) => (ok, false),
            Err(e) => (self.text.copy_error(&e), true),
        };
        self.toast(msg.0, msg.1, Toast::None);
    }

    pub fn confirm_dialog(&mut self, title: &str, text: &str, ok: &str, danger: bool, action: Confirm) {
        let ui = self.ui();
        ui.set_confirm_title(title.into());
        ui.set_confirm_text(text.into());
        ui.set_confirm_ok(ok.into());
        ui.set_confirm_danger(danger);
        ui.set_confirm_cancel(SharedString::new());
        self.confirm = Some(action);
        ui.invoke_show_confirm();
        crate::pop_in(&ui, crate::AppWindow::set_pop);
    }

    pub fn confirmed(&mut self, ok: bool) {
        let Some(action) = self.confirm.take() else { return };
        if let Confirm::Adopt(sub) = action {
            // Both buttons open the new account; Start fresh leaves the library where it is.
            self.switch_profile(Some(sub), ok);
            return;
        }
        if !ok {
            return;
        }
        match action {
            Confirm::AddDuplicate(id, t) => self.add_to_playlist(id, t, true),
            Confirm::Reset(name) => self.reset_section(&name),
            Confirm::ResetAll => self.reset_all(),
            Confirm::Delete(id) => self.delete_playlist(id),
            Confirm::SignOut(sub) => self.sign_out(sub),
            Confirm::Remove(sub) => self.remove_profile(sub),
            Confirm::Adopt(_) => {}
        }
    }

    // ---- hidden songs and channels

    pub fn load_hidden(&mut self) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let list = api.get::<Vec<HiddenItem>>("/hidden").unwrap_or_default();
            with_app(move |app| {
                app.hidden = list;
                app.render_settings();
            });
        });
    }

    pub fn is_hidden(&self, t: &Track) -> bool {
        self.hidden.iter().any(|h| match h.kind {
            HiddenKind::Track => h.id == t.id,
            HiddenKind::Channel => h.id == t.channel_id,
        })
    }

    fn hide_item(&mut self, kind: HiddenKind, id: String, label: String) {
        let Some(api) = self.api.clone() else { return };
        let k = if kind == HiddenKind::Track { "track" } else { "channel" };
        std::thread::spawn(move || {
            let res = api.put(&format!("/hidden/{k}/{}", enc(&id)), &NewHidden { label: label.clone() });
            with_app(move |app| match res {
                Ok(()) => {
                    app.hidden.retain(|h| !(h.kind == kind && h.id == id));
                    app.hidden.push(HiddenItem { kind, id, label: label.clone() });
                    let tpl = if kind == HiddenKind::Track { app.s.hidden_song.clone() } else { app.s.hidden_channel.clone() };
                    let msg = fill(&tpl, &[("label", &label)]);
                    app.toast(msg, false, Toast::None);
                    app.render_settings();
                }
                Err(e) => {
                    let msg = fill(&app.s.hide_error, &[("msg", &app.err_text(&e))]);
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    /// The user's call on whether a channel publishes the artist's own releases; the server's
    /// source check follows it from the next search or recommendation on.
    fn mark_channel(&mut self, t: Track, kind: &'static str) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let body = ChannelSource { kind: kind.to_string(), channel: t.channel.clone() };
            let res = api.put(&format!("/channels/{}/source", enc(&t.channel_id)), &body);
            with_app(move |app| {
                let (tpl, error) = match &res {
                    Ok(()) if kind == "official" => (app.s.marked_official.to_string(), false),
                    Ok(()) => (app.s.marked_unofficial.to_string(), false),
                    Err(e) => (fill(&app.s.mark_error, &[("msg", &app.err_text(e))]), true),
                };
                let msg = fill(&tpl, &[("channel", &t.channel)]);
                app.toast(msg, error, Toast::None);
            });
        });
    }

    pub fn unhide(&mut self, i: usize) {
        let (Some(api), Some(h)) = (self.api.clone(), self.hidden.get(i).cloned()) else { return };
        let k = if h.kind == HiddenKind::Track { "track" } else { "channel" };
        std::thread::spawn(move || {
            let res = api.delete(&format!("/hidden/{k}/{}", enc(&h.id)));
            with_app(move |app| match res {
                Ok(()) => {
                    app.hidden.retain(|x| !(x.kind == h.kind && x.id == h.id));
                    app.render_settings();
                }
                Err(e) => {
                    let msg = fill(&app.s.hide_error, &[("msg", &app.err_text(&e))]);
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    // ---- downloads

    pub fn load_downloads(&mut self) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let list = api.get::<Vec<Download>>("/downloads").unwrap_or_default();
            with_app(move |app| app.downloads_loaded(list));
        });
    }

    fn downloads_loaded(&mut self, list: Vec<Download>) {
        self.downloads = list;
        let busy = self.downloads.iter().any(|d| matches!(d.status, DownloadStatus::Queued | DownloadStatus::Downloading));
        // Polls only while something is in progress.
        if busy && !self.dl_polling {
            self.dl_polling = true;
            slint::Timer::single_shot(Duration::from_secs(2), || {
                if let Some(app) = crate::APP.with(|a| a.borrow().clone()) {
                    let mut a = app.borrow_mut();
                    a.dl_polling = false;
                    a.load_downloads();
                }
            });
        }
        if let View::List(v) = self.view().clone()
            && v.kind == "Downloads"
        {
            let idx = self.idx;
            if let View::List(v) = &mut self.history[idx] {
                v.tracks = Some(self.downloads.iter().map(|d| d.track.clone()).collect());
            }
        }
        if matches!(self.view(), View::List(_)) {
            self.render_view();
        }
    }

    pub fn download_status(&self, id: &str) -> Option<DownloadStatus> {
        self.downloads.iter().find(|d| d.track.id == id).map(|d| d.status)
    }

    /// Row mark: 0 none, 1 queued/downloading, 2 done, 3 error.
    pub fn dl_mark(&self, id: &str) -> i32 {
        match self.download_status(id) {
            None => 0,
            Some(DownloadStatus::Done) => 2,
            Some(DownloadStatus::Error) => 3,
            Some(_) => 1,
        }
    }

    pub fn download(&mut self, t: Track) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.post::<_, serde_json::Value>(&format!("/downloads/{}", enc(&t.id)), &t);
            with_app(move |app| {
                let msg = match res {
                    Ok(_) => (fill(&app.s.download_queued, &[("title", &t.title)]), false),
                    Err(e) => (fill(&app.s.download_error, &[("msg", &app.err_text(&e))]), true),
                };
                app.toast(msg.0, msg.1, Toast::None);
                app.load_downloads();
            });
        });
    }

    fn remove_download(&mut self, t: Track) {
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.delete(&format!("/downloads/{}", enc(&t.id)));
            with_app(move |app| {
                let msg = match res {
                    Ok(()) => (fill(&app.s.download_removed, &[("title", &t.title)]), false),
                    Err(e) => (fill(&app.s.download_error, &[("msg", &app.err_text(&e))]), true),
                };
                app.toast(msg.0, msg.1, Toast::None);
                app.load_downloads();
            });
        });
    }

    pub fn open_downloads(&mut self) {
        let title = self.s.downloads.to_string();
        let tracks = self.downloads.iter().map(|d| d.track.clone()).collect();
        self.go(View::List(ListV {
            kind: "Downloads",
            title,
            subtitle: String::new(),
            tracks: Some(tracks),
            error: None,
            load: Load::Downloads,
            playlist_id: None,
            key: "downloads".into(),
        }));
        self.load_downloads();
    }

    /// Download status (or size once done) for the Downloads view's extra column.
    pub fn download_extra(&self, id: &str) -> String {
        let Some(d) = self.downloads.iter().find(|d| d.track.id == id) else { return String::new() };
        match d.status {
            DownloadStatus::Done => format_bytes(d.bytes),
            DownloadStatus::Queued => self.s.dl_queued.to_string(),
            DownloadStatus::Downloading => self.s.dl_downloading.to_string(),
            DownloadStatus::Error => self.s.dl_error.to_string(),
        }
    }

    pub fn downloads_size(&self) -> String {
        let total: u64 = self.downloads.iter().filter(|d| d.status == DownloadStatus::Done).map(|d| d.bytes).sum();
        fill(&self.s.downloads_size, &[("size", &format_bytes(total))])
    }

    // ---- playlists: delete, rename, edit details, reorder, export/import

    fn delete_playlist(&mut self, id: i64) {
        let (Some(api), Some((p, _))) = (self.api.clone(), self.playlist(id)) else { return };
        std::thread::spawn(move || {
            let res = api.delete(&format!("/playlists/{id}"));
            with_app(move |app| match res {
                Ok(()) => {
                    if let Some(ps) = app.playlists.as_mut() {
                        ps.retain(|(x, _)| x.id != id);
                    }
                    let msg = fill(&app.s.deleted, &[("name", &p.name)]);
                    app.toast(msg, false, Toast::None);
                    if matches!(app.view(), View::List(v) if v.playlist_id == Some(id)) {
                        app.go(View::Home);
                    } else {
                        app.render_sidebar();
                    }
                }
                Err(e) => {
                    let msg = fill(&app.s.delete_error, &[("msg", &app.err_text(&e))]);
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    pub fn rename_save(&mut self, name: String) {
        let (Some(api), Some(id)) = (self.api.clone(), self.rename_target.take()) else { return };
        let name = name.trim().to_string();
        let Some((p, _)) = self.playlist(id) else { return };
        self.ui().invoke_close_dialogs();
        if name.is_empty() || name == p.name {
            return;
        }
        std::thread::spawn(move || {
            let res = api.put(&format!("/playlists/{id}"), &shared::NewPlaylist { name: name.clone(), description: None });
            with_app(move |app| match res {
                Ok(()) => app.playlist_saved(id),
                Err(e) => {
                    let msg = fill(&app.s.rename_error, &[("msg", &app.err_text(&e))]);
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    /// Reloads the playlists and the open playlist view after a rename, edit or cover change.
    fn playlist_saved(&mut self, id: i64) {
        self.cover_version += 1;
        let Some(api) = self.api.clone() else { return };
        std::thread::spawn(move || {
            let res = api.get::<Vec<Playlist>>("/playlists");
            with_app(move |app| {
                if let (Ok(list), Some(ps)) = (res, app.playlists.as_mut()) {
                    for (p, _) in ps.iter_mut() {
                        if let Some(n) = list.iter().find(|x| x.id == p.id) {
                            *p = n.clone();
                        }
                    }
                }
                let idx = app.idx;
                if let Some((p, _)) = app.playlist(id)
                    && let View::List(v) = &mut app.history[idx]
                    && v.playlist_id == Some(id)
                {
                    v.title = p.name.clone();
                    v.subtitle = p.description.clone().unwrap_or_default();
                }
                app.render_view();
                app.render_sidebar();
            });
        });
    }

    fn open_editor(&mut self, id: i64) {
        let Some((p, tracks)) = self.playlist(id) else { return };
        let ui = self.ui();
        let cover = self.playlist_cover(&p, &tracks, true);
        ui.set_edit_cover(cover);
        ui.set_edit_name(p.name.clone().into());
        ui.set_edit_desc(p.description.clone().unwrap_or_default().into());
        ui.set_edit_error(SharedString::new());
        ui.set_edit_busy(false);
        self.edit = Some(crate::EditState { id, cover: None, remove_cover: false });
        ui.invoke_show_edit();
        crate::pop_in(&ui, crate::AppWindow::set_pop);
    }

    pub fn edit_choose_cover(&mut self) {
        let Some(id) = self.edit.as_ref().map(|e| e.id) else { return };
        win::open_file(self.ui().window(), &[("Images", "*.png;*.jpg;*.jpeg;*.webp")], move |app, path| {
            // The editor may have closed or moved to another playlist while the dialog was open.
            if app.edit.as_ref().is_some_and(|e| e.id == id) {
                app.edit_cover_chosen(&path);
            }
        });
    }

    fn edit_cover_chosen(&mut self, path: &std::path::Path) {
        let ui = self.ui();
        let Ok(bytes) = std::fs::read(path) else { return };
        let mime = match path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref() {
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            _ => "image/jpeg",
        };
        // Same limits as the server and v0.4: 2 MB, PNG/JPEG/WebP.
        let preview = (bytes.len() <= 2 * 1024 * 1024).then(|| crate::thumbs::decode_scaled(&bytes, crate::images::LARGE).ok()).flatten();
        let Some((px, _)) = preview else {
            ui.set_edit_error(self.s.cover_invalid.clone());
            return;
        };
        ui.set_edit_error(SharedString::new());
        ui.set_edit_cover(Cover { a: Image::from_rgba8(px), ..Default::default() });
        if let Some(e) = self.edit.as_mut() {
            e.cover = Some((bytes, mime));
            e.remove_cover = false;
        }
    }

    pub fn edit_remove_cover(&mut self) {
        if let Some(e) = self.edit.as_mut() {
            e.cover = None;
            e.remove_cover = true;
        }
        let name = self.ui().get_edit_name();
        self.ui().set_edit_cover(Cover { initial: name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into(), ..Default::default() });
    }

    pub fn edit_save(&mut self, name: String, desc: String) {
        let (Some(api), Some(edit)) = (self.api.clone(), self.edit.take()) else { return };
        let had_cover = self.playlist(edit.id).is_some_and(|(p, _)| p.has_cover);
        self.ui().set_edit_busy(true);
        let id = edit.id;
        std::thread::spawn(move || {
            let body = shared::NewPlaylist { name: name.trim().to_string(), description: Some(desc.trim().to_string()) };
            let res = api.put(&format!("/playlists/{id}"), &body).and_then(|()| {
                if let Some((bytes, mime)) = &edit.cover {
                    // The cover endpoint takes the raw image bytes, not JSON.
                    api.put_bytes(&format!("/playlists/{id}/cover"), bytes.clone(), mime)
                } else if edit.remove_cover && had_cover {
                    api.delete(&format!("/playlists/{id}/cover"))
                } else {
                    Ok(())
                }
            });
            with_app(move |app| match res {
                Ok(()) => {
                    app.ui().invoke_close_dialogs();
                    app.playlist_saved(id);
                }
                Err(e) => {
                    let ui = app.ui();
                    ui.set_edit_busy(false);
                    ui.set_edit_error(app.err_text(&e).into());
                    app.edit = Some(edit);
                }
            });
        });
    }

    /// Moves a playlist row at once and puts it back if the server refuses.
    pub fn reorder_playlist(&mut self, from: usize, to: usize) {
        let View::List(v) = self.view().clone() else { return };
        let (Some(id), Some(api)) = (v.playlist_id, self.api.clone()) else { return };
        let Some(mut tracks) = v.tracks.clone() else { return };
        if from >= tracks.len() || to >= tracks.len() || from == to {
            return;
        }
        let t = tracks.remove(from);
        tracks.insert(to, t);
        let idx = self.idx;
        if let View::List(v) = &mut self.history[idx] {
            v.tracks = Some(tracks.clone());
        }
        if let Some(entry) = self.playlists.as_mut().and_then(|ps| ps.iter_mut().find(|(p, _)| p.id == id)) {
            entry.1 = tracks;
        }
        self.render_view();
        std::thread::spawn(move || {
            let res = api.put(&format!("/playlists/{id}/tracks/order"), &shared::MoveTrack { from, to });
            if let Err(e) = res {
                with_app(move |app| {
                    let msg = fill(&app.s.reorder_error, &[("msg", &app.err_text(&e))]);
                    app.toast(msg, true, Toast::None);
                    app.refresh_playlist(id);
                });
            }
        });
    }

    fn export_playlist(&mut self, id: i64) {
        let Some((p, tracks)) = self.playlist(id) else { return };
        let safe: String = p.name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
        win::save_file(self.ui().window(), &format!("{safe}.ambatune.json"), &[("Ambatune playlist", "*.json")], move |app, path| {
            let file = PlaylistFile { format: FORMAT.into(), version: 1, name: p.name, description: p.description, tracks };
            if let Err(e) = serde_json::to_string_pretty(&file).map_err(|e| e.to_string()).and_then(|j| std::fs::write(path, j).map_err(|e| e.to_string())) {
                let msg = fill(&app.s.import_failed, &[("msg", &e)]);
                app.toast(msg, true, Toast::None);
            }
        });
    }

    /// An Ambatune playlist file becomes a new playlist with the same name, description and songs.
    fn import_playlist_file(&mut self) {
        let library = crate::api::generation();
        win::open_file(self.ui().window(), &[("Ambatune playlist", "*.json")], move |app, path| {
            if crate::api::generation() == library {
                app.import_playlist_from(path);
            }
        });
    }

    fn import_playlist_from(&mut self, path: std::path::PathBuf) {
        let Some(api) = self.api.clone() else { return };
        let invalid = self.s.playlist_file_invalid.to_string();
        std::thread::spawn(move || {
            let res = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| parse_playlist_file(&text).ok_or(invalid)).and_then(|f| {
                let p: Playlist = api.post("/playlists", &shared::NewPlaylist { name: f.name.clone(), description: None })?;
                if let Some(d) = &f.description {
                    api.put(&format!("/playlists/{}", p.id), &shared::NewPlaylist { name: f.name.clone(), description: Some(d.clone()) })?;
                }
                if !f.tracks.is_empty() {
                    api.post::<_, serde_json::Value>(&format!("/playlists/{}/tracks/bulk", p.id), &f.tracks)?;
                }
                Ok((p, f.tracks.len()))
            });
            with_app(move |app| match res {
                Ok((p, n)) => {
                    let msg = app.text.playlist_file_imported(&p.name, n);
                    app.toast(msg, false, Toast::OpenPlaylist(p.id));
                    app.load_playlists();
                }
                Err(e) => {
                    let msg = fill(&app.s.import_failed, &[("msg", &app.err_text(&e))]);
                    app.toast(msg, true, Toast::None);
                }
            });
        });
    }

    // ---- import dialog (/imports jobs)

    pub fn open_import(&mut self) {
        let ui = self.ui();
        if self.import_job.is_none() {
            ui.set_import_tab(0);
            ui.set_import_url(SharedString::new());
            ui.set_import_lines(SharedString::new());
            ui.set_import_name(SharedString::new());
            ui.set_import_detected(SharedString::new());
            ui.set_import_file(SharedString::new());
            ui.set_import_error(SharedString::new());
            ui.set_import_running(false);
            ui.set_import_finished(false);
            ui.set_import_unmatched(SharedString::new());
            ui.set_import_note(SharedString::new());
            self.import_text.clear();
        }
        ui.invoke_show_import();
        crate::pop_in(&ui, crate::AppWindow::set_pop);
    }

    pub fn import_url_edited(&mut self, url: &str) {
        let text = if url.trim().is_empty() {
            String::new()
        } else {
            match service_of(url) {
                Some(s) if !s.is_empty() => fill(&self.s.import_detected, &[("service", s)]),
                _ => self.s.import_unknown_link.to_string(),
            }
        };
        self.ui().set_import_detected(text.into());
    }

    pub fn import_choose_file(&mut self) {
        win::open_file(self.ui().window(), &[("CSV / text", "*.csv;*.txt")], |app, path| {
            let ui = app.ui();
            if let Ok(text) = std::fs::read_to_string(&path) {
                app.import_text = text;
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                ui.set_import_file(name.clone().into());
                if ui.get_import_name().is_empty() {
                    let stem = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    ui.set_import_name(stem.into());
                }
            }
        });
    }

    pub fn import_start(&mut self) {
        let Some(api) = self.api.clone() else { return };
        let ui = self.ui();
        ui.set_import_error(SharedString::new());
        let body = if ui.get_import_tab() == 0 {
            NewImport { url: Some(ui.get_import_url().trim().to_string()).filter(|u| !u.is_empty()), ..Default::default() }
        } else {
            let lines = ui.get_import_lines().trim().to_string();
            NewImport {
                text: Some(if lines.is_empty() { self.import_text.clone() } else { lines }).filter(|t| !t.trim().is_empty()),
                name: Some(ui.get_import_name().trim().to_string()).filter(|n| !n.is_empty()),
                ..Default::default()
            }
        };
        if body.url.is_none() && body.text.is_none() {
            let msg = if ui.get_import_tab() == 0 { self.s.import_need_link.clone() } else { self.s.import_need_text.clone() };
            ui.set_import_error(msg);
            return;
        }
        let use_text = self.s.import_use_text.to_string();
        std::thread::spawn(move || {
            let res = api.post::<_, shared::ImportStarted>("/imports", &body);
            with_app(move |app| match res {
                Ok(started) => {
                    app.import_job = Some(started.job_id);
                    let ui = app.ui();
                    ui.set_import_running(true);
                    ui.set_import_progress(-1.0);
                    ui.set_import_status(app.s.import_reading.clone());
                    crate::kick_pump(1000);
                    app.poll_import();
                }
                // 422: the link was understood but can't be read; text or a CSV export still works.
                Err(e) => {
                    let msg = app.err_text(&e);
                    let msg = if body.url.is_some() { format!("{msg} {use_text}") } else { msg };
                    app.ui().set_import_error(msg.into());
                }
            });
        });
    }

    fn poll_import(&mut self) {
        let (Some(api), Some(job)) = (self.api.clone(), self.import_job.clone()) else { return };
        slint::Timer::single_shot(Duration::from_secs(1), move || {
            std::thread::spawn(move || {
                let res = api.get::<ImportJob>(&format!("/imports/{}", enc(&job)));
                with_app(move |app| app.import_progress(job, res));
            });
        });
    }

    fn import_progress(&mut self, job: String, res: Result<ImportJob, String>) {
        if self.import_job.as_deref() != Some(&job) {
            return;
        }
        let ui = self.ui();
        match res {
            Err(e) => {
                self.import_job = None;
                ui.set_import_running(false);
                ui.set_import_error(self.err_text(&e).into());
            }
            Ok(j) if j.status == ImportStatus::Error => {
                self.import_job = None;
                ui.set_import_running(false);
                ui.set_import_error(j.error.unwrap_or_else(|| self.s.import_failed_generic.to_string()).into());
            }
            Ok(j) if j.status == ImportStatus::Done => {
                self.import_job = None;
                ui.set_import_running(false);
                ui.set_import_finished(true);
                ui.set_import_progress(1.0);
                let name = j.playlist.as_ref().map(|p| p.name.clone()).unwrap_or_default();
                let done = fill(&self.s.import_done, &[("name", &name), ("matched", &j.matched.to_string()), ("total", &j.total.to_string())]);
                ui.set_import_status(done.clone().into());
                ui.set_import_note(if j.truncated { fill(&self.s.import_truncated, &[("n", &j.total.to_string())]).into() } else { SharedString::new() });
                let unmatched: Vec<String> = j.unmatched.iter().map(|u| if u.artist.is_empty() { u.title.clone() } else { format!("{} - {}", u.artist, u.title) }).collect();
                ui.set_import_unmatched_title(self.text.import_unmatched(unmatched.len()).into());
                ui.set_import_unmatched(unmatched.join("\n").into());
                self.load_playlists();
                if let Some(p) = j.playlist {
                    self.toast(done, false, Toast::OpenPlaylist(p.id));
                }
            }
            Ok(j) => {
                let status = if j.status == ImportStatus::Parsing || j.total == 0 {
                    self.s.import_reading.to_string()
                } else {
                    let n = j.matched as usize + j.unmatched.len();
                    fill(&self.s.import_matching, &[("done", &n.to_string()), ("total", &j.total.to_string())])
                };
                ui.set_import_status(status.into());
                ui.set_import_progress(if j.total == 0 { -1.0 } else { (j.matched as f32 + j.unmatched.len() as f32) / j.total as f32 });
                self.poll_import();
            }
        }
    }

    pub fn import_cancel(&mut self) {
        let (Some(api), Some(job)) = (self.api.clone(), self.import_job.take()) else { return };
        std::thread::spawn(move || {
            api.delete(&format!("/imports/{}", enc(&job))).ok();
        });
    }

    pub fn import_copy(&mut self) {
        let text = self.ui().get_import_unmatched().to_string();
        let msg = self.s.copied.to_string();
        self.copy(&text, msg);
    }
}

pub fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb < 10.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{mb:.0} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str) -> Track {
        Track { id: id.into(), title: "T".into(), channel: "C".into(), channel_id: "c".into(), duration: 60 }
    }

    #[test]
    fn playlist_file_round_trip_and_rejects() {
        let f = PlaylistFile { format: FORMAT.into(), version: 1, name: "Mine".into(), description: None, tracks: vec![t("abcdefghijk")] };
        let text = serde_json::to_string(&f).unwrap();
        assert_eq!(parse_playlist_file(&text).unwrap().name, "Mine");
        assert!(parse_playlist_file("{}").is_none());
        let bad = text.replace("abcdefghijk", "short");
        assert!(parse_playlist_file(&bad).is_none());
    }

    #[test]
    fn detects_services() {
        assert_eq!(service_of("https://open.spotify.com/playlist/x"), Some("Spotify"));
        assert_eq!(service_of("https://music.youtube.com/playlist?list=x"), Some("YouTube Music"));
        assert_eq!(service_of("https://example.com/x"), Some(""));
        assert_eq!(service_of("Artist - Title"), None);
        assert_eq!(format_bytes(3_092_095), "2.9 MB");
        assert!(playlist_as_text("P", &[t("abcdefghijk")]).ends_with("watch?v=abcdefghijk"));
    }
}
