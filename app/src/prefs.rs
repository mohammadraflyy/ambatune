//! The Settings page: building its model, applying every choice at once, per-section reset, the
//! background layer and the Sound Enhancer (settings.js, appearance.js and audiofx.js in v0.4).

use std::time::Duration;

use slint::{ComponentHandle, Image, SharedPixelBuffer};

use crate::settings::{FxPrefs, Look};
use crate::{App, Confirm, GenreChip, HiddenRow, HomeSec, Prefs, Theme, color, fill, i18n, vm, win};

fn idx(options: &[&str], v: &str) -> i32 {
    options.iter().position(|o| *o == v).unwrap_or(0) as i32
}

const PANEL: [(&str, [f64; 3]); 3] = [("dark", [18.0; 3]), ("black", [0.0; 3]), ("light", [255.0; 3])];

/// Highest transparency that keeps muted text at 4.5:1 whatever image sits behind the panel.
pub fn safe_panel_opacity(theme: &str, wanted: i32, dim: i32) -> i32 {
    let panel = PANEL.iter().find(|p| p.0 == theme).map_or([18.0; 3], |p| p.1);
    let muted = if theme == "light" { [89.0; 3] } else { [179.0; 3] };
    let worst = if theme == "light" { [0.0; 3] } else { [255.0; 3] };
    let behind = color::mix(worst, panel, dim as f64 / 100.0);
    (wanted.clamp(0, 100)..=100).find(|&o| color::contrast(muted, color::mix(behind, panel, o as f64 / 100.0)) >= 4.5).unwrap_or(100)
}

impl App {
    /// Applies the whole look: theme, accent, density, radius, font, scale, layout and the background.
    pub fn apply_look(&mut self) {
        self.apply_theme();
        let ui = self.ui();
        let th = ui.global::<Theme>();
        let l = self.settings.look.clone();
        th.set_radius(match l.radius.as_str() {
            "sharp" => 2.0,
            "round" => 16.0,
            _ => 8.0,
        });
        let (pad, row, nav) = match l.density.as_str() {
            "compact" => (16.0, 44.0, 36.0),
            "spacious" => (32.0, 64.0, 52.0),
            _ => (24.0, 56.0, 44.0),
        };
        th.set_view_pad(pad);
        th.set_row_h(row);
        th.set_nav_h(nav);
        th.set_card_min(match l.card_size.as_str() {
            "small" => 140.0,
            "large" => 210.0,
            _ => 168.0,
        });
        th.set_side(l.sidebar_width.clamp(220, 480) as f32);
        th.set_compact_bar(l.bar_style == "compact");
        th.set_show_quality(l.show_quality);
        th.set_show_lyrics_btn(l.show_lyrics_btn);
        th.set_font_family(if l.font == "system" { "Segoe UI".into() } else { "Inter Variable".into() });
        let reduce = match self.settings.motion.as_str() {
            "off" => true,
            "on" => false,
            _ => win::animations_off(),
        };
        th.set_reduce_motion(reduce);
        ui.set_side_right(l.sidebar_side == "right");
        // Sections added in later versions join an order saved before them (or synced from one).
        for d in Look::default().home_sections {
            if !self.settings.look.home_sections.iter().any(|x| x.0 == d.0) {
                self.settings.look.home_sections.push(d);
            }
        }
        let l = &self.settings.look;
        let order: Vec<i32> = l
            .home_sections
            .iter()
            .filter(|(_, on)| *on)
            .filter_map(|(id, _)| ["recent", "daily", "mixes", "playlists", "genres"].iter().position(|x| x == id).map(|p| p as i32))
            .collect();
        ui.set_home_order(vm(order));
        self.apply_scale();
        self.apply_background();
        self.render_sidebar();
        crate::kick_pump(400);
    }

    /// Text size (90-125 %) scales the whole UI like v0.4's zoom, on top of the monitor's own scale.
    /// The monitor scale is read from winit each time: Slint's own factor is 1.0 until the window is
    /// shown and already includes our zoom afterwards, so caching it shrank the UI on a theme change.
    fn apply_scale(&mut self) {
        use slint::winit_030::WinitWindowAccessor;
        let ui = self.ui();
        let Some(base) = ui.window().with_winit_window(|w| w.scale_factor() as f32) else {
            return;
        };
        let want = base * self.settings.look.ui_scale.clamp(90, 125) as f32 / 100.0;
        if (ui.window().scale_factor() - want).abs() > 0.001 {
            ui.window().dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: want });
        }
    }

    pub fn apply_background(&mut self) {
        let ui = self.ui();
        let th = ui.global::<Theme>();
        let l = self.settings.look.clone();
        let kind = idx(&["none", "solid", "gradient", "image", "cover"], &l.bg_type);
        let on = kind > 0;
        th.set_has_backdrop(on);
        let opacity = if on { safe_panel_opacity(&self.settings.theme, l.panel_opacity, l.bg_dim) } else { 100 };
        self.contrast_clamped = on && opacity > l.panel_opacity;
        th.set_panel_opacity(opacity as f32 / 100.0);
        th.set_bg_c1(color::to_slint(color::parse_hex(&l.bg_c1).unwrap_or([29.0, 53.0, 87.0])));
        th.set_bg_c2(color::to_slint(color::parse_hex(&l.bg_c2).unwrap_or([11.0; 3])));
        ui.set_bg_type(kind);
        ui.set_bg_angle(l.bg_angle as f32);
        ui.set_bg_dim(l.bg_dim as f32 / 100.0);
        if kind < 3 || !self.visible {
            ui.set_bg_image(Image::default());
            return;
        }
        // Image: the saved copy; cover: the current song's thumbnail. Blur is baked once, off the UI thread.
        let blur = l.bg_blur.max(0) as f32;
        // An image picked before backgrounds synced: name it now so it reaches the other devices.
        if kind == 3 && l.bg_image.is_empty()
            && let Ok(b) = std::fs::read(self.bg_path())
        {
            self.settings.look.bg_image = crate::sync::hash(&b);
            self.save_settings();
        }
        let source = if kind == 3 {
            Some(self.bg_path())
        } else {
            self.q.current().map(|t| crate::thumb_dir().join(crate::thumbs::cache_name(&crate::images::yt(&t.id))))
        };
        let Some(path) = source else { return };
        let cover = kind == 4;
        self.bg_epoch += 1;
        let epoch = self.bg_epoch;
        std::thread::spawn(move || {
            let pixels = bake(&path, blur, cover);
            crate::with_app(move |app| {
                if app.bg_epoch == epoch {
                    app.ui().set_bg_image(pixels.map(Image::from_rgb8).unwrap_or_default());
                }
            });
        });
    }

    pub fn bg_path(&self) -> std::path::PathBuf {
        self.profile_dir().join("background.jpg")
    }

    /// Settings > Appearance > Choose image: keeps a copy at most 1920 px wide next to settings.json.
    pub fn pick_bg_image(&mut self) {
        let library = crate::api::generation();
        win::open_file(self.ui().window(), &[("Images", "*.png;*.jpg;*.jpeg;*.webp")], move |app, path| {
            if crate::api::generation() == library {
                app.keep_bg_image(path);
            }
        });
    }

    fn keep_bg_image(&mut self, path: std::path::PathBuf) {
        let dest = self.bg_path();
        std::thread::spawn(move || {
            let res = image::open(&path).map_err(|e| e.to_string()).and_then(|img| {
                let img = if img.width() > 1920 { img.resize(1920, 1920, image::imageops::FilterType::Triangle) } else { img };
                img.to_rgb8().save(&dest).map_err(|e| e.to_string())?;
                std::fs::read(&dest).map(|b| crate::sync::hash(&b)).map_err(|e| e.to_string())
            });
            crate::with_app(move |app| match res {
                Ok(h) => {
                    app.settings.look.bg_type = "image".into();
                    app.settings.look.bg_image = h;
                    app.save_settings();
                    app.apply_background();
                    app.render_settings();
                }
                Err(e) => {
                    let msg = fill(&app.s.bg_image_error, &[("msg", &e)]);
                    app.toast(msg, true, crate::Toast::None);
                }
            });
        });
    }

    pub fn apply_fx(&mut self) {
        if let Some(e) = &self.engine {
            e.set_fx(self.settings.fx.resolve());
        }
        self.ui().set_fx_on(self.settings.fx.active());
    }

    /// The player-bar button switches between Off and the last preset used (Clarity the first time).
    pub fn toggle_fx(&mut self) {
        let fx = &mut self.settings.fx;
        if fx.active() {
            if fx.preset != "off" {
                fx.last_preset = Some(fx.preset.clone());
            }
            fx.preset = "off".into();
            fx.spatial = false;
            fx.bass = false;
            fx.normalize = false;
            fx.crossfeed = false;
        } else {
            fx.preset = fx.last_preset.clone().unwrap_or_else(|| "clarity".into());
        }
        self.save_settings();
        self.apply_fx();
        self.render_settings();
    }

    pub fn render_settings(&mut self) {
        let ui = self.ui();
        let s = self.settings.clone();
        let l = &s.look;
        let c = &self.s;
        let discord = if s.discord == "off" {
            c.discord_off.to_string()
        } else {
            let state = self.discord_state.lock().map(|x| x.clone()).unwrap_or_default();
            let shown = match state.as_str() {
                "connected" => c.discord_connected.to_string(),
                "" | "waiting" => c.discord_waiting.to_string(),
                other => other.to_string(),
            };
            fill(&c.discord_status, &[("state", &shown)])
        };
        let accent_adjusted = s.accent == "custom"
            && color::parse_hex(&s.accent_custom).is_some_and(|h| color::contrast(h, [18.0; 3]).min(color::contrast(h, [255.0; 3])) < 3.0);
        ui.set_prefs(Prefs {
            theme: idx(&["dark", "black", "light"], &s.theme),
            accent: s.accent.clone().into(),
            custom_hex: s.accent_custom.clone().into(),
            accent_adjusted,
            bg_type: idx(&["none", "solid", "gradient", "image", "cover"], &l.bg_type),
            bg_c1: l.bg_c1.clone().into(),
            bg_c2: l.bg_c2.clone().into(),
            bg_angle: l.bg_angle,
            bg_blur: l.bg_blur,
            bg_dim: l.bg_dim,
            panel_opacity: l.panel_opacity,
            contrast_clamped: self.contrast_clamped,
            radius: idx(&["sharp", "normal", "round"], &l.radius),
            ui_scale: l.ui_scale,
            font: idx(&["inter", "system"], &l.font),
            density: idx(&["compact", "comfortable", "spacious"], &l.density),
            motion: idx(&["system", "on", "off"], &s.motion),
            system_reduced: win::animations_off(),
            side: idx(&["left", "right"], &l.sidebar_side),
            side_width: l.sidebar_width,
            bar: idx(&["standard", "compact"], &l.bar_style),
            right_panel: idx(&["closed", "queue", "recent"], &l.right_panel),
            card_size: idx(&["small", "medium", "large"], &l.card_size),
            show_quality: l.show_quality,
            show_lyrics: l.show_lyrics_btn,
            quality: idx(&["high", "saver"], &s.quality),
            crossfade: s.crossfade.round() as i32,
            autoplay: s.autoplay != "off",
            resume: s.resume != "off",
            fx_preset: idx(&["off", "clarity", "bass", "vocal", "spatial", "night", "custom"], &s.fx.preset),
            fx_eq: vm(s.fx.eq.to_vec()),
            spatial: s.fx.spatial,
            spatial_amount: s.fx.spatial_amount,
            bass: s.fx.bass,
            bass_db: s.fx.bass_db,
            normalize: s.fx.normalize,
            crossfeed: s.fx.crossfeed,
            auto_download: s.auto_download == "on",
            close_to_tray: s.close_to_tray != "0",
            discord: s.discord != "off",
            discord_status: discord.into(),
            lang: if self.text.lang == i18n::Lang::Id { 1 } else { 0 },
            server: self.api.as_ref().map(|a| a.base.clone()).unwrap_or_default().into(),
            server_error: self.server_error.clone().into(),
            version: fill(&c.about_version, &[("version", env!("CARGO_PKG_VERSION"))]).into(),
            update_status: self.update_status.clone().into(),
            update_ready: self.update.is_some(),
            updates_enabled: self.updates_enabled(),
            genres: if s.genres.is_empty() { c.genres_none.clone() } else { genre_names(&s.genres).into() },
        });
        let labels = [
            ("recent", &c.recently_played),
            ("daily", &c.daily_mixes),
            ("mixes", &c.made_for_you),
            ("playlists", &c.recommended_playlists),
            ("genres", &c.your_genres),
        ];
        let secs: Vec<HomeSec> = l
            .home_sections
            .iter()
            .map(|(id, on)| HomeSec {
                id: id.clone().into(),
                label: labels.iter().find(|x| x.0 == id).map(|x| x.1.clone()).unwrap_or_default(),
                shown: *on,
            })
            .collect();
        ui.set_home_sections(vm(secs));
        let hidden: Vec<HiddenRow> = self
            .hidden
            .iter()
            .map(|h| HiddenRow {
                label: if h.kind == shared::HiddenKind::Channel {
                    fill(&c.hidden_channel_label, &[("label", &h.label)]).into()
                } else {
                    h.label.clone().into()
                },
            })
            .collect();
        ui.set_hidden_rows(vm(hidden));
        self.render_account();
    }

    /// One changed control on the Settings page; every change applies and saves at once.
    pub fn pref(&mut self, key: &str, value: &str) {
        let num = || value.parse::<f64>().unwrap_or(0.0).round() as i32;
        let on = value == "on";
        let mut look_changed = true;
        match key {
            "theme" => self.settings.theme = value.into(),
            "accent" => self.settings.accent = value.into(),
            "accentCustom" => {
                let hex = value.trim().to_lowercase();
                let hex = if hex.starts_with('#') { hex } else { format!("#{hex}") };
                if color::parse_hex(&hex).is_none() {
                    return;
                }
                self.settings.accent_custom = hex;
                self.settings.accent = "custom".into();
            }
            "bgType" => self.settings.look.bg_type = value.into(),
            "bgC1" | "bgC2" => {
                let hex = value.trim().to_lowercase();
                let hex = if hex.starts_with('#') { hex } else { format!("#{hex}") };
                if color::parse_hex(&hex).is_none() {
                    return;
                }
                if key == "bgC1" { self.settings.look.bg_c1 = hex } else { self.settings.look.bg_c2 = hex }
            }
            "bgAngle" => self.settings.look.bg_angle = num(),
            "bgBlur" => self.settings.look.bg_blur = num(),
            "bgDim" => self.settings.look.bg_dim = num(),
            "panelOpacity" => self.settings.look.panel_opacity = num(),
            "radius" => self.settings.look.radius = value.into(),
            "uiScale" => self.settings.look.ui_scale = num(),
            "font" => self.settings.look.font = value.into(),
            "density" => self.settings.look.density = value.into(),
            "motion" => self.settings.motion = value.into(),
            "sidebarSide" => self.settings.look.sidebar_side = value.into(),
            "sidebarWidth" => self.settings.look.sidebar_width = num().clamp(220, 480),
            "barStyle" => self.settings.look.bar_style = value.into(),
            "rightPanel" => self.settings.look.right_panel = value.into(),
            "cardSize" => self.settings.look.card_size = value.into(),
            "showQuality" => self.settings.look.show_quality = on,
            "showLyricsBtn" => self.settings.look.show_lyrics_btn = on,
            _ if key.starts_with("homeSection:") => {
                let id = &key["homeSection:".len()..];
                if let Some(x) = self.settings.look.home_sections.iter_mut().find(|x| x.0 == id) {
                    x.1 = on;
                }
            }
            _ => {
                look_changed = false;
                match key {
                    "quality" => self.settings.quality = value.into(),
                    "crossfade" => {
                        self.settings.crossfade = num().clamp(0, 12) as f32;
                        if let Some(e) = &self.engine {
                            e.set_crossfade(self.settings.crossfade);
                        }
                    }
                    "autoplay" => self.settings.autoplay = value.into(),
                    "resume" => self.settings.resume = value.into(),
                    "fxPreset" => self.settings.fx.preset = value.into(),
                    "fxSpatial" => self.settings.fx.spatial = on,
                    "fxSpatialAmount" => self.settings.fx.spatial_amount = num().clamp(0, 100),
                    "fxBass" => self.settings.fx.bass = on,
                    "fxBassDb" => self.settings.fx.bass_db = num().clamp(0, 9),
                    "fxNormalize" => self.settings.fx.normalize = on,
                    "fxCrossfeed" => self.settings.fx.crossfeed = on,
                    _ if key.starts_with("fxEq:") => {
                        if let Ok(i) = key["fxEq:".len()..].parse::<usize>()
                            && i < 6
                        {
                            self.settings.fx.eq[i] = num().clamp(-12, 12);
                        }
                    }
                    "autoDownload" => self.settings.auto_download = value.into(),
                    "closeToTray" => self.settings.close_to_tray = if on { "1".into() } else { "0".into() },
                    "discord" => {
                        self.settings.discord = value.into();
                        self.sync_os();
                    }
                    "lang" => {
                        self.settings.lang = Some(value.into());
                        self.save_settings();
                        self.apply_lang();
                        self.render_settings();
                        return;
                    }
                    "server" => {
                        self.set_server(value);
                        return;
                    }
                    "updates" => self.settings.updates = on,
                    _ => return,
                }
                if key.starts_with("fx") {
                    self.apply_fx();
                }
            }
        }
        self.save_settings();
        if look_changed {
            self.apply_look();
            self.render_view();
        }
        self.render_settings();
    }

    /// The app's CSP-equivalent rule from v0.4: only local http addresses.
    fn set_server(&mut self, value: &str) {
        let v = value.trim().trim_end_matches('/');
        let ok = v.strip_prefix("http://").is_some_and(|rest| {
            let host = rest.split(':').next().unwrap_or("");
            host == "localhost" || host == "127.0.0.1"
        });
        if !ok {
            self.server_error = self.s.server_error.to_string();
            self.render_settings();
            return;
        }
        self.server_error.clear();
        let bundled = self.bundled_server.clone();
        self.settings.server = if Some(v.to_string()) == bundled { None } else { Some(v.to_string()) };
        self.save_settings();
        self.api = Some(crate::api::Api::new(v.to_string()));
        self.reload_server_data();
        self.render_settings();
    }

    pub fn reload_server_data(&mut self) {
        self.home = None;
        self.playlists = None;
        self.load_home();
        self.load_playlists();
        self.load_likes();
        self.load_hidden();
        self.load_downloads();
    }

    /// Opens the genre picker with the saved choice as its draft.
    pub fn open_genres(&mut self) {
        self.genre_draft = self.settings.genres.clone();
        self.render_genre_chips();
        let ui = self.ui();
        ui.invoke_show_genres();
        crate::pop_in(&ui, crate::AppWindow::set_pop);
    }

    fn render_genre_chips(&self) {
        let chips: Vec<GenreChip> = shared::GENRES
            .iter()
            .map(|(key, name, _)| GenreChip { name: (*name).into(), on: self.genre_draft.iter().any(|g| g == key) })
            .collect();
        let ui = self.ui();
        ui.set_genre_count(self.genre_draft.len() as i32);
        ui.set_genre_chips(vm(chips));
    }

    pub fn toggle_genre(&mut self, i: usize) {
        let Some((key, ..)) = shared::GENRES.get(i) else { return };
        if let Some(at) = self.genre_draft.iter().position(|g| g == key) {
            self.genre_draft.remove(at);
        } else if self.genre_draft.len() < shared::MAX_GENRES {
            self.genre_draft.push((*key).to_string());
        }
        self.render_genre_chips();
    }

    pub fn save_genres(&mut self) {
        // Kept in GENRES order, so Home lists them the same way on every device.
        self.settings.genres = shared::GENRES
            .iter()
            .filter(|(key, ..)| self.genre_draft.iter().any(|g| g == key))
            .map(|(key, ..)| (*key).to_string())
            .collect();
        self.close_genres();
        self.render_settings();
        self.load_home();
    }

    /// Closing the picker, saved or not, counts as having offered it.
    pub fn close_genres(&mut self) {
        self.settings.genres_asked = true;
        self.save_settings();
        self.ui().invoke_close_genres();
    }

    pub fn move_home(&mut self, from: usize, to: usize) {
        let secs = &mut self.settings.look.home_sections;
        if from < secs.len() && to < secs.len() {
            secs.swap(from, to);
            self.save_settings();
            self.apply_look();
            self.render_settings();
        }
    }

    pub fn ask_reset(&mut self, section: Option<String>) {
        let c = self.s.clone();
        let text = match &section {
            Some(name) => {
                let title = match name.as_str() {
                    "appearance" => c.appearance.clone(),
                    "layout" => c.layout_section.clone(),
                    "playback" => c.playback.clone(),
                    "sound" => c.sound_enhancer.clone(),
                    "library" => c.library_section.clone(),
                    "window" => c.window_section.clone(),
                    "discord" => "Discord".into(),
                    "language" => c.language_section.clone(),
                    _ => c.about.clone(),
                };
                fill(&c.reset_section_confirm, &[("section", &title)])
            }
            None => c.reset_all_confirm.to_string(),
        };
        self.confirm_dialog(&c.reset_title, &text, &c.reset, true, match section {
            Some(s) => Confirm::Reset(s),
            None => Confirm::ResetAll,
        });
    }

    pub fn reset_section(&mut self, name: &str) {
        let d = crate::settings::Settings::default();
        let dl = Look::default();
        let l = &mut self.settings.look;
        match name {
            "appearance" => {
                self.settings.theme = d.theme;
                self.settings.accent = d.accent;
                self.settings.accent_custom = d.accent_custom;
                self.settings.motion = d.motion;
                l.bg_type = dl.bg_type;
                l.bg_c1 = dl.bg_c1;
                l.bg_c2 = dl.bg_c2;
                l.bg_angle = dl.bg_angle;
                l.bg_dim = dl.bg_dim;
                l.bg_blur = dl.bg_blur;
                l.panel_opacity = dl.panel_opacity;
                l.radius = dl.radius;
                l.ui_scale = dl.ui_scale;
                l.font = dl.font;
                l.density = dl.density;
                l.bg_image = dl.bg_image;
                std::fs::remove_file(self.bg_path()).ok();
            }
            "layout" => {
                self.settings.sidebar = d.sidebar;
                l.sidebar_side = dl.sidebar_side;
                l.sidebar_width = dl.sidebar_width;
                l.bar_style = dl.bar_style;
                l.right_panel = dl.right_panel;
                l.home_sections = dl.home_sections;
                l.card_size = dl.card_size;
                l.show_quality = dl.show_quality;
                l.show_lyrics_btn = dl.show_lyrics_btn;
            }
            "playback" => {
                self.settings.crossfade = d.crossfade;
                self.settings.autoplay = d.autoplay;
                self.settings.resume = d.resume;
                self.settings.quality = d.quality;
                if let Some(e) = &self.engine {
                    e.set_crossfade(0.0);
                }
            }
            "sound" => self.settings.fx = FxPrefs::default(),
            "library" => self.settings.auto_download = d.auto_download,
            "window" => self.settings.close_to_tray = d.close_to_tray,
            "discord" => self.settings.discord = d.discord,
            "language" => self.settings.lang = None,
            "about" => {
                self.settings.server = None;
                self.server_error.clear();
                if let Some(b) = self.bundled_server.clone() {
                    self.api = Some(crate::api::Api::new(b));
                    self.reload_server_data();
                }
            }
            _ => {}
        }
        self.save_settings();
        self.apply_lang();
        self.apply_look();
        self.apply_fx();
        self.render_sidebar();
        self.render_settings();
    }

    pub fn reset_all(&mut self) {
        for name in ["appearance", "layout", "playback", "sound", "library", "window", "discord", "language", "about"] {
            self.reset_section(name);
        }
        let msg = self.s.reset_done.to_string();
        self.toast(msg, false, crate::Toast::None);
    }

    pub fn updates_enabled(&self) -> bool {
        self.settings.updates
    }

    /// `silent` checks (10 s after launch, then every 6 h) only speak up when an update exists.
    pub fn check_updates(&mut self, silent: bool) {
        if !silent {
            self.update_status = self.s.updates_checking.to_string();
            self.render_settings();
        }
        let url = self.settings.update_url.clone().unwrap_or_else(|| crate::updater::DEFAULT_URL.into());
        std::thread::spawn(move || {
            let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).build().expect("HTTP client");
            let res = crate::updater::check(&client, &url, env!("CARGO_PKG_VERSION"));
            crate::with_app(move |app| {
                match res {
                    Ok(Some(u)) => {
                        app.update_status = fill(&app.s.updates_available, &[("version", &u.version)]);
                        let fresh = app.update.as_ref().is_none_or(|old| old.version != u.version);
                        app.update = Some(u);
                        if fresh {
                            let msg = app.update_status.clone();
                            app.toast(msg, false, crate::Toast::Update);
                        }
                    }
                    Ok(None) if !silent => app.update_status = app.s.updates_latest.to_string(),
                    Err(e) if !silent => app.update_status = fill(&app.s.updates_check_failed, &[("msg", &e)]),
                    _ => {}
                }
                app.render_settings();
            });
        });
    }

    pub fn open_update(&mut self) {
        let Some(u) = self.update.clone() else { return };
        let ui = self.ui();
        ui.set_update_title(fill(&self.s.update_title, &[("version", &u.version)]).into());
        ui.set_update_notes(u.notes.clone().into());
        ui.set_update_progress(-1.0);
        ui.set_update_status(slint::SharedString::new());
        ui.set_update_busy(false);
        ui.invoke_show_update();
        crate::pop_in(&ui, crate::AppWindow::set_pop);
    }

    pub fn install_update(&mut self) {
        let Some(update) = self.update.clone() else { return };
        let ui = self.ui();
        if !crate::updater::can_install() {
            if let Err(e) = win::open_url(crate::updater::RELEASES_URL) {
                ui.set_update_status(fill(&self.s.updates_failed, &[("msg", &e)]).into());
            }
            return;
        }
        ui.set_update_busy(true);
        ui.set_update_progress(0.0);
        ui.set_update_status(self.s.updates_downloading.clone());
        std::thread::spawn(move || {
            let client = reqwest::blocking::Client::new();
            let res = crate::updater::download(&client, &update, |done, total| {
                if let Some(t) = total.filter(|t| *t > 0) {
                    let p = done as f32 / t as f32;
                    crate::with_app(move |app| app.ui().set_update_progress(p));
                }
            });
            crate::with_app(move |app| match res {
                Ok(path) => {
                    app.ui().set_update_status(app.s.updates_installing.clone());
                    app.flush_listen();
                    app.save_session();
                    match crate::updater::run_installer(&path) {
                        Ok(()) => {
                            slint::quit_event_loop().ok();
                        }
                        Err(e) => {
                            let ui = app.ui();
                            ui.set_update_busy(false);
                            ui.set_update_status(fill(&app.s.updates_failed, &[("msg", &e)]).into());
                        }
                    }
                }
                Err(e) => {
                    let msg = if e.contains("ignature") { app.s.updates_bad_signature.to_string() } else { fill(&app.s.updates_failed, &[("msg", &e)]) };
                    let ui = app.ui();
                    ui.set_update_busy(false);
                    ui.set_update_progress(-1.0);
                    ui.set_update_status(msg.into());
                }
            });
        });
    }

    /// Opens a prefilled GitHub issue with the versions that matter for a bug report.
    pub fn feedback(&mut self) {
        let api = self.api.clone();
        std::thread::spawn(move || {
            let health = api.as_ref().and_then(|a| a.get::<shared::Health>("/health").ok());
            let server = health.as_ref().map_or("?".to_string(), |h| format!("{} (yt-dlp {})", h.version, h.ytdlp.clone().unwrap_or_else(|| "?".into())));
            let body = format!(
                "**What happened**\n\n\n**What did you expect**\n\n\n**Steps to reproduce**\n1. \n\n---\nApp: {} (native)\nServer: {server}\nOS: Windows\n\nThe log, {}, may help: attach it if it is not private.",
                env!("CARGO_PKG_VERSION"),
                crate::data_dir().join("ambatune.log").display()
            );
            let url = format!(
                "https://github.com/mohammadraflyy/ambatune/issues/new?title={}&body={}",
                crate::api::enc("[Bug] "),
                crate::api::enc(&body)
            );
            win::open_url(&url).ok();
        });
    }
}

/// Loads, crops to 16:9 for covers, and blurs a background image (CSS blur radius = sigma).
fn bake(path: &std::path::Path, blur: f32, cover: bool) -> Option<SharedPixelBuffer<slint::Rgb8Pixel>> {
    let img = image::open(path).ok()?;
    let img = if cover {
        img.resize_to_fill(320, 180, image::imageops::FilterType::Triangle)
    } else if blur > 0.0 && img.width() > 960 {
        // Blurring at half size is ~4x faster and looks the same once blurred.
        img.resize(960, 960, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let sigma = if cover { blur.max(8.0) / 3.0 } else { blur / if img.width() <= 960 && blur > 0.0 { 2.0 } else { 1.0 } };
    let rgb = if sigma > 0.0 { image::imageops::blur(&img.to_rgb8(), sigma) } else { img.to_rgb8() };
    Some(SharedPixelBuffer::clone_from_slice(rgb.as_raw(), rgb.width(), rgb.height()))
}

/// "Pop, Rock" for genre keys, in their saved order.
fn genre_names(keys: &[String]) -> String {
    keys.iter()
        .filter_map(|k| shared::GENRES.iter().find(|g| g.0 == k).map(|g| g.1))
        .collect::<Vec<_>>()
        .join(", ")
}
