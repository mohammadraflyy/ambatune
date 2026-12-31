//! One running instance: a locked file claims it, a socket asks the first one to show itself. The
//! kernel drops the lock when the process ends, so a crash never blocks the next launch.

use std::fs::{File, TryLockError};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    let Some(run) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()) else { return crate::data_dir() };
    match std::env::var_os("FLATPAK_ID") {
        // The part of the runtime folder that every instance of a Flatpak shares.
        Some(id) => run.join("app").join(id),
        None => run,
    }
}

/// Returns false when another instance already runs (it has been told to show its window).
/// Otherwise `on_show` runs on a background thread each time a later launch asks.
pub fn claim(name: &str, on_show: impl Fn() + Send + 'static) -> bool {
    match claim_in(&dir(), name, on_show) {
        Ok(Some(lock)) => {
            // Held for the life of the process.
            std::mem::forget(lock);
            true
        }
        Ok(None) => false,
        Err(e) => {
            eprintln!("single instance: {e}");
            true
        }
    }
}

/// The held lock, or None when another instance has it.
fn claim_in(dir: &Path, name: &str, on_show: impl Fn() + Send + 'static) -> std::io::Result<Option<File>> {
    let socket = dir.join(format!("{name}.sock"));
    let lock = File::create(dir.join(format!("{name}.lock")))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            if let Err(e) = UnixStream::connect(&socket) {
                eprintln!("the running Ambatune did not answer: {e}");
            }
            return Ok(None);
        }
        Err(TryLockError::Error(e)) => return Err(e),
    }
    match std::fs::remove_file(&socket) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = UnixListener::bind(&socket)?;
    std::thread::spawn(move || {
        for asked in listener.incoming() {
            match asked {
                Ok(_) => on_show(),
                Err(e) => {
                    eprintln!("single instance: {e}");
                    return;
                }
            }
        }
    });
    Ok(Some(lock))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_second_claim_shows_the_first_and_a_stale_socket_is_replaced() {
        let dir = std::env::temp_dir().join(format!("ambatune-single-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, shown) = std::sync::mpsc::channel();
        let lock = claim_in(&dir, "Test", move || tx.send(()).unwrap()).unwrap().expect("nothing else runs");
        assert!(shown.try_recv().is_err());
        assert!(claim_in(&dir, "Test", || {}).unwrap().is_none());
        shown.recv_timeout(Duration::from_secs(5)).expect("the first instance is asked to show");

        drop(lock);
        assert!(dir.join("Test.sock").exists());
        assert!(claim_in(&dir, "Test", || {}).unwrap().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
