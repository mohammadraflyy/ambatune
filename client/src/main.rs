#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json::{Value, json};
use tauri::State;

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

fn main() {
    tauri::Builder::default()
        .manage(Presence::default())
        .invoke_handler(tauri::generate_handler![discord_update, discord_clear])
        .run(tauri::generate_context!())
        .expect("failed to start Ambatune");
}
