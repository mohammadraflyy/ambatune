//! yt-dlp and deno are not in the installer: the first launch downloads them into runtime\ next to
//! the exe (the install folder, which the installer leaves alone on update; on Linux the data
//! folder), checked against the pins below. Bump them together with scripts/prepare-bundle.ps1.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// `prepare`'s error when no connection could be made at all.
pub const OFFLINE: &str = "offline";

pub const YTDLP: &str = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
pub const DENO: &str = if cfg!(windows) { "deno.exe" } else { "deno" };

struct Tool {
    exe: &'static str,
    url: &'static str,
    sha256: &'static str,
    /// Bytes of the download, for the progress total.
    size: u64,
    /// deno's size, so a different (older or truncated) deno.exe is replaced. None for yt-dlp,
    /// which replaces itself on `yt-dlp -U`.
    exe_size: Option<u64>,
    /// The download is a zip holding `exe`.
    zipped: bool,
}

#[cfg(windows)]
const TOOLS: [Tool; 2] = [
    Tool {
        exe: YTDLP,
        url: "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe",
        sha256: "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6",
        size: 23_676_803,
        exe_size: None,
        zipped: false,
    },
    Tool {
        exe: DENO,
        url: "https://github.com/denoland/deno/releases/download/v2.9.9/deno-x86_64-pc-windows-msvc.zip",
        sha256: "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade",
        size: 44_360_302,
        exe_size: Some(101_419_296),
        zipped: true,
    },
];

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const TOOLS: [Tool; 2] = [
    Tool {
        exe: YTDLP,
        url: "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_linux",
        sha256: "57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a",
        size: 41_443_808,
        exe_size: None,
        zipped: false,
    },
    Tool {
        exe: DENO,
        url: "https://github.com/denoland/deno/releases/download/v2.9.9/deno-x86_64-unknown-linux-gnu.zip",
        sha256: "96d071a7efe3104f3aab665ea4cfd7be8268a9b0e1ecdb4648b0108da91dd909",
        size: 43_134_427,
        exe_size: Some(99_346_168),
        zipped: true,
    },
];

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const TOOLS: [Tool; 2] = [
    Tool {
        exe: YTDLP,
        url: "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_linux_aarch64",
        sha256: "13bfe554bc33a4c476a57f95484ddc3003a67d57381002ce2193005b84cbb81a",
        size: 40_853_744,
        exe_size: None,
        zipped: false,
    },
    Tool {
        exe: DENO,
        url: "https://github.com/denoland/deno/releases/download/v2.9.9/deno-aarch64-unknown-linux-gnu.zip",
        sha256: "038787cef2029b4c8260abfea17bbfd7b7af2d62e023d4d629d0006848c36df1",
        size: 40_977_444,
        exe_size: Some(87_971_176),
        zipped: true,
    },
];

/// AMBATUNE_RESOURCES overrides it for dev runs (client/resources).
pub fn dir(exe_dir: &Path) -> PathBuf {
    std::env::var_os("AMBATUNE_RESOURCES").map_or_else(|| exe_dir.join("runtime"), Into::into)
}

fn present(dir: &Path, t: &Tool) -> bool {
    std::fs::metadata(dir.join(t.exe)).is_ok_and(|m| t.exe_size.map_or(m.len() > 0, |n| m.len() == n))
}

/// Moves the copies v2.0.0 and v0.x installed next to the exe into `dir`, then downloads what is
/// still missing, reporting (bytes so far, bytes in total). Ok once both tools are in `dir`.
pub fn prepare(exe_dir: &Path, dir: &Path, progress: impl Fn(u64, u64)) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for t in &TOOLS {
        let old = exe_dir.join(t.exe);
        if !present(dir, t) && old.exists() {
            // A failed move (file in use) just means a download below.
            std::fs::rename(&old, dir.join(t.exe)).ok();
        }
    }
    let missing: Vec<&Tool> = TOOLS.iter().filter(|t| !present(dir, t)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let total = missing.iter().map(|t| t.size).sum();
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let mut done = 0;
    progress(done, total);
    for t in missing {
        fetch(&client, t, dir, |n| progress(done + n, total))?;
        done += t.size;
    }
    Ok(())
}

fn fetch(client: &reqwest::blocking::Client, t: &Tool, dir: &Path, progress: impl Fn(u64)) -> Result<(), String> {
    let net = |e: reqwest::Error| if e.is_connect() { OFFLINE.to_string() } else { e.to_string() };
    let mut res = client.get(t.url).send().and_then(|r| r.error_for_status()).map_err(net)?;
    let download = dir.join(format!("{}.download", t.exe));
    let mut file = File::create(&download).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut got = 0;
    loop {
        let n = res.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        progress(got);
    }
    drop(file);
    let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual != t.sha256 {
        std::fs::remove_file(&download).ok();
        return Err(format!("{} failed its checksum", t.exe));
    }
    let exe = dir.join(t.exe);
    if t.zipped {
        let res = unzip(&download, t.exe, &exe);
        std::fs::remove_file(&download).ok();
        res
    } else {
        #[cfg(target_os = "linux")]
        make_executable(&download)?;
        std::fs::rename(&download, &exe).map_err(|e| e.to_string())
    }
}

/// Done before the rename to the final name, so a tool is never there but not runnable.
#[cfg(target_os = "linux")]
fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

/// Extracts `name` from the zip at `zip` to `dest`, through a temporary file so a cut-off extract
/// never passes for the tool.
fn unzip(zip: &Path, name: &str, dest: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(File::open(zip).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut entry = archive.by_name(name).map_err(|e| e.to_string())?;
    let tmp = dest.with_extension("extract");
    let mut out = File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    drop(out);
    #[cfg(target_os = "linux")]
    make_executable(&tmp)?;
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adopts_bundled_copies_without_downloading() {
        let root = std::env::temp_dir().join(format!("ambatune-runtime-test-{}", std::process::id()));
        let rt = root.join("runtime");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(YTDLP), b"yt").unwrap();
        let deno = File::create(root.join(DENO)).unwrap();
        deno.set_len(TOOLS[1].exe_size.unwrap()).unwrap();
        drop(deno);
        prepare(&root, &rt, |_, _| panic!("nothing should download")).unwrap();
        assert!(rt.join(YTDLP).exists() && rt.join(DENO).exists());
        assert!(!root.join(YTDLP).exists() && !root.join(DENO).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_short_deno_is_not_present() {
        let root = std::env::temp_dir().join(format!("ambatune-runtime-short-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(DENO), b"cut off").unwrap();
        assert!(!present(&root, &TOOLS[1]));
        std::fs::write(root.join(YTDLP), b"updated").unwrap();
        assert!(present(&root, &TOOLS[0]));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
