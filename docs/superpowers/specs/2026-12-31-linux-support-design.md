# Linux support

Ambatune 2 runs on Linux, x86_64 and ARM64 (aarch64), with the same features as on Windows. Each
architecture ships as an AppImage that updates itself and as a Flatpak bundle.

Out of scope: 32-bit ARM, `.deb`, Windows on ARM, the legacy `client/` app, and a Flathub listing
(a separate submission with its own review; the manifest here is the starting point for it).

## Rules

- Windows behaviour does not change. Win32 code stays as it is behind `cfg(windows)`; the Linux code
  sits beside it behind the same function names. The Windows CI job must stay green.
- A desktop feature that is missing (tray, keyring, portal, media keys) never stops the app from
  starting or playing, and never leaves it running where the user cannot reach it.
- One Linux binary per architecture. AppImage and Flatpak package the same file; it detects Flatpak
  at run time from `$FLATPAK_ID`.

## Platform code (`app/`)

| Module | Linux implementation |
| --- | --- |
| `win.rs` | `xdg-open` for links, `arboard` (with `wayland-data-control`) for the clipboard, `rfd` (XDG portal) for file dialogs, a fixed 400 ms double click; the maximize fix and working-set trim do nothing |
| `single.rs` | lock file plus Unix socket in `$XDG_RUNTIME_DIR` (in Flatpak `$XDG_RUNTIME_DIR/app/$FLATPAK_ID`, which all instances share); the kernel releases the lock after a crash, so a stale socket never blocks a launch |
| `smtc.rs` | MPRIS through `souvlaki` with `use_zbus`, no window handle needed; also handles `Raise` and `Quit` |
| `google.rs` | Secret Service for the refresh token, `/dev/urandom` for random bytes |
| `i18n.rs`, `main.rs` | `LC_ALL`, `LC_MESSAGES`, `LANG`; `chrono` for the local hour; stderr redirected to `ambatune.log` with `dup2` |
| Folders | `$XDG_DATA_HOME/app.tunebox.desktop` for data and `runtime/`, `$XDG_CACHE_HOME/app.tunebox.desktop/thumbs` for covers, with the standard fallbacks under `$HOME`; Flatpak points these variables into its own sandbox |
| `runtime.rs` | tools chosen by OS and architecture |
| `updater.rs` | `linux-x86_64` or `linux-aarch64` from `latest.json`; in Flatpak it only announces the version and opens the release page |
| `build.rs` | the icon resource is embedded only for Windows targets |

yt-dlp and deno are downloaded on first launch as on Windows, from the Linux assets of the same
pinned versions, each with its own size and SHA-256 per architecture, and marked executable. They
cannot sit next to the exe because AppImage and Flatpak are both read-only there.

## Flatpak

- ID `io.github.mohammadraflyy.Ambatune`, on the current `org.freedesktop.Platform` runtime.
- Permissions: network, Wayland with X11 fallback, PulseAudio, `org.kde.StatusNotifierWatcher`,
  `org.freedesktop.secrets`, its own MPRIS name, and Discord's IPC socket. No home folder access;
  files are opened through the portal.
- A bundle file does not update itself, hence the release page link.

## Risks and how each is closed

| Risk | Handling | Check |
| --- | --- | --- |
| No tray (stock GNOME): closing would hide the app for good | On close, ask `org.kde.StatusNotifierWatcher` whether a host exists and our own item is registered. Only then hide. Otherwise, or on any error or a 500 ms timeout, minimize: music keeps playing and the window stays in the dock | Unit test of the decision; a run on a bus with no watcher |
| In Flatpak our tray item has no recognisable name | There, hide only if a host existed at startup and the same watcher still has one | Same unit test |
| Window hidden and the tray then disappears | Launching Ambatune again, or MPRIS `Raise`, shows the window | Second-launch test |
| A file dialog blocks the UI thread and the desktop reports "not responding" | Dialogs take a callback; on Linux they run on their own thread and the result returns through `with_app`. All `open_file` and `save_file` calls move to this form | Manual, GNOME and KDE |
| No portal installed | `rfd` falls back to `zenity`; if that is missing too, a toast says so | Run without a portal |
| No keyring, or it is locked | Sign-in fails with a message naming the keyring. The token is never written to disk in plain text; everything except Google sync works | Run without Secret Service |
| yt-dlp or deno outlives the app | Each run gets its own process group, killed on drop, plus a parent-death signal for crashes | Test that kills the parent and looks for survivors |
| Old distro lacks the glibc the binary needs | Build on Ubuntu 22.04 (glibc 2.35), the documented minimum for the AppImage | Start the AppImage on 22.04 and 24.04 in CI |
| ARM64 builds but fails when run | Native ARM64 CI runner, no cross-compiling or emulation; the same tests as x86_64, plus running the downloaded yt-dlp and deno | ARM64 CI job |
| AppImage without FUSE | Static AppImage runtime; the README documents `--appimage-extract-and-run` | CI starts it that way |
| An update breaks the installed app | Verify the minisign signature, write beside `$APPIMAGE`, `chmod +x`, then rename over it atomically. If the folder is not writable or `$APPIMAGE` is unset, open the release page | Unit test on a temporary folder |
| Adding Linux breaks updates on Windows | `latest.json` only gains `linux-x86_64` and `linux-aarch64`; the Windows entries keep their form. One final job writes it after every build succeeds, so a failed build publishes nothing | Test that parses the merged file for every platform |

## CI and release

- `ci.yml`: Ubuntu 22.04 jobs on x86_64 and ARM64 run clippy and the tests beside the Windows job,
  then start the app under Xvfb with a private D-Bus session and fail if it exits or writes
  `crash.log`.
- `release.yml`: Windows, Linux x86_64 and Linux ARM64 build in parallel. Each Linux job makes its
  AppImage and Flatpak bundle and starts both. A last job signs, writes `latest.json` and creates
  the release.

## Release gate

CI cannot prove how a real desktop shell behaves. The first Linux build is therefore a GitHub
pre-release, which `releases/latest` ignores, so no installed copy is offered it. Linux joins the
normal release after this list passes on GNOME (Wayland) and KDE Plasma, for AppImage and Flatpak,
and at least once on a real ARM64 desktop:

1. First launch downloads the tools; search and playback work.
2. Close and reopen, with and without a tray.
3. Media keys and the shell's media controls.
4. Open and save dialogs, copy link, open link.
5. Google sign-in, restart, still signed in.
6. Move, resize, maximize and minimize the frameless window.
7. AppImage: update to a newer test build. Flatpak: the release page opens.

If ARM64 hardware is not available, ARM64 stays a pre-release while x86_64 goes out.

## Order of work

1. App builds, runs and passes tests on Linux x86_64, with Windows still green.
2. AppImage and its updater.
3. ARM64.
4. Flatpak.
5. Release workflow, README and the site's download page.
