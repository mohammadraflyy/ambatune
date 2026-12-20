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
    // The first /health call runs `yt-dlp --version`, which can take a few seconds.
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reply = String::new();
    let is_ambatune = stream
        .write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")
        .and_then(|()| stream.read_to_string(&mut reply))
        .is_ok_and(|_| reply.split(' ').nth(1) == Some("200") && reply.contains("\"ytdlp\""));
    Some(is_ambatune)
}

/// Starts the server and returns its URL once it answers. A server already on the default port
/// (`cargo run -p server` in development, or the 0.x app) is used instead of starting one.
/// `tools` holds yt-dlp.exe and deno.exe (runtime::dir).
pub fn start(data_dir: &Path, tools: &Path) -> Result<String, String> {
    let any_port = || TcpListener::bind((Ipv4Addr::LOCALHOST, 0));
    let listener = match ambatune_on_port(DEFAULT_PORT) {
        Some(true) => return Ok(url(DEFAULT_PORT)),
        Some(false) => any_port(),
        None => TcpListener::bind((Ipv4Addr::LOCALHOST, DEFAULT_PORT)).or_else(|_| any_port()),
    }
    .and_then(|l| l.set_nonblocking(true).map(|()| l))
    .map_err(|e| format!("No free port for Ambatune's server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let config = server::Config {
        data_dir: data_dir.to_path_buf(),
        ytdlp: Some(tools.join("yt-dlp.exe").display().to_string()),
        js_runtime: format!("deno:{}", tools.join("deno.exe").display()),
    };
    let (failed_tx, failed) = mpsc::channel();
    std::thread::Builder::new()
        .name("server".into())
        .spawn(move || {
            // A panicking request only ends its own task; this returns only if setup fails.
            let res = tokio::runtime::Runtime::new().map_err(|e| e.to_string()).and_then(|rt| {
                rt.block_on(async {
                    let listener = tokio::net::TcpListener::from_std(listener).map_err(|e| e.to_string())?;
                    server::serve(listener, config).await
                })
            });
            if let Err(e) = res {
                failed_tx.send(e).ok();
            }
        })
        .map_err(|e| format!("Ambatune's server could not start: {e}"))?;
    for _ in 0..100 {
        if let Ok(e) = failed.try_recv() {
            return Err(format!("Ambatune's server could not start: {e}"));
        }
        if ambatune_on_port(port) == Some(true) {
            return Ok(url(port));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("Ambatune's server did not answer on port {port} within 10 s"))
}

fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}
