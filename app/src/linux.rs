//! The Linux side of win.rs: links, the clipboard, file dialogs and the tray check.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use slint::winit_030::WinitWindowAccessor;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, Proxy};

use crate::{App, Toast, with_app};

/// Runs a D-Bus question on its own thread, so a service that never answers can't hold up the
/// caller for longer than `limit`.
pub fn answer_within<T: Send + 'static>(limit: Duration, ask: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(ask()).ok());
    rx.recv_timeout(limit).ok()
}

pub fn fix_maximize(_: &slint::Window) -> bool {
    true
}

pub fn trim_working_set() {}

/// Double-click detection for the title bar: `drag_window()` hands the pointer to the compositor on
/// the first press, so the second click never reaches Slint as a double-click.
pub struct ClickTimer(Option<Instant>);

impl ClickTimer {
    pub fn new() -> ClickTimer {
        ClickTimer(None)
    }

    /// True when this press completes a double-click.
    pub fn press(&mut self) -> bool {
        let now = Instant::now();
        let double = self.0.is_some_and(|t| now.duration_since(t) <= Duration::from_millis(400));
        self.0 = if double { None } else { Some(now) };
        double
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    let mut child = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("xdg-open: {e}"))?;
    std::thread::spawn(move || match child.wait() {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("xdg-open: {status}"),
        Err(e) => eprintln!("xdg-open: {e}"),
    });
    Ok(())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    // Kept for the life of the process: on Linux the owner serves the clipboard's contents.
    static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut slot = CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner());
    let mut clipboard = match slot.take() {
        Some(c) => c,
        None => arboard::Clipboard::new().map_err(|e| e.to_string())?,
    };
    let res = clipboard.set_text(text).map_err(|e| e.to_string());
    *slot = Some(clipboard);
    res
}

/// Shows a dialog on its own thread; `filter` pairs are (label, "*.png;*.jpg").
fn file_dialog(
    owner: &slint::Window,
    filter: &[(&str, &str)],
    pick: impl FnOnce(rfd::FileDialog) -> Option<PathBuf> + Send + 'static,
    then: impl FnOnce(&mut App, PathBuf) + Send + 'static,
) {
    let mut dialog = rfd::FileDialog::new();
    for (label, patterns) in filter {
        let extensions: Vec<&str> = patterns.split(';').map(|p| p.trim_start_matches("*.")).collect();
        dialog = dialog.add_filter(*label, &extensions);
    }
    let dialog = owner.with_winit_window(|w| dialog.clone().set_parent(w)).unwrap_or(dialog);
    std::thread::spawn(move || match pick(dialog) {
        Some(path) => with_app(move |a| then(a, path)),
        // rfd reports a cancelled dialog and one that could not open the same way.
        None if !dialogs_work() => with_app(|a| {
            let msg = a.s.dialog_missing.to_string();
            a.toast(msg, true, Toast::None);
        }),
        None => {}
    });
}

/// Whether rfd has the file portal or its fallback, zenity.
fn dialogs_work() -> bool {
    let portal = || -> zbus::Result<u32> {
        let conn = Connection::session()?;
        Proxy::new(&conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser")?.get_property("version")
    };
    if let Err(e) = portal() {
        eprintln!("file portal: {e}");
        if let Err(e) = Command::new("zenity").arg("--version").stdout(Stdio::null()).status() {
            eprintln!("zenity: {e}");
            return false;
        }
    }
    true
}

pub fn open_file(owner: &slint::Window, filter: &[(&str, &str)], then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    file_dialog(owner, filter, rfd::FileDialog::pick_file, then);
}

pub fn save_file(owner: &slint::Window, name: &str, filter: &[(&str, &str)], then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let name = name.to_string();
    file_dialog(owner, filter, |d| d.set_file_name(name).save_file(), then);
}

pub fn animations_off() -> bool {
    false
}

/// What the tray watcher says: whether a tray exists, and the processes its icons belong to.
type Watcher = (bool, Vec<u32>);

fn ask_watcher() -> zbus::Result<Watcher> {
    let conn = Connection::session()?;
    let bus = DBusProxy::new(&conn)?;
    let watcher = Proxy::new(&conn, "org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher")?;
    let host = watcher.get_property("IsStatusNotifierHostRegistered")?;
    let items: Vec<String> = watcher.get_property("RegisteredStatusNotifierItems")?;
    // Watchers write an item as "name", "name/path" or "name@/path". One that just left has no process.
    let pids = items
        .iter()
        .filter_map(|item| item.split(['/', '@']).next()?.try_into().ok())
        .filter_map(|name| bus.get_connection_unix_process_id(name).ok())
        .collect();
    Ok((host, pids))
}

/// In a Flatpak the bus proxy hides which process an icon belongs to, so there a tray is enough.
fn reachable(watcher: Option<Watcher>, pid: u32, flatpak: bool) -> bool {
    watcher.is_some_and(|(host, pids)| host && (flatpak || pids.contains(&pid)))
}

/// False when hiding the window could leave no way back to it.
pub fn tray_ready() -> bool {
    let watcher = match answer_within(Duration::from_millis(500), ask_watcher) {
        Some(Ok(w)) => Some(w),
        Some(Err(e)) => {
            eprintln!("tray: {e}");
            None
        }
        None => {
            eprintln!("tray: the watcher did not answer");
            None
        }
    };
    reachable(watcher, std::process::id(), std::env::var_os("FLATPAK_ID").is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_only_behind_its_own_tray_icon() {
        assert!(!reachable(None, 7, true), "no watcher");
        assert!(!reachable(Some((false, vec![7])), 7, true), "no host");
        assert!(!reachable(Some((true, vec![8])), 7, false), "a host without our item");
        assert!(reachable(Some((true, vec![8, 7])), 7, false));
        assert!(reachable(Some((true, vec![])), 7, true), "a Flatpak can't see its own item");
    }

    #[test]
    fn a_silent_service_is_given_up_on() {
        assert_eq!(answer_within(Duration::from_millis(50), || std::thread::sleep(Duration::from_secs(5))), None);
        assert_eq!(answer_within(Duration::from_secs(5), || 1), Some(1));
    }
}
