#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::Duration;

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json::{Value, json};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Resource, State, WindowEvent};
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
        // The app badge in the cover's corner, like the big streaming apps; served by the GitHub Pages site.
        let mut assets = Assets::new()
            .large_image(thumbnail_url.as_str())
            .small_image("https://mohammadraflyy.github.io/ambatune/assets/icon-96.png")
            .small_text("Ambatune");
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
    // /health answers at once (the server looks up the yt-dlp version in the background).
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

const TRAY: &str = "main";

/// Whether the close button hides the window to the tray; the UI sends its stored setting at startup.
struct CloseToTray(AtomicBool);

impl Default for CloseToTray {
    fn default() -> Self {
        Self(AtomicBool::new(true))
    }
}

#[tauri::command]
fn set_close_to_tray(state: State<'_, CloseToTray>, enabled: bool) {
    state.0.store(enabled, Ordering::Relaxed);
}

#[tauri::command]
fn tray_set_tooltip(app: AppHandle, text: String) -> Result<(), String> {
    let tray = app.tray_by_id(TRAY).ok_or("the tray icon is gone")?;
    tray.set_tooltip(Some(text)).map_err(|e| e.to_string())
}

/// The frameless main window only gets a small icon, so the taskbar (which wants ICON_BIG) showed a blank
/// document. Set both sizes from the icon embedded in our own exe.
fn set_taskbar_icon(app: &AppHandle) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::Shell::ExtractIconExW;
        use windows::Win32::UI::WindowsAndMessaging::{HICON, ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON};
        use windows::core::HSTRING;
        let (Some(window), Ok(exe)) = (app.get_webview_window("main"), std::env::current_exe()) else {
            return;
        };
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = HWND(hwnd.0);
        let (mut large, mut small) = (HICON::default(), HICON::default());
        let found = unsafe { ExtractIconExW(&HSTRING::from(exe.as_os_str()), 0, Some(&mut large), Some(&mut small), 1) };
        if found == 0 {
            return;
        }
        unsafe {
            SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(large.0 as isize)));
            SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(small.0 as isize)));
        }
    }
}

/// While the window is hidden or minimized, WebView2 trims its memory and stops painting; audio keeps playing.
fn sync_memory_target(app: &AppHandle) {
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
        };
        use windows_core::Interface;
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let hidden = !window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false);
        let level = if hidden {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        window
            .with_webview(move |webview| unsafe {
                let controller = webview.controller();
                // A minimized window still counts as visible to WebView2, which then keeps animating.
                controller.SetIsVisible(!hidden).ok();
                // ICoreWebView2_19 needs WebView2 Runtime 114+; older runtimes just keep the normal level.
                if let Ok(core) = controller.CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_19>()) {
                    core.SetMemoryUsageTargetLevel(level).ok();
                }
            })
            .ok();
    }
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        window.unminimize().ok();
        window.show().ok();
        window.set_focus().ok();
    }
    sync_memory_target(app);
}

fn hide_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        window.hide().ok();
    }
    sync_memory_target(app);
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("show", "Show Ambatune")?,
            &PredefinedMenuItem::separator(app)?,
            &item("toggle", "Play/Pause")?,
            &item("next", "Next")?,
            &item("prev", "Previous")?,
            &PredefinedMenuItem::separator(app)?,
            &item("quit", "Quit")?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("Ambatune")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            action => {
                app.emit_to("main", "tray-action", action).ok();
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                let shown = app
                    .get_webview_window("main")
                    .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
                if shown { hide_main(app) } else { show_main(app) }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        // Registered first so a second launch only brings the running window back.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(Presence::default())
        .manage(ServerError::default())
        .manage(ServerPort::default())
        .manage(CloseToTray::default())
        .setup(|app| {
            set_taskbar_icon(app.handle());
            build_tray(app.handle())?;
            if let Err(message) = start_server(app.handle()) {
                report(app.handle(), message);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.state::<CloseToTray>().0.load(Ordering::Relaxed) => {
                api.prevent_close();
                hide_main(window.app_handle());
            }
            WindowEvent::Resized(_) | WindowEvent::Focused(_) => sync_memory_target(window.app_handle()),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            discord_update,
            discord_clear,
            server_error,
            server_url,
            set_close_to_tray,
            tray_set_tooltip
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Ambatune");
}
