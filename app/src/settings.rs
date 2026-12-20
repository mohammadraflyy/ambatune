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
        }
    }
}

impl Settings {
    pub fn load(path: &PathBuf) -> Settings {
        std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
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
