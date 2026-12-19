# Ambatune

A desktop music player for Windows that plays audio from YouTube. It is a Tauri app (`client/`) with a small local server (`server/`) that uses [yt-dlp](https://github.com/yt-dlp/yt-dlp) to search and stream.

Ambatune is a personal hobby project. Streaming from YouTube this way is against YouTube's Terms of Service; use it for personal listening only, at your own risk. It is not affiliated with YouTube or Google.

## Download

Get `Ambatune_<version>_x64-setup.exe` from the [latest release](https://github.com/mohammadraflyy/ambatune/releases/latest) and run it. It installs for the current user only, so no admin rights are needed. The installer includes the server, yt-dlp and Deno (the JavaScript runtime yt-dlp needs for YouTube).

## Updates

Ambatune checks for a new version 10 seconds after launch and every 6 hours, and shows a banner when one is out. You can also check from Settings, under Updates. Updates are signed and installed in place, then the app restarts. The bundled yt-dlp updates itself when the server starts.

## Development

Requirements: Rust (stable), Node.js 22+, and yt-dlp on `PATH`.

```sh
cargo run --release -p server   # serves http://127.0.0.1:7878, keeps ambatune.db in the current folder
cargo run -p client             # the app; it uses the running server instead of starting its own
```

Without a bundled server, the server uses `yt-dlp` from `PATH` and `node` as the JavaScript runtime. It reads `AMBATUNE_DATA_DIR`, `AMBATUNE_YTDLP`, `AMBATUNE_JS_RUNTIME` and `AMBATUNE_PORT` when they are set.

To build the installer locally (the private key is in `~/.tauri/ambatune.key`):

```powershell
./scripts/prepare-bundle.ps1    # builds the server, downloads yt-dlp and deno with SHA256 checks
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~/.tauri/ambatune.key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = Get-Content ~/.tauri/ambatune.password -Raw
cd client; npx @tauri-apps/cli@2.13.1 build --config tauri.release.json
```

## Releasing

```powershell
./scripts/bump-version.ps1 0.2.0
git commit -am "chore: release v0.2.0"
git tag v0.2.0
git push origin master v0.2.0
```

The `Release` workflow builds the installer, signs it, and publishes a GitHub release with `latest.json`, which installed apps use to find the update.
