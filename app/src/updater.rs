//! In-app updates: the Tauri updater's latest.json, its minisign signature (same key as v0.4), and the
//! NSIS installer run in passive mode, or on Linux the AppImage swapped in place. Settings::updates turns the automatic checks off; the endpoint
//! is configurable (Settings::update_url).

use std::path::PathBuf;

use base64::Engine as _;
use serde::Deserialize;

/// The public key from client/tauri.conf.json (base64 of the minisign public key file).
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEZGQTA4NTkxMEZDQjNERDUKUldUVlBjc1BrWVdnLzdMQ0dLY3F2L0ZQM09QQTdZN0V5RDh0WUkwNzAxTUp2UnZYdVZIWmoySE4K";
pub const RELEASES_URL: &str = "https://github.com/mohammadraflyy/ambatune/releases";
pub const DEFAULT_URL: &str = "https://github.com/mohammadraflyy/ambatune/releases/latest/download/latest.json";

/// This build's key in latest.json.
#[cfg(windows)]
const PLATFORM: &str = "windows-x86_64";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const PLATFORM: &str = "linux-x86_64";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const PLATFORM: &str = "linux-aarch64";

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
    update_for(latest, PLATFORM)
}

fn update_for(mut latest: Latest, platform: &str) -> Result<Option<Update>, String> {
    match latest.platforms.remove(platform) {
        Some(p) => Ok(Some(Update { version: latest.version, notes: latest.notes.unwrap_or_default(), url: p.url, signature: p.signature })),
        None if platform == "windows-x86_64" => Err("no Windows build in latest.json".into()),
        // Releases without a Linux build are normal: nothing to update to.
        None => Ok(None),
    }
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

/// Downloads and verifies the installer, reporting (bytes so far, total), then returns its path;
/// the caller runs it and quits.
pub fn download(client: &reqwest::blocking::Client, update: &Update, progress: impl Fn(u64, Option<u64>)) -> Result<PathBuf, String> {
    use std::io::Read;
    let mut res = client.get(&update.url).send().and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let total = res.content_length();
    let mut bytes = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = res.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        progress(bytes.len() as u64, total);
    }
    verify(&bytes, &update.signature)?;
    #[cfg(windows)]
    let path = std::env::temp_dir().join(format!("Ambatune_{}_setup.exe", update.version));
    // Beside the running AppImage, so replacing it is a rename on one filesystem.
    #[cfg(target_os = "linux")]
    let path = appimage().ok_or("not running from an AppImage")?.with_extension("update");
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// This app's own AppImage file. The variables are inherited, so an AppImage that launched us (a
/// terminal, say) sets them too: only trust them when this exe runs from that mount.
#[cfg(target_os = "linux")]
fn appimage() -> Option<PathBuf> {
    let mount = std::env::var_os("APPDIR")?;
    let exe = std::env::current_exe().ok()?;
    exe.starts_with(mount).then(|| std::env::var_os("APPIMAGE").map(PathBuf::from))?
}

/// False when the update has to be fetched by hand: a Flatpak, a bare binary, or an AppImage in a
/// folder this user can't write to.
#[cfg(target_os = "linux")]
pub fn can_install() -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Some(dir) = appimage().and_then(|p| std::ffi::CString::new(p.parent()?.as_os_str().as_bytes()).ok()) else { return false };
    // SAFETY: `dir` is NUL-terminated and outlives the call.
    unsafe { libc::access(dir.as_ptr(), libc::W_OK) == 0 }
}

#[cfg(windows)]
pub fn can_install() -> bool {
    true
}

/// Puts the new AppImage in place of the running one and starts it once this process has ended
/// (until then the single-instance lock would turn it away).
#[cfg(target_os = "linux")]
pub fn run_installer(path: &PathBuf) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let target = appimage().ok_or("not running from an AppImage")?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    std::fs::rename(path, &target).map_err(|e| e.to_string())?;
    std::process::Command::new("sh")
        .args(["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$0\""])
        .arg(&target)
        .arg(std::process::id().to_string())
        .current_dir("/")
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

/// Passive install (progress only, no questions) as tauri.conf.json's installMode "passive"; /R starts
/// the new version when it's done.
#[cfg(windows)]
pub fn run_installer(path: &PathBuf) -> Result<(), String> {
    std::process::Command::new(path).args(["/P", "/R"]).spawn().map(drop).map_err(|e| e.to_string())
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
    fn picks_this_platforms_build() {
        let latest = |keys: &[&str]| -> Latest {
            let platforms: Vec<String> = keys.iter().map(|k| format!(r#""{k}":{{"signature":"s","url":"https://x/{k}"}}"#)).collect();
            serde_json::from_str(&format!(r#"{{"version":"9.0.0","platforms":{{{}}}}}"#, platforms.join(","))).unwrap()
        };
        let all = ["windows-x86_64", "linux-x86_64", "linux-aarch64"];
        for key in all {
            assert_eq!(update_for(latest(&all), key).unwrap().unwrap().url, format!("https://x/{key}"));
        }
        assert!(update_for(latest(&all[..1]), "linux-x86_64").unwrap().is_none());
        assert!(update_for(latest(&all[..1]), "linux-aarch64").unwrap().is_none());
        assert!(update_for(latest(&all[1..]), "windows-x86_64").is_err());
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
