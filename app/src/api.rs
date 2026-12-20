//! Blocking calls to the local server; always made from worker threads, never the UI thread.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Clone)]
pub struct Api {
    pub base: String,
    client: reqwest::blocking::Client,
    generation: u64,
}

/// Bumped by every account switch; see `thread_generation`.
static GENERATION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static USED: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Starts a new generation: `Api`s made before this belong to the account switched away from.
pub fn next_generation() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// The generation of the `Api` this thread last called, if any. `with_app` drops work from a
/// thread whose answer came from an older generation, so one account's library never shows up
/// in another's.
pub fn thread_generation() -> Option<u64> {
    USED.with(Cell::get)
}

impl Api {
    pub fn new(base: String) -> Api {
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(60)).build().expect("HTTP client");
        Api { base, client, generation: generation() }
    }

    fn send(&self, req: reqwest::blocking::RequestBuilder) -> Result<String, String> {
        USED.with(|u| u.set(Some(self.generation)));
        let res = req.send().map_err(|_| format!("unreachable:{}", self.base))?;
        let status = res.status();
        let text = res.text().unwrap_or_default();
        // 404 stays recognisable (no lyrics, no catalogue match) whatever the body says.
        if status.as_u16() == 404 {
            return Err("status:404".into());
        }
        if !status.is_success() {
            let msg = serde_json::from_str::<shared::ApiError>(&text).map(|e| e.error).unwrap_or_else(|_| format!("status:{}", status.as_u16()));
            return Err(msg);
        }
        Ok(text)
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let text = self.send(self.client.get(format!("{}{path}", self.base)))?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    pub fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, String> {
        let text = self.send(self.client.post(format!("{}{path}", self.base)).json(body))?;
        note_write(path);
        serde_json::from_str(if text.is_empty() { "null" } else { &text }).map_err(|e| e.to_string())
    }

    pub fn put<B: Serialize>(&self, path: &str, body: &B) -> Result<(), String> {
        self.send(self.client.put(format!("{}{path}", self.base)).json(body)).map(|_| note_write(path))
    }

    /// Raw bytes with their content type (playlist covers).
    pub fn put_bytes(&self, path: &str, body: Vec<u8>, mime: &str) -> Result<(), String> {
        self.send(self.client.put(format!("{}{path}", self.base)).header("Content-Type", mime).body(body)).map(drop)
    }

    pub fn delete(&self, path: &str) -> Result<(), String> {
        self.send(self.client.delete(format!("{}{path}", self.base))).map(|_| note_write(path))
    }
}

static LIBRARY_WRITES: AtomicU64 = AtomicU64::new(0);

/// Counts successful changes to synced parts of the library, so sync can run soon after one.
pub fn library_writes() -> u64 {
    LIBRARY_WRITES.load(Ordering::Relaxed)
}

fn note_write(path: &str) {
    if ["/playlists", "/likes", "/hidden"].iter().any(|p| path.starts_with(p)) {
        LIBRARY_WRITES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Percent-encodes a query or path segment.
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// A thread that called the server before an account switch is marked as from before it.
    #[test]
    fn calls_carry_their_generation() {
        let old = super::Api::new("http://127.0.0.1:9".into());
        let seen = std::thread::spawn(move || {
            old.get::<serde_json::Value>("/x").ok();
            super::thread_generation()
        })
        .join()
        .unwrap();
        assert!(seen.is_some());
        super::next_generation();
        assert_ne!(seen, Some(super::generation()), "its replies are dropped after the switch");
        assert_eq!(std::thread::spawn(super::thread_generation).join().unwrap(), None, "threads that never called it are not");
    }

    #[test]
    fn encodes_reserved_and_unicode() {
        assert_eq!(super::enc("a b/č"), "a%20b%2F%C4%8D");
    }
}
