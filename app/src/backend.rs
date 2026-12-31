//! Runs Ambatune's server (the `server` crate) inside the app on its own tokio runtime thread.
//! Its yt-dlp and deno runs stay child processes; the server puts them in a kill-on-close job, so
//! they die with the app.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 7878;

/// Same probe as client/src/main.rs: `None` = port free, `Some(true)` = an Ambatune server answers.
pub fn ambatune_on_port(port: u16) -> Option<bool> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    // /health answers at once (the server looks up the yt-dlp version in the background).
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reply = String::new();
    let is_ambatune = stream
        .write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")
        .and_then(|()| stream.read_to_string(&mut reply))
        .is_ok_and(|_| reply.split(' ').nth(1) == Some("200") && reply.contains("\"ytdlp\""));
    Some(is_ambatune)
}

/// The running server.
pub struct Server {
    pub url: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    /// Stops taking requests, gives running ones up to 3 s, then ends every task (downloads
    /// included) and closes the database. A server Ambatune didn't start keeps running.
    pub fn stop(mut self) {
        if let Some(tx) = self.stop.take() {
            tx.send(()).ok();
        }
        if let Some(t) = self.thread.take() {
            t.join().ok();
        }
    }
}

/// Starts the server on `data_dir` and returns it once it answers. For the library without an
/// account (`local`) it prefers the default port and uses a server already there (`cargo run -p
/// server` in development, or the 0.x app); an account's library always gets its own server on a
/// free port, so it can never land in another library. `tools` holds yt-dlp and deno
/// (runtime::dir).
pub fn start(data_dir: &Path, tools: &Path, local: bool) -> Result<Server, String> {
    let any_port = || TcpListener::bind((Ipv4Addr::LOCALHOST, 0));
    let listener = match local.then(|| ambatune_on_port(DEFAULT_PORT)) {
        Some(Some(true)) => return Ok(Server { url: url(DEFAULT_PORT), stop: None, thread: None }),
        Some(None) => TcpListener::bind((Ipv4Addr::LOCALHOST, DEFAULT_PORT)).or_else(|_| any_port()),
        Some(Some(false)) | None => any_port(),
    }
    .and_then(|l| l.set_nonblocking(true).map(|()| l))
    .map_err(|e| format!("No free port for Ambatune's server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let config = server::Config {
        data_dir: data_dir.to_path_buf(),
        ytdlp: Some(tools.join(crate::runtime::YTDLP).display().to_string()),
        js_runtime: format!("deno:{}", tools.join(crate::runtime::DENO).display()),
    };
    let (failed_tx, failed) = mpsc::channel();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("server".into())
        .spawn(move || {
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(e) => {
                    failed_tx.send(e.to_string()).ok();
                    return;
                }
            };
            // A panicking request only ends its own task; this returns early only if setup fails.
            let res = rt.block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).map_err(|e| e.to_string())?;
                let (graceful_tx, graceful) = tokio::sync::oneshot::channel::<()>();
                let mut serve = tokio::spawn(server::serve_until(listener, config, async {
                    graceful.await.ok();
                }));
                tokio::select! {
                    res = &mut serve => return res.map_err(|e| e.to_string())?,
                    _ = stopped => {}
                }
                graceful_tx.send(()).ok();
                // A slow yt-dlp lookup is cut off rather than holding up the switch.
                tokio::time::timeout(Duration::from_secs(3), serve).await.ok();
                Ok(())
            });
            if let Err(e) = res {
                failed_tx.send(e).ok();
            }
            rt.shutdown_timeout(Duration::from_secs(2));
        })
        .map_err(|e| format!("Ambatune's server could not start: {e}"))?;
    for _ in 0..100 {
        if let Ok(e) = failed.try_recv() {
            return Err(format!("Ambatune's server could not start: {e}"));
        }
        if ambatune_on_port(port) == Some(true) {
            return Ok(Server { url: url(port), stop: Some(stop), thread: Some(thread) });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("Ambatune's server did not answer on port {port} within 10 s"))
}

fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}
