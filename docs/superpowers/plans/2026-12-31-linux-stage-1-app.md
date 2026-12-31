# Linux stage 1: the app builds, runs and passes tests

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task by task.

**Goal:** `ambatune-v2` compiles, passes clippy and tests, starts and plays on Linux x86_64, with Windows unchanged.

**Architecture:** Each Windows-only module gets a Linux file with the same function names, chosen with
`cfg_attr(path)` in `main.rs`. Small single uses are split with `cfg` in place.

**Tech Stack:** Rust 2024, Slint 1.19 (winit, software renderer), zbus 5, souvlaki, rfd, arboard, secret-service, libc.

Spec: `docs/superpowers/specs/2026-12-31-linux-support-design.md`. Stages 2 to 5 (AppImage and updater,
ARM64, Flatpak, release workflow) get their own plans once this one passes.

## Global constraints

- Win32 code keeps its behaviour. Windows clippy (`-D warnings`) and tests stay green.
- A missing tray, keyring, portal or media-key service never stops the app from starting or playing.
- The refresh token is never written to disk in plain text.
- New dependencies go under `[target.'cfg(target_os = "linux")'.dependencies]`.
- Verify every crate API in its source or docs before using it. No swallowed errors: log with `eprintln!`.
- Do not commit; the user has not asked for commits.

## Commands

Windows, from the repo root:

    cargo clippy -p server -p shared -p audio -p app --all-targets -- -D warnings
    cargo test -p server -p shared -p audio -p app

Linux, from Git Bash (separate target folder on the Linux disk, so the two builds never mix):

    MSYS_NO_PATHCONV=1 wsl -d Ubuntu -- bash /mnt/c/Users/USER/AppData/Local/Temp/ambatune-linux.sh cargo clippy ...

where that script sets `MAMBA_ROOT_PREFIX=~/ambatune-toolchain/mamba` and
`CARGO_TARGET_DIR=~/ambatune-target`, changes to `/mnt/c/Work/ambatune` and runs its arguments through
`micromamba run -n dev`.

### Task 1: Compile gates, folders, locale, log

**Files:** `app/Cargo.toml`, `app/build.rs`, `app/src/main.rs`, `app/src/i18n.rs`, `app/src/migrate.rs`

- [ ] `build.rs`: call `embed_resource::compile` only when `CARGO_CFG_TARGET_OS` is `windows`.
- [ ] `souvlaki`: `default-features = false, features = ["use_zbus"]`.
- [ ] `main.rs`: `data_dir` and `thumb_dir` use one helper on Linux:

```rust
/// An XDG base folder; the spec says to ignore a relative value.
#[cfg(target_os = "linux")]
fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("HOME is set")).join(fallback))
        .join("app.tunebox.desktop")
}
```

  `XDG_DATA_HOME` falls back to `.local/share`, `XDG_CACHE_HOME` to `.cache`. `tools_dir` is
  `runtime::dir(&data_dir())` on Linux. Create the data folder before the crash hook, the
  single-instance claim and the log need it.
- [ ] `chrono_hour`: on Linux `chrono::Local::now().hour()`; add chrono's `clock` feature for Linux only.
- [ ] `log_to_file`: same rotation and header; on Linux `libc::dup2(file, 2)`.
- [ ] `Lang::system`: on Linux the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG`; Indonesian when it
  is `id` or starts with `id_`, `id.` or `id@`. Put the choice in a function that takes the string and test
  `id_ID.UTF-8`, `id`, `en_US.UTF-8`, `C` and an empty value.
- [ ] `motion_system` becomes "Follow system" / "Ikuti sistem" on both systems; it is the one shared text changed.

### Task 2: `win.rs` and file dialogs

**Files:** create `app/src/linux.rs`; modify `app/src/win.rs`, `main.rs`, `library.rs`, `prefs.rs`

**Produces**, in both files:

```rust
pub fn open_file(owner: &slint::Window, filter: &[(&str, &str)], then: impl FnOnce(&mut App, PathBuf) + Send + 'static);
pub fn save_file(owner: &slint::Window, name: &str, filter: &[(&str, &str)], then: impl FnOnce(&mut App, PathBuf) + Send + 'static);
/// False when hiding the window could leave no way back to it.
pub fn tray_ready() -> bool; // Windows: true
```

- [ ] `main.rs`: `#[cfg_attr(target_os = "linux", path = "linux.rs")] mod win;`
- [ ] Windows: the dialog stays modal and synchronous; on a choice it calls `with_app(move |a| then(a, path))`.
- [ ] Linux: `rfd` with the XDG portal backend, on its own thread, result through `with_app`. Patterns like
  `*.png;*.jpg` become extensions. A cancelled dialog does nothing. If neither the portal nor `zenity` is
  available, show a toast (new string `dialog_missing`, English and Indonesian).
- [ ] Move all five callers to the callback form. `edit_choose_cover` remembers the playlist id and ignores
  the result if `self.edit` is now another playlist or closed. `export_playlist` keeps the tracks it
  captured. `pick_bg_image` and `import_playlist_file` ignore the result after an account switch
  (compare `api::generation()`).
- [ ] `open_url`: `xdg-open` with null stdio, reaped on a thread. `copy_text`: one `arboard::Clipboard` kept
  for the life of the process, because on Linux the owner serves the contents.
- [ ] `ClickTimer` with 400 ms; `fix_maximize`, `trim_working_set` do nothing; `animations_off` is false.
- [ ] `tray_ready`: over the session bus, `org.kde.StatusNotifierWatcher` must report
  `IsStatusNotifierHostRegistered`, and one entry of `RegisteredStatusNotifierItems` must belong to this
  process: take the bus name before any `/` or `@` and compare `GetConnectionUnixProcessID` with our pid.
  (Names differ between watchers, so do not match on the name.) Run it on a thread and wait at most 500 ms;
  a timeout or any error is false. Keep the decision in a pure function and test: no watcher, no host, host
  without our item, host with our item.
- [ ] `App::close`: hide only if `win::tray_ready()`, otherwise `set_minimized(true)` with `visible` unchanged.

### Task 3: Single instance

**Files:** create `app/src/single_linux.rs`; modify `main.rs` (same `cfg_attr(path)` form)

**Produces:** `pub fn claim(name: &str, on_show: impl Fn() + Send + 'static) -> bool`

- [ ] Folder: `$XDG_RUNTIME_DIR`, plus `app/$FLATPAK_ID` in Flatpak; without `XDG_RUNTIME_DIR`, the data folder.
- [ ] Take `File::try_lock` on `<name>.lock` and keep it open for the life of the process. Held elsewhere:
  connect to `<name>.sock` and return false. Taken: remove a stale socket, bind, and call `on_show` per
  connection on a thread. Any other error: log it and return true, so the app still starts.
- [ ] Test in a temporary folder through an inner function that takes the folder: the second claim is false
  and triggers `on_show`; after the lock is released a leftover socket file does not block a new claim.

### Task 4: Media controls

**Files:** `app/src/smtc.rs`, `app/src/main.rs`

- [ ] On Linux `hwnd: None` and no window lookup. Windows path unchanged.
- [ ] Event pump: `Raise` calls `a.show()`; `Quit` calls `slint::quit_event_loop()`.
- [ ] Without a session bus `Smtc::new` must return an error quickly and never panic. Check souvlaki's zbus
  code: if attaching only fails on its own thread, or can panic there, test the bus first.

### Task 5: Credentials and random bytes

**Files:** `app/src/google.rs`; create `app/src/credential_linux.rs`

**Produces:** `write(target, user, secret) -> Result<(), String>`, `read(target) -> Option<(String, String)>`, `delete(target)`

- [ ] `random_bytes` on Linux: `read_exact` from `/dev/urandom`.
- [ ] Secret Service through the `secret-service` crate (blocking API, encrypted session). Attributes:
  `application=ambatune`, `target=<target>`, `user=<user>`.
- [ ] `write` may show the keyring's unlock prompt; it runs on the sign-in thread. `read` is called on the UI
  thread (`account.rs:87`, `:108`, `:388`, `:431`), so it never prompts: a locked item is `None` with a log line, and
  the whole call is limited to 2 s on a helper thread.
- [ ] `write` errors name the keyring: "No system keyring (GNOME Keyring or KWallet) answered: ...".
- [ ] The two existing tests that need a real store skip on Linux with a printed reason when no Secret
  Service answers.

### Task 6: Tools and process clean-up

**Files:** `app/src/runtime.rs`, `app/src/backend.rs`, `server/src/ytdlp.rs`, `server/Cargo.toml`

- [ ] `pub const YTDLP` and `pub const DENO` hold the file names (`.exe` only on Windows); `backend.rs` and the
  tests use them. `TOOLS` per target, same versions as Windows:

| Target | File | Asset | SHA-256 | Download | Unpacked |
| --- | --- | --- | --- | --- | --- |
| x86_64 | `yt-dlp` | `yt-dlp_linux` | `57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a` | 41443808 | |
| x86_64 | `deno` | `deno-x86_64-unknown-linux-gnu.zip` | `96d071a7efe3104f3aab665ea4cfd7be8268a9b0e1ecdb4648b0108da91dd909` | 43134427 | 99346168 |
| aarch64 | `yt-dlp` | `yt-dlp_linux_aarch64` | `13bfe554bc33a4c476a57f95484ddc3003a67d57381002ce2193005b84cbb81a` | 40853744 | |
| aarch64 | `deno` | `deno-aarch64-unknown-linux-gnu.zip` | `038787cef2029b4c8260abfea17bbfd7b7af2d62e023d4d629d0006848c36df1` | 40977444 | 87971176 |

- [ ] Set mode 0755 on the temporary file before the rename, so a tool is never present but not executable.
- [ ] `command()` on Linux: `process_group(0)` and, in `pre_exec`, `prctl(PR_SET_PDEATHSIG, SIGTERM)` followed
  by a check that the parent is still ours. The signal fires when the spawning thread ends, so confirm yt-dlp
  is only ever spawned from the runtime's worker threads (no `block_in_place` or `spawn_blocking` today).
- [ ] `KillTree::drop` on Linux: `libc::kill(-pid, SIGKILL)`; ignore only `ESRCH`.
- [ ] Linux test: a shell child that starts its own `sleep` child; dropping the guard ends both.

### Task 7: Updater on Linux

**Files:** `app/src/updater.rs`, `app/src/prefs.rs`

- [ ] Until stage 2 there is no Linux package: `check` looks up `linux-x86_64` or `linux-aarch64`, and a
  `latest.json` without that key means "no update" instead of an error. The Windows lookup is unchanged.
- [ ] Test both keys and the missing key with a JSON string.

### Task 8: Verify

- [ ] Clippy and tests on Windows and Linux with the commands above.
- [ ] Linux run under WSLg with a temporary `AMBATUNE_DATA_DIR`: window appears, tools download, a search
  returns results, a song plays and its position advances, no `crash.log`.
- [ ] Close without a tray watcher: the process stays alive and the window is minimized, not hidden.
- [ ] A second launch exits with code 0 and the first one shows its window.
- [ ] Start with `DBUS_SESSION_BUS_ADDRESS` pointing nowhere: the app still starts.
- [ ] `kill -9` the app during a search: no yt-dlp or deno is left after a few seconds.
