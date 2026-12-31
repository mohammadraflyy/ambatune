# Ambatune

A desktop music player for Windows and Linux (beta) that plays audio from YouTube. Version 2 is a native Rust app (`app/`, UI in [Slint](https://slint.dev)) with its own audio engine (`audio/`) and a small local server (`server/`, running inside the app) that uses [yt-dlp](https://github.com/yt-dlp/yt-dlp) to search and stream. The 0.x Tauri app stays in `client/` as the rollback build.

Ambatune is a personal hobby project. Streaming from YouTube this way is against YouTube's Terms of Service; use it for personal listening only, at your own risk. It is not affiliated with YouTube or Google.

## Download

Get `Ambatune_<version>_x64-setup.exe` from the [latest release](https://github.com/mohammadraflyy/ambatune/releases/latest) and run it. It installs for the current user only, so no admin rights are needed. On first start the app downloads yt-dlp and Deno (the JavaScript runtime yt-dlp needs for YouTube).

### Linux (beta)

Linux builds are on the [releases page](https://github.com/mohammadraflyy/ambatune/releases), marked as pre-releases, for x86_64 and ARM64 (`aarch64`):

- **AppImage**: `chmod +x Ambatune_*.AppImage`, then run it. Needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36). Without FUSE, start it with `--appimage-extract-and-run`. It updates itself.
- **Flatpak**: `flatpak install --user ./Ambatune_*.flatpak`. It announces new versions and opens the releases page; install the new file the same way.

The library is in `~/.local/share/app.tunebox.desktop` (Flatpak: under `~/.var/app/io.github.mohammadraflyy.Ambatune/data`). Google sync needs a keyring such as GNOME Keyring or KWallet. Without a system tray, for example on stock GNOME, the close button minimizes the window instead of hiding it.

Coming from 0.x: the update installs over the old app in the same folder. Your library (playlists, likes, downloads, history) stays where it is, and on the first start version 2 copies your 0.x settings (theme, accent, language, playback, sound and layout choices, the queue) into `settings.json` next to the library.

## Updates

Ambatune checks for a new version 10 seconds after launch and every 6 hours, and shows a banner when one is out. You can also check from Settings, under Updates, where automatic checks can be turned off. Updates are signed and installed in place, then the app restarts. The bundled yt-dlp updates itself when the server starts.

## Development

Requirements: Rust (stable), CMake (the audio engine builds libopus), Node.js 22+ (for signing), and yt-dlp on `PATH`.

```sh
cargo run -p app                # the app, with the server inside it
cargo run --release -p server   # optional: a standalone server on http://127.0.0.1:7878 (ambatune.db in the current folder)
```

The app runs the server on its own thread, on port 7878 when it is free. When an Ambatune server already answers on 7878 (a standalone `cargo run -p server`, or the 0.x app), the app uses that one instead of starting its own, which is how to debug the server separately. The standalone server uses `yt-dlp` from `PATH` and `node` as the JavaScript runtime, and reads `AMBATUNE_DATA_DIR`, `AMBATUNE_YTDLP`, `AMBATUNE_JS_RUNTIME` and `AMBATUNE_PORT` when they are set. The app reads `AMBATUNE_DATA_DIR` too (for `settings.json`), and `AMBATUNE_RENDERER` (`software` by default).

To build the installer locally (the private key is in `~/.tauri/ambatune.key`; NSIS's `makensis` must be installed):

```powershell
cargo build --release -p app
./scripts/prepare-bundle.ps1    # also fetches yt-dlp and deno with SHA256 checks
./scripts/build-installer.ps1   # target/installer: setup exe, .sig and latest.json
```

### Legacy 0.x client

The Tauri client is kept for rollback. To build its installer:

```powershell
./scripts/prepare-bundle.ps1
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~/.tauri/ambatune.key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = Get-Content ~/.tauri/ambatune.password -Raw
cd client; npx @tauri-apps/cli@2.13.1 build --config tauri.release.json
```

Installing a 0.x build over version 2 rolls back; the library is unchanged between them.

## Releasing

```powershell
./scripts/bump-version.ps1 2.0.1
git commit -am "chore: release v2.0.1"
git tag v2.0.1
git push origin master v2.0.1
```

A version with a suffix, like `2.1.0-beta.1`, is published as a pre-release, which installed apps are not offered.

The `Release` workflow builds the app for Windows and Linux, packs and signs the installer and the AppImages, and publishes a GitHub release with `latest.json`, which installed apps (0.x and 2.x) use to find the update.
