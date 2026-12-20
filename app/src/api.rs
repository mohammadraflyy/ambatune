//! Blocking calls to the local server; always made from worker threads, never the UI thread.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Clone)]
pub struct Api {
    pub base: String,
    client: reqwest::blocking::Client,
}

impl Api {
    pub fn new(base: String) -> Api {
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(60)).build().expect("HTTP client");
        Api { base, client }
    }

    fn send(&self, req: reqwest::blocking::RequestBuilder) -> Result<String, String> {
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
        serde_json::from_str(if text.is_empty() { "null" } else { &text }).map_err(|e| e.to_string())
    }

    pub fn put<B: Serialize>(&self, path: &str, body: &B) -> Result<(), String> {
        self.send(self.client.put(format!("{}{path}", self.base)).json(body)).map(drop)
    }

    /// Raw bytes with their content type (playlist covers).
    pub fn put_bytes(&self, path: &str, body: Vec<u8>, mime: &str) -> Result<(), String> {
        self.send(self.client.put(format!("{}{path}", self.base)).header("Content-Type", mime).body(body)).map(drop)
    }

    pub fn delete(&self, path: &str) -> Result<(), String> {
        self.send(self.client.delete(format!("{}{path}", self.base))).map(drop)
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
    #[test]
    fn encodes_reserved_and_unicode() {
        assert_eq!(super::enc("a b/č"), "a%20b%2F%C4%8D");
    }
}
