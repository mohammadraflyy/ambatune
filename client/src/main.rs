#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Duration;

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, Resource, State};
use tauri_plugin_shell::ShellExt;
use tauri_plugin_shell::process::{CommandChild, CommandEvent};

/// The Discord IPC connection, opened on the first update and dropped when a write fails.
#[derive(Default)]
struct Presence(Mutex<Option<DiscordIpcClient>>);

fn open(app_id: &str) -> Result<DiscordIpcClient, String> {
    let mut client = DiscordIpcClient::new(app_id);
    client.connect_ipc().map_err(|_| "not running".to_owned())?;
    client
        .send(json!({ "v": 1, "client_id": app_id }), 0)
        .map_err(|e| e.to_string())?;
    // The crate ignores the handshake reply; an unknown ID gets a close frame (op 2) instead of READY.
    let (op, reply) = client.recv().map_err(|e| e.to_string())?;
    if op != 1 {
        return Err(format!("Application ID rejected ({})", message(&reply)));
    }
    Ok(client)
}

fn message(reply: &Value) -> &str {
    reply["message"]
        .as_str()
        .or_else(|| reply["data"]["message"].as_str())
        .unwrap_or("no details")
}

// Discord answers every command; reading the answer surfaces errors and keeps the pipe drained.
fn check_reply(client: &mut DiscordIpcClient) -> Result<(), String> {
    let (_, reply) = client.recv().map_err(|e| e.to_string())?;
    if reply["evt"] == "ERROR" {
        return Err(message(&reply).to_owned());
    }
    Ok(())
}

// Discord rejects details/state/large_text longer than 128 characters.
fn clip(text: &str) -> String {
    text.chars().take(128).collect()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn discord_update(
    state: State<'_, Presence>,
    app_id: String,
    title: String,
    channel: String,
    thumbnail_url: String,
    album: Option<String>,
    video_id: String,
    start_ms: i64,
    end_ms: i64,
) -> Result<(), String> {
    let mut slot = state.0.lock().map_err(|_| "presence state is poisoned".to_owned())?;
    if slot.as_ref().is_some_and(|c| c.client_id != app_id) {
        // Switching IDs needs a fresh handshake; a failed close only means the pipe is already gone.
        if let Some(mut old) = slot.take() {
            old.close().ok();
        }
    }
    let details = clip(&title);
    let by = clip(&channel);
    let album = album.as_deref().map(clip);
    let watch = format!("https://www.youtube.com/watch?v={video_id}");
    // One retry: Discord may have restarted since the last write, leaving a dead pipe.
    for attempt in 0..2 {
        if slot.is_none() {
            *slot = Some(open(&app_id)?);
        }
        let client = slot.as_mut().expect("connected above");
        let mut assets = Assets::new().large_image(thumbnail_url.as_str());
        if let Some(album) = &album {
            assets = assets.large_text(album.as_str());
        }
        let activity = Activity::new()
            .name("Ambatune")
            .activity_type(ActivityType::Listening)
            // The member list then reads "Listening to <artist>" instead of the app name.
            .status_display_type(StatusDisplayType::State)
            .details(details.as_str())
            .details_url(watch.as_str())
            .state(by.as_str())
            .assets(assets)
            .timestamps(Timestamps::new().start(start_ms).end(end_ms))
            .buttons(vec![Button::new("Open on YouTube", watch.as_str())]);
        match client.set_activity(activity).map_err(|e| e.to_string()).and_then(|()| check_reply(client)) {
            Ok(()) => return Ok(()),
            Err(e) => {
                *slot = None;
                if attempt == 1 {
                    return Err(e);
                }
            }
        }
    }
    unreachable!("the loop returns on the second attempt")
}

#[tauri::command]
async fn discord_clear(state: State<'_, Presence>) -> Result<(), String> {
    let mut slot = state.0.lock().map_err(|_| "presence state is poisoned".to_owned())?;
    let Some(client) = slot.as_mut() else {
        return Ok(());
    };
    let result = client.clear_activity().map_err(|e| e.to_string()).and_then(|()| check_reply(client));
    if result.is_err() {
        *slot = None;
    }
    result
}

const DEFAULT_PORT: u16 = 7878;
/// Respawns after a crash or a lost race for the port; each one moves to a fresh free port.
const MAX_RESTARTS: u32 = 3;

/// The port the UI should talk to; changes when the default is taken or the server restarts.
struct ServerPort(AtomicU16);

impl Default for ServerPort {
    fn default() -> Self {
        Self(AtomicU16::new(DEFAULT_PORT))
    }
}

/// Why the bundled server is not serving, for the UI to show; `None` while it runs.
#[derive(Default)]
struct ServerError(Mutex<Option<String>>);

/// Held in the app's resource table, which is dropped both on a normal exit and right before
/// the Windows updater exits the app, so the installer can overwrite the server and yt-dlp.
struct Server {
    _child: CommandChild,
}
impl Resource for Server {}

#[tauri::command]
fn server_url(state: State<'_, ServerPort>) -> String {
    format!("http://127.0.0.1:{}", state.0.load(Ordering::Relaxed))
}

#[tauri::command]
fn server_error(state: State<'_, ServerError>) -> Option<String> {
    state.0.lock().ok()?.clone()
}

fn report(app: &AppHandle, message: String) {
    eprintln!("{message}");
    if let Ok(mut slot) = app.state::<ServerError>().0.lock() {
        *slot = Some(message.clone());
    }
    app.emit("server-error", message).ok();
}

/// `None` when the port is free; otherwise whether an Ambatune server (dev run or another window) answers on it.
fn ambatune_on_port(port: u16) -> Option<bool> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    // The first /health call runs `yt-dlp --version`, which can take a few seconds.
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reply = String::new();
    // The server answers an HTTP/1.0 request with an HTTP/1.0 status line, so match the code only.
    let is_ambatune = stream
        .write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")
        .and_then(|()| stream.read_to_string(&mut reply))
        .is_ok_and(|_| reply.split(' ').nth(1) == Some("200") && reply.contains("\"ytdlp\""));
    Some(is_ambatune)
}

/// A port the OS reports free right now; the server binds it a moment later, and a lost race
/// shows up as a server exit, which the restart path handles.
fn free_port() -> Result<u16, String> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|e| format!("No free port for Ambatune's server: {e}"))
}

fn start_server(app: &AppHandle) -> Result<(), String> {
    let port = match ambatune_on_port(DEFAULT_PORT) {
        Some(true) => return Ok(()),
        Some(false) => free_port()?,
        None => DEFAULT_PORT,
    };
    spawn_server(app, port, 0)
}

fn spawn_server(app: &AppHandle, port: u16, restarts: u32) -> Result<(), String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let resources = app.path().resource_dir().map_err(|e| e.to_string())?;
    let (mut events, child) = app
        .shell()
        .sidecar("ambatune-server")
        .map_err(|e| e.to_string())?
        .env("AMBATUNE_DATA_DIR", data_dir)
        .env("AMBATUNE_YTDLP", resources.join("yt-dlp.exe"))
        .env("AMBATUNE_JS_RUNTIME", format!("deno:{}", resources.join("deno.exe").display()))
        .env("AMBATUNE_PORT", port.to_string())
        // A job object, so yt-dlp and deno runs die with the server.
        .set_process_group(true)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Ambatune's server could not start: {e}"))?;
    app.resources_table().add(Server { _child: child });
    app.state::<ServerPort>().0.store(port, Ordering::Relaxed);
    app.emit("server-url", format!("http://127.0.0.1:{port}")).ok();
    let handle = app.clone();
    // The output must be drained, or the server blocks once the pipe buffer fills.
    tauri::async_runtime::spawn(async move {
        let mut last = String::new();
        while let Some(event) = events.recv().await {
            match event {
                CommandEvent::Stderr(line) | CommandEvent::Stdout(line) => {
                    last = String::from_utf8_lossy(&line).trim().to_owned();
                    eprintln!("server: {last}");
                }
                CommandEvent::Terminated(status) => {
                    let retry = (restarts < MAX_RESTARTS)
                        .then(free_port)
                        .map(|port| port.and_then(|port| spawn_server(&handle, port, restarts + 1)));
                    if !matches!(retry, Some(Ok(()))) {
                        report(&handle, format!("Ambatune's server stopped (exit code {:?}): {last}", status.code));
                    }
                }
                _ => {}
            }
        }
    });
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(Presence::default())
        .manage(ServerError::default())
        .manage(ServerPort::default())
        .setup(|app| {
            if let Err(message) = start_server(app.handle()) {
                report(app.handle(), message);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![discord_update, discord_clear, server_error, server_url])
        .run(tauri::generate_context!())
        .expect("failed to start Ambatune");
}
