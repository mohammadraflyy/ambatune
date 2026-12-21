//! settings.json next to the library DB. Keys match v0.4's localStorage names so the 0.4.x bridge
//! release can write the same file (plan, section 5).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use shared::Track;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub queue: Vec<Track>,
    pub labels: Vec<String>,
    pub order: Vec<usize>,
    pub pos: usize,
    #[serde(default)]
    pub context: String,
    #[serde(default)]
    pub context_key: String,
    #[serde(default)]
    pub manual: Vec<usize>,
    #[serde(default)]
    pub time: f64,
}

impl Session {
    /// A bad save must never block startup (persist.js loadSession).
    pub fn valid(&self) -> bool {
        !self.queue.is_empty()
            && self.labels.len() == self.queue.len()
            && self.pos < self.order.len()
            && self.order.iter().all(|&i| i < self.queue.len())
    }
}

/// Appearance and layout ("look" in v0.4's localStorage, appearance.js LOOK_DEFAULTS).
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    pub bg_type: String,
    pub bg_c1: String,
    pub bg_c2: String,
    pub bg_angle: i32,
    pub bg_dim: i32,
    pub bg_blur: i32,
    /// sha256 of the background image file (`sync::hash`), so other devices fetch the same one.
    pub bg_image: String,
    pub panel_opacity: i32,
    pub radius: String,
    pub ui_scale: i32,
    pub font: String,
    pub density: String,
    pub sidebar_side: String,
    pub sidebar_width: i32,
    pub bar_style: String,
    pub right_panel: String,
    pub home_sections: Vec<(String, bool)>,
    pub card_size: String,
    pub show_quality: bool,
    pub show_lyrics_btn: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            bg_type: "none".into(),
            bg_c1: "#1d3557".into(),
            bg_c2: "#0b0b0b".into(),
            bg_angle: 160,
            bg_dim: 40,
            bg_blur: 0,
            bg_image: String::new(),
            panel_opacity: 85,
            radius: "normal".into(),
            ui_scale: 100,
            font: "inter".into(),
            density: "comfortable".into(),
            sidebar_side: "left".into(),
            sidebar_width: 300,
            bar_style: "standard".into(),
            right_panel: "closed".into(),
            home_sections: ["recent", "daily", "mixes", "genres", "playlists"].iter().map(|s| (s.to_string(), true)).collect(),
            card_size: "medium".into(),
            show_quality: true,
            show_lyrics_btn: true,
        }
    }
}

/// Sound Enhancer choices ("fx" in v0.4's localStorage, audiofx.js DEFAULTS).
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FxPrefs {
    pub preset: String,
    pub last_preset: Option<String>,
    pub spatial: bool,
    pub spatial_amount: i32,
    pub bass: bool,
    pub bass_db: i32,
    pub normalize: bool,
    pub crossfeed: bool,
    pub eq: [i32; 6],
}

impl Default for FxPrefs {
    fn default() -> FxPrefs {
        FxPrefs {
            preset: "off".into(),
            last_preset: None,
            spatial: false,
            spatial_amount: 50,
            bass: false,
            bass_db: 4,
            normalize: false,
            crossfeed: false,
            eq: [0; 6],
        }
    }
}

impl FxPrefs {
    pub fn active(&self) -> bool {
        self.preset != "off" || self.spatial || self.bass || self.normalize || self.crossfeed
    }

    /// Engine parameters: the individual toggles stack on top of the preset (resolve() in audiofx.js).
    pub fn resolve(&self) -> audio::FxSettings {
        let (eq, p_spatial, p_bass, night): ([i32; 6], i32, i32, bool) = match self.preset.as_str() {
            "clarity" => ([0, -1, 0, 1, 2, 3], 0, 0, false),
            "bass" => ([3, 1, 0, 0, 0, 0], 0, 6, false),
            "vocal" => ([-2, -1, -1, 2, 3, 1], 0, 0, false),
            "spatial" => ([0; 6], 60, 0, false),
            "night" => ([0; 6], 0, -2, true),
            "custom" => (self.eq, 0, 0, false),
            _ => ([0; 6], 0, 0, false),
        };
        let spatial = p_spatial.max(if self.spatial { self.spatial_amount } else { 0 }) as f32 / 100.0;
        let normalize = if night {
            audio::Normalize::Night
        } else if self.normalize {
            audio::Normalize::Normal
        } else {
            audio::Normalize::Off
        };
        audio::FxSettings {
            eq_db: eq.map(|v| v as f32),
            bass_db: (p_bass + if self.bass { self.bass_db } else { 0 }) as f32,
            spatial,
            crossfeed: self.crossfeed,
            normalize,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub accent: String,
    pub accent_custom: String,
    pub lang: Option<String>,
    pub volume: f32,
    /// "collapsed" or "expanded", like localStorage.sidebar.
    pub sidebar: String,
    pub search_history: Vec<String>,
    /// Seconds; set in v0.4's settings (the M1 page doesn't edit it yet).
    pub crossfade: f32,
    pub autoplay: String,
    pub resume: String,
    pub session: Option<Session>,
    pub look: Look,
    pub fx: FxPrefs,
    /// "high" or "saver".
    pub quality: String,
    /// "system", "on" or "off".
    pub motion: String,
    pub auto_download: String,
    /// "1" or "0", like v0.4.
    pub close_to_tray: String,
    pub discord: String,
    /// A server address other than the bundled one.
    pub server: Option<String>,
    /// Automatic update checks (on by default); `updateUrl` overrides the latest.json endpoint.
    pub updates: bool,
    pub update_url: Option<String>,
    /// The Settings category opened last.
    pub settings_section: i32,
    /// The Google account (its sub) whose library is open; None is the library without one.
    pub profile: Option<String>,
    /// `shared::GENRES` keys picked for Home.
    pub genres: Vec<String>,
    /// The genre picker was offered on this device (once, on first Home).
    pub genres_asked: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            theme: "dark".into(),
            accent: "green".into(),
            accent_custom: "#1ed760".into(),
            lang: None,
            volume: 1.0,
            sidebar: "expanded".into(),
            search_history: Vec::new(),
            crossfade: 0.0,
            autoplay: "on".into(),
            resume: "on".into(),
            session: None,
            look: Look::default(),
            fx: FxPrefs::default(),
            quality: "high".into(),
            motion: "system".into(),
            auto_download: "off".into(),
            close_to_tray: "1".into(),
            discord: "on".into(),
            server: None,
            updates: true,
            update_url: None,
            settings_section: 0,
            profile: None,
            genres: Vec::new(),
            genres_asked: false,
        }
    }
}

impl Settings {
    /// A file that doesn't parse is kept as settings.json.bad (the defaults would overwrite it).
    pub fn load(path: &PathBuf) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else { return Settings::default() };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            eprintln!("settings.json unreadable ({e}); kept as settings.json.bad");
            std::fs::copy(path, path.with_extension("json.bad")).ok();
            Settings::default()
        })
    }

    pub fn save(&self, path: &PathBuf) {
        let Ok(json) = serde_json::to_string_pretty(self) else { return };
        // Write then rename, so a crash mid-write never leaves a truncated file.
        let tmp = path.with_extension("json.tmp");
        if let Err(e) = std::fs::write(&tmp, json).and_then(|()| std::fs::rename(&tmp, path)) {
            eprintln!("settings: {e}");
        }
    }

    pub fn remember_search(&mut self, q: &str) {
        self.search_history.retain(|x| x != q);
        self.search_history.insert(0, q.to_string());
        self.search_history.truncate(10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_v04_style_keys_and_fills_defaults() {
        let s: Settings = serde_json::from_str(r#"{"theme":"light","look":{"radius":"round","homeSections":[["mixes",false],["recent",true]]},"fx":{"preset":"bass","bass":true}}"#).unwrap();
        assert_eq!(s.theme, "light");
        assert_eq!(s.look.radius, "round");
        assert_eq!(s.look.ui_scale, 100);
        assert_eq!(s.look.home_sections[0], ("mixes".to_string(), false));
        assert_eq!(s.fx.resolve().bass_db, 10.0);
        assert!(s.fx.active());
        assert!(!FxPrefs::default().active());
        assert_eq!(FxPrefs::default().resolve(), audio::FxSettings::OFF);
    }
}
