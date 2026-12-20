//! First launch after the update from v0.4: carries the settings v0.4 kept in WebView2's localStorage
//! over to settings.json. Best effort; nothing here may stop startup.
//!
//! localStorage lives in a LevelDB under EBWebView. Keys are `_<origin>\0` followed by an encoding
//! byte and the key; values start with the same encoding byte (1 = Latin-1, 0 = UTF-16LE).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::settings::{FxPrefs, Look, Session, Settings};

const ORIGIN: &str = "http://tauri.localhost";

/// v0.4's WebView2 localStorage folder for identifier app.tunebox.desktop.
pub fn webview_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("app.tunebox.desktop")
        .join("EBWebView")
        .join("Default")
        .join("Local Storage")
        .join("leveldb")
}

fn decode(bytes: &[u8]) -> Option<String> {
    let (&kind, rest) = bytes.split_first()?;
    match kind {
        1 => Some(rest.iter().map(|&b| b as char).collect()),
        0 => {
            let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            String::from_utf16(&units).ok()
        }
        _ => None,
    }
}

/// Reads every localStorage entry of the app's origin. Works on a copy of the folder so the live
/// WebView2 files are never locked or written (opening a LevelDB can compact or rewrite its log).
pub fn read_local_storage(dir: &Path) -> Result<HashMap<String, String>, String> {
    let copy = std::env::temp_dir().join(format!("ambatune-ls-{}", std::process::id()));
    std::fs::create_dir_all(&copy).map_err(|e| e.to_string())?;
    let result = (|| {
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            if name == "LOCK" || !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                continue;
            }
            std::fs::copy(entry.path(), copy.join(&name)).map_err(|e| e.to_string())?;
        }
        let opts = rusty_leveldb::Options { create_if_missing: false, ..Default::default() };
        let mut db = rusty_leveldb::DB::open(&copy, opts).map_err(|e| e.to_string())?;
        let prefix: Vec<u8> = format!("_{ORIGIN}\0").into_bytes();
        let mut out = HashMap::new();
        let mut it = db.new_iter().map_err(|e| e.to_string())?;
        while let Some((k, v)) = rusty_leveldb::LdbIterator::next(&mut it) {
            if let Some(key) = k.strip_prefix(prefix.as_slice()).and_then(decode)
                && let Some(value) = decode(&v)
            {
                out.insert(key, value);
            }
        }
        Ok(out)
    })();
    std::fs::remove_dir_all(&copy).ok();
    result
}

/// Maps v0.4's localStorage onto v2's settings; returns the keys that were carried over.
pub fn map(ls: &HashMap<String, String>) -> (Settings, Vec<String>) {
    let mut s = Settings::default();
    let mut took = Vec::new();
    let mut text = |key: &str, field: &mut String, allowed: &[&str]| {
        if let Some(v) = ls.get(key)
            && (allowed.is_empty() || allowed.contains(&v.as_str()))
        {
            *field = v.clone();
            took.push(key.to_string());
        }
    };
    text("theme", &mut s.theme, &["dark", "black", "light"]);
    text("accent", &mut s.accent, &["green", "blue", "purple", "pink", "orange", "red", "teal", "custom"]);
    text("accentCustom", &mut s.accent_custom, &[]);
    text("motion", &mut s.motion, &["system", "on", "off"]);
    text("autoplay", &mut s.autoplay, &["on", "off"]);
    text("resume", &mut s.resume, &["on", "off"]);
    text("quality", &mut s.quality, &["high", "saver"]);
    text("autoDownload", &mut s.auto_download, &["on", "off"]);
    text("discord", &mut s.discord, &["on", "off"]);
    text("closeToTray", &mut s.close_to_tray, &["0", "1"]);
    text("sidebar", &mut s.sidebar, &["collapsed", "expanded"]);
    if let Some(v) = ls.get("lang").filter(|v| *v == "en" || *v == "id") {
        s.lang = Some(v.clone());
        took.push("lang".into());
    }
    if let Some(v) = ls.get("crossfade").and_then(|v| v.parse::<f32>().ok()) {
        s.crossfade = v.clamp(0.0, 12.0);
        took.push("crossfade".into());
    }
    if let Some(v) = ls.get("volume").and_then(|v| v.parse::<f32>().ok()) {
        s.volume = v.clamp(0.0, 1.0);
        took.push("volume".into());
    }
    if let Some(v) = ls.get("server").filter(|v| v.starts_with("http://")) {
        s.server = Some(v.trim_end_matches('/').to_string());
        took.push("server".into());
    }
    // JSON values share v0.4's field names, so serde maps them; unknown fields are ignored.
    if let Some(look) = ls.get("look").and_then(|v| serde_json::from_str::<Look>(v).ok()) {
        s.look = look;
        took.push("look".into());
    }
    if let Some(fx) = ls.get("fx").and_then(|v| serde_json::from_str::<FxPrefs>(v).ok()) {
        s.fx = fx;
        took.push("fx".into());
    }
    if let Some(h) = ls.get("searchHistory").and_then(|v| serde_json::from_str::<Vec<String>>(v).ok()) {
        s.search_history = h.into_iter().take(10).collect();
        took.push("searchHistory".into());
    }
    if let Some(session) = ls.get("session").and_then(|v| serde_json::from_str::<Session>(v).ok()).filter(Session::valid) {
        s.session = Some(session);
        took.push("session".into());
    }
    took.sort();
    (s, took)
}

/// Writes settings.json from v0.4's localStorage when there is no v2 settings file yet.
/// Returns the settings to start with; any failure is logged and falls back to the defaults.
pub fn first_launch(settings_path: &Path) -> Option<Settings> {
    if settings_path.exists() {
        return None;
    }
    let dir = std::env::var_os("AMBATUNE_WEBVIEW_DIR").map_or_else(webview_dir, PathBuf::from);
    if !dir.exists() {
        return None;
    }
    let log = settings_path.with_file_name("migration.log");
    match read_local_storage(&dir) {
        Ok(ls) => {
            let (settings, took) = map(&ls);
            settings.save(&settings_path.to_path_buf());
            let line = format!("migrated from v0.4 localStorage: {}\n", if took.is_empty() { "nothing".into() } else { took.join(", ") });
            eprint!("{line}");
            std::fs::write(&log, line).ok();
            Some(settings)
        }
        Err(e) => {
            let line = format!("v0.4 settings not migrated: {e}\n");
            eprint!("{line}");
            std::fs::write(&log, line).ok();
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ls(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn maps_v04_keys() {
        let (s, took) = map(&ls(&[
            ("theme", "light"),
            ("accent", "blue"),
            ("lang", "id"),
            ("crossfade", "6"),
            ("volume", "0.35"),
            ("closeToTray", "0"),
            ("sidebar", "collapsed"),
            ("look", r#"{"radius":"round","density":"compact","uiScale":110,"homeSections":[["mixes",true],["recent",false]],"bogus":1}"#),
            ("fx", r#"{"preset":"vocal","bass":true,"bassDb":5,"eq":[1,2,3,4,5,6]}"#),
            ("searchHistory", r#"["a","b"]"#),
            ("session", r#"{"queue":[{"id":"abcdefghijk","title":"T","channel":"C","channel_id":"c","duration":10}],"labels":["L"],"order":[0],"pos":0,"time":12.5}"#),
        ]));
        assert_eq!(s.theme, "light");
        assert_eq!(s.accent, "blue");
        assert_eq!(s.lang.as_deref(), Some("id"));
        assert_eq!(s.crossfade, 6.0);
        assert_eq!(s.volume, 0.35);
        assert_eq!(s.close_to_tray, "0");
        assert_eq!(s.sidebar, "collapsed");
        assert_eq!(s.look.radius, "round");
        assert_eq!(s.look.ui_scale, 110);
        assert_eq!(s.look.home_sections[1], ("recent".into(), false));
        assert_eq!(s.fx.preset, "vocal");
        assert_eq!(s.fx.bass_db, 5);
        assert_eq!(s.search_history, ["a", "b"]);
        assert_eq!(s.session.unwrap().time, 12.5);
        assert!(took.contains(&"look".to_string()) && took.contains(&"session".to_string()));
    }

    #[test]
    fn ignores_bad_values() {
        let (s, took) = map(&ls(&[("theme", "neon"), ("crossfade", "x"), ("look", "{not json"), ("session", r#"{"queue":[],"labels":[],"order":[],"pos":0}"#)]));
        assert_eq!(s.theme, "dark");
        assert!(s.session.is_none());
        assert!(took.is_empty());
    }

    #[test]
    fn decodes_both_encodings() {
        assert_eq!(decode(b"\x01dark").as_deref(), Some("dark"));
        assert_eq!(decode(&[0, b'i', 0, b'd', 0]).as_deref(), Some("id"));
        assert_eq!(decode(&[7]), None);
    }
}
