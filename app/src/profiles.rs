//! One library per Google account. The data folder itself holds the library used without an
//! account and the settings every library shares (window, volume, tray, server, updates);
//! `profiles/<sub>/` holds an account's own database, covers, downloads, settings.json (its part
//! of the settings), sync.json, account.json (who it is) and avatar.img.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::google::{Identity, valid_sub};
use crate::settings::Settings;
use crate::sync;

/// What a library moves with: the database, playlist covers and downloaded songs.
const LIBRARY: [&str; 5] = ["ambatune.db", "ambatune.db-wal", "ambatune.db-shm", "covers", "downloads"];

/// Settings each library keeps for itself: the synced ones, the resume point and search history.
fn own_key(k: &str) -> bool {
    sync::SYNCED.contains(&k) || k == "session" || k == "searchHistory"
}

pub fn dir(root: &Path, profile: Option<&str>) -> PathBuf {
    match profile {
        Some(sub) => root.join("profiles").join(sub),
        None => root.to_path_buf(),
    }
}

/// Every account with a library here, by email.
pub fn list(root: &Path) -> Vec<Identity> {
    let mut out: Vec<Identity> = std::fs::read_dir(root.join("profiles"))
        .into_iter()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path().join("account.json")).ok())
        .filter_map(|t| serde_json::from_str::<Identity>(&t).ok())
        .filter(|id| valid_sub(&id.sub))
        .collect();
    out.sort_by(|a, b| a.email.cmp(&b.email));
    out
}

pub fn exists(root: &Path, sub: &str) -> bool {
    dir(root, Some(sub)).join("account.json").is_file()
}

/// Creates the account's folder on first use; later calls refresh its name, email and picture.
pub fn save_identity(root: &Path, id: &Identity) -> std::io::Result<()> {
    let d = dir(root, Some(&id.sub));
    std::fs::create_dir_all(&d)?;
    std::fs::write(d.join("account.json"), serde_json::to_vec_pretty(id).map_err(std::io::Error::other)?)
}

/// Whether the library without an account has anything in it worth offering to an account.
pub fn has_library(root: &Path) -> bool {
    root.join("ambatune.db").is_file()
}

fn split(s: &Settings) -> (BTreeMap<String, Value>, BTreeMap<String, Value>) {
    let Ok(Value::Object(all)) = serde_json::to_value(s) else { return Default::default() };
    all.into_iter().partition(|(k, _)| own_key(k))
}

/// The shared settings with `profile`'s own part over them.
pub fn load_settings(root: &Path, profile: Option<&str>) -> Settings {
    let shared = Settings::load(&root.join("settings.json"));
    let Some(sub) = profile else { return shared };
    let own = Settings::load(&dir(root, Some(sub)).join("settings.json"));
    sync::with_synced(&shared, &split(&own).0)
}

/// Writes `s`: its own part to `profile`'s settings.json, the shared part to the data folder's,
/// leaving the library without an account's own part there as it was.
pub fn save_settings(root: &Path, profile: Option<&str>, s: &Settings) {
    let shared = root.join("settings.json");
    let Some(sub) = profile else { return s.save(&shared) };
    let own = dir(root, Some(sub));
    std::fs::create_dir_all(&own).ok();
    // The whole struct is written; only the account's own keys are read back from it.
    s.save(&own.join("settings.json"));
    let device = split(s).1;
    sync::with_synced(&Settings::load(&shared), &device).save(&shared);
}

/// Moves the library without an account into `sub`'s folder (its server must be stopped). On
/// a failure everything moved so far goes back. `with_sync_state` keeps sync.json too: true only
/// when that library already synced with this same account (Ambatune 2.3's one sign-in).
pub fn adopt_root_library(root: &Path, sub: &str, with_sync_state: bool) -> std::io::Result<()> {
    let to = dir(root, Some(sub));
    std::fs::create_dir_all(&to)?;
    let names: Vec<&str> = LIBRARY.iter().copied().chain(with_sync_state.then_some("sync.json")).collect();
    let mut moved: Vec<&str> = Vec::new();
    for name in names {
        let (from, dest) = (root.join(name), to.join(name));
        if !from.exists() {
            continue;
        }
        let res = if dest.exists() { Err(std::io::Error::other(format!("{} already exists", dest.display()))) } else { std::fs::rename(&from, &dest) };
        if let Err(e) = res {
            for back in moved.iter().rev() {
                std::fs::rename(to.join(back), root.join(back)).ok();
            }
            return Err(e);
        }
        moved.push(name);
    }
    if root.join("background.jpg").is_file() {
        std::fs::copy(root.join("background.jpg"), to.join("background.jpg")).ok();
    }
    Ok(())
}

/// Deletes `sub`'s library from this PC. Its copy in Google Drive stays.
pub fn remove(root: &Path, sub: &str) -> std::io::Result<()> {
    if !valid_sub(sub) {
        return Err(std::io::Error::other("not an account folder"));
    }
    std::fs::remove_dir_all(dir(root, Some(sub)))
}

pub fn avatar_path(root: &Path, sub: &str) -> PathBuf {
    dir(root, Some(sub)).join("avatar.img")
}

/// Downloads the account's picture once; later launches read the saved copy.
pub fn fetch_avatar(root: &Path, id: &Identity) {
    let path = avatar_path(root, &id.sub);
    if id.picture.is_empty() || path.is_file() || !id.picture.starts_with("https://") {
        return;
    }
    let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).build().expect("HTTP client");
    match http.get(&id.picture).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()) {
        Ok(b) => {
            std::fs::write(&path, &b).ok();
        }
        Err(e) => eprintln!("avatar: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ambatune-profiles-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn id(sub: &str, email: &str) -> Identity {
        Identity { sub: sub.into(), email: email.into(), ..Identity::default() }
    }

    #[test]
    fn settings_split_between_shared_and_each_library() {
        let root = scratch("settings");
        let mut s = Settings { theme: "light".into(), volume: 0.3, ..Settings::default() };
        s.remember_search("local query");
        save_settings(&root, None, &s);

        let mut a = load_settings(&root, Some("111"));
        assert_eq!(a.theme, "dark", "a new library starts from defaults");
        assert_eq!(a.volume, 0.3, "volume is the PC's");
        assert!(a.search_history.is_empty());
        a.theme = "black".into();
        a.volume = 0.8;
        a.remember_search("a query");
        save_settings(&root, Some("111"), &a);

        let local = load_settings(&root, None);
        assert_eq!((local.theme.as_str(), local.volume), ("light", 0.8), "own theme kept, shared volume follows");
        assert_eq!(local.search_history, ["local query"]);
        let again = load_settings(&root, Some("111"));
        assert_eq!((again.theme.as_str(), again.search_history.as_slice()), ("black", &["a query".to_string()][..]));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn adopting_moves_the_library_and_rolls_back_on_failure() {
        let root = scratch("adopt");
        std::fs::write(root.join("ambatune.db"), b"db").unwrap();
        std::fs::create_dir_all(root.join("covers")).unwrap();
        std::fs::write(root.join("covers").join("1.png"), b"c").unwrap();
        std::fs::write(root.join("sync.json"), b"{}").unwrap();

        // A clash halfway: nothing may stay half moved.
        std::fs::create_dir_all(dir(&root, Some("222")).join("covers")).unwrap();
        assert!(adopt_root_library(&root, "222", false).is_err());
        assert!(root.join("ambatune.db").is_file() && root.join("covers").join("1.png").is_file());

        adopt_root_library(&root, "333", false).unwrap();
        let to = dir(&root, Some("333"));
        assert_eq!(std::fs::read(to.join("ambatune.db")).unwrap(), b"db");
        assert!(to.join("covers").join("1.png").is_file());
        assert!(!has_library(&root), "the library without an account starts empty");
        assert!(root.join("sync.json").is_file() && !to.join("sync.json").exists(), "another account's sync state stays behind");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn lists_accounts_and_removes_only_account_folders() {
        let root = scratch("list");
        save_identity(&root, &id("2", "b@example.com")).unwrap();
        save_identity(&root, &id("1", "a@example.com")).unwrap();
        std::fs::create_dir_all(root.join("profiles").join("stray")).unwrap();
        let emails: Vec<String> = list(&root).into_iter().map(|i| i.email).collect();
        assert_eq!(emails, ["a@example.com", "b@example.com"]);
        assert!(exists(&root, "1") && !exists(&root, "3"));
        assert!(remove(&root, "..").is_err());
        assert!(root.join("profiles").is_dir());
        remove(&root, "1").unwrap();
        assert_eq!(list(&root).len(), 1);
        std::fs::remove_dir_all(&root).ok();
    }
}
