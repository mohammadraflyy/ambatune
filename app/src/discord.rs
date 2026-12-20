//! Discord "Listening to" presence, ported from client/src/main.rs. Runs on its own thread because
//! the IPC pipe blocks; the latest request wins.

use std::sync::mpsc;

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json::{Value, json};

const APP_ID: &str = "1583936187373060270";

pub struct Now {
    pub title: String,
    pub artist: String,
    pub thumbnail: String,
    pub video_id: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

pub enum Msg {
    Update(Now),
    Clear,
}

fn open() -> Result<DiscordIpcClient, String> {
    let mut client = DiscordIpcClient::new(APP_ID);
    client.connect_ipc().map_err(|_| "not running".to_owned())?;
    client.send(json!({ "v": 1, "client_id": APP_ID }), 0).map_err(|e| e.to_string())?;
    // The crate ignores the handshake reply; an unknown ID gets a close frame (op 2) instead of READY.
    let (op, reply) = client.recv().map_err(|e| e.to_string())?;
    if op != 1 {
        return Err(format!("Application ID rejected ({})", message(&reply)));
    }
    Ok(client)
}

fn message(reply: &Value) -> &str {
    reply["message"].as_str().or_else(|| reply["data"]["message"].as_str()).unwrap_or("no details")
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

fn update(slot: &mut Option<DiscordIpcClient>, now: &Now) -> Result<(), String> {
    let watch = format!("https://www.youtube.com/watch?v={}", now.video_id);
    let (details, by) = (clip(&now.title), clip(&now.artist));
    // One retry: Discord may have restarted since the last write, leaving a dead pipe.
    for attempt in 0..2 {
        if slot.is_none() {
            *slot = Some(open()?);
        }
        let client = slot.as_mut().expect("connected above");
        let assets = Assets::new()
            .large_image(now.thumbnail.as_str())
            .small_image("https://mohammadraflyy.github.io/ambatune/assets/icon-96.png")
            .small_text("Ambatune");
        let activity = Activity::new()
            .name("Ambatune")
            .activity_type(ActivityType::Listening)
            .status_display_type(StatusDisplayType::State)
            .details(details.as_str())
            .details_url(watch.as_str())
            .state(by.as_str())
            .assets(assets)
            .timestamps(Timestamps::new().start(now.start_ms).end(now.end_ms))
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
    Ok(())
}

/// `state` reads "connected", "waiting" or the last error, for Settings > Discord.
pub fn start(state: std::sync::Arc<std::sync::Mutex<String>>) -> mpsc::Sender<Msg> {
    let (tx, rx) = mpsc::channel::<Msg>();
    std::thread::spawn(move || {
        let mut slot: Option<DiscordIpcClient> = None;
        while let Ok(mut msg) = rx.recv() {
            // Only the newest state matters.
            while let Ok(newer) = rx.try_recv() {
                msg = newer;
            }
            let result = match msg {
                Msg::Update(now) => update(&mut slot, &now),
                Msg::Clear => match slot.as_mut() {
                    Some(c) => c.clear_activity().map_err(|e| e.to_string()).and_then(|()| check_reply(c)),
                    None => Ok(()),
                },
            };
            let shown = match &result {
                Ok(()) if slot.is_some() => "connected".to_string(),
                Ok(()) => "waiting".to_string(),
                Err(e) => e.clone(),
            };
            if let Ok(mut s) = state.lock() {
                *s = shown;
            }
            if result.is_err() {
                slot = None;
            }
        }
    });
    tx
}
