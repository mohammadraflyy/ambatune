//! In-app updates: the Tauri updater's latest.json, its minisign signature (same key as v0.4), and the
//! NSIS installer run in passive mode. Off until 2.0 GA (Settings::updates); the endpoint is configurable.

use std::path::PathBuf;

use base64::Engine as _;
use serde::Deserialize;

/// The public key from client/tauri.conf.json (base64 of the minisign public key file).
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEZGQTA4NTkxMEZDQjNERDUKUldUVlBjc1BrWVdnLzdMQ0dLY3F2L0ZQM09QQTdZN0V5RDh0WUkwNzAxTUp2UnZYdVZIWmoySE4K";
pub const DEFAULT_URL: &str = "https://github.com/mohammadraflyy/ambatune/releases/latest/download/latest.json";

#[derive(Deserialize)]
struct Latest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    platforms: std::collections::HashMap<String, Platform>,
}

#[derive(Deserialize)]
struct Platform {
    signature: String,
    url: String,
}

#[derive(Clone)]
pub struct Update {
    pub version: String,
    pub notes: String,
    url: String,
    signature: String,
}

/// "0.5.0-spike.1" -> [0, 5, 0]; pre-release tags sort below the release.
fn version_key(v: &str) -> (Vec<u64>, bool) {
    let v = v.trim_start_matches('v');
    let (core, pre) = v.split_once('-').map_or((v, false), |(c, _)| (c, true));
    (core.split('.').map(|p| p.parse().unwrap_or(0)).collect(), !pre)
}

pub fn newer(candidate: &str, current: &str) -> bool {
    version_key(candidate) > version_key(current)
}

pub fn check(client: &reqwest::blocking::Client, url: &str, current: &str) -> Result<Option<Update>, String> {
    let latest: Latest = client.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.json()).map_err(|e| e.to_string())?;
    if !newer(&latest.version, current) {
        return Ok(None);
    }
    let p = latest.platforms.get("windows-x86_64").ok_or("no Windows build in latest.json")?;
    Ok(Some(Update { version: latest.version, notes: latest.notes.unwrap_or_default(), url: p.url.clone(), signature: p.signature.clone() }))
}

/// Checks `data` against the base64-encoded minisign signature from latest.json.
pub fn verify(data: &[u8], signature_b64: &str) -> Result<(), String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let key_text = String::from_utf8(b64.decode(PUBKEY).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let key = minisign_verify::PublicKey::from_base64(key_text.lines().nth(1).ok_or("bad public key")?).map_err(|e| e.to_string())?;
    let sig_text = String::from_utf8(b64.decode(signature_b64.trim()).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let sig = minisign_verify::Signature::decode(&sig_text).map_err(|e| e.to_string())?;
    key.verify(data, &sig, false).map_err(|e| e.to_string())
}

/// Downloads and verifies the installer, then returns its path; the caller runs it and quits.
pub fn download(client: &reqwest::blocking::Client, update: &Update) -> Result<PathBuf, String> {
    let bytes = client.get(&update.url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).map_err(|e| e.to_string())?;
    verify(&bytes, &update.signature)?;
    let path = std::env::temp_dir().join(format!("Ambatune_{}_setup.exe", update.version));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Passive install (progress only, no questions), as tauri.conf.json's installMode "passive".
pub fn run_installer(path: &PathBuf) -> Result<(), String> {
    std::process::Command::new(path).arg("/P").spawn().map(drop).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("2.0.0", "2.0.0-beta.1"));
        assert!(!newer("0.4.1", "0.5.0-spike.1"));
        assert!(!newer("1.0.0", "1.0.0"));
    }

    #[test]
    fn rejects_bad_signatures() {
        assert!(verify(b"installer", "not base64!").is_err());
        let fake = base64::engine::general_purpose::STANDARD.encode("untrusted comment: x\nRWQ=\ntrusted comment: y\nAAA=\n");
        assert!(verify(b"installer", &fake).is_err());
    }

    #[test]
    fn public_key_decodes() {
        let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(PUBKEY).unwrap()).unwrap();
        assert!(minisign_verify::PublicKey::from_base64(text.lines().nth(1).unwrap()).is_ok());
    }
}
