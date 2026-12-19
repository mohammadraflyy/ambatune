# Ambatune v2: native UI plan

Status: proposal (Dec 2026), not started. Scope: replace the Tauri/WebView2 client with a native Rust client; the server stays as is.

## Key facts
- Task Manager's default Memory column already shows ~133 MB private for v0.3 (the 447 MB working set is mostly shared Chromium pages). A native UI realistically reaches ~35-70 MB private visible; the spike must prove it.
- Audio is the real project: dropping the WebView drops `<audio>`, Web Audio and `navigator.mediaSession`; all must be rebuilt in Rust.
- UI to port: ~5.7k lines (app.js 2,673, styles.css 850, index.html 226, i18n.js 695) plus feature modules. Estimate ~18 weeks (±30%).

## 1. Framework
Recommendation: **Slint** (stable 1.x, virtualized `ListView`, declarative easing animations for the lyrics scroll, AccessKit, CSS-like styling, live preview), software renderer first, femtovg as the measured alternative. Runner-up: iced (MIT): no built-in virtual list or AccessKit, pre-1.0 churn. GPUI is GPU-only with no a11y; egui can't reach the polish; Freya/Blitz, Xilem, makepad are too early.

License: the repo has no LICENSE. Either license Ambatune GPLv3 and use Slint under GPLv3, or use Slint Royalty-free 2.0 with attribution in Settings > About. Re-check slint.dev terms before GA.

Thumbnail RAM rule: decode and downscale to display size, byte-capped in-memory LRU (~24 MB) flushed on hide, original bytes in a disk cache.

## 2. Audio engine (highest risk)
Per deck: HTTP Range source from the local server (progressive in-memory buffer, sparse range map for seeks) -> demux (Symphonia MKV/WebM, ISO-MP4) -> decode (AAC native; Opus via `symphonia-adapter-libopus`, bundled libopus in CI) -> resample (rubato for 44.1 kHz AAC) -> deck gain/fade -> mixer -> DSP -> cpal WASAPI shared.
- Crossfade/gapless: two decks mixed in one callback, equal-power fades, next deck pre-decoded ~2 s ahead; honour Opus pre-skip.
- DSP (hand-rolled, unit-tested): 6-band RBJ biquad EQ, low-shelf bass, M/S spatial, Bauer crossfeed, compressor + lookahead limiter; "off" = bypass.
- Threads: lock-free real-time callback, a decoder thread per deck, crossbeam channels, position events ~10 Hz.
- Exclusive WASAPI: no audible gain for lossy sources; defer.
- Fallback if the spike fails: libmpv (~30 MB, lavfi filters cover the DSP).
- Spike `audio-probe`: play itag 251 and 140, seek 10/50/90 %, gapless test, 8 s crossfade, EQ/limiter vs bypass, measure CPU/RSS.

## 3. OS integration
- SMTC media keys/overlay via the `windows` crate (`ISystemMediaTransportControlsInterop::GetForWindow`), or `souvlaki` if it supports the timeline.
- Tray: `tray-icon` + `muda` (same crates Tauri uses). Single instance: named mutex + message to the running window.
- Discord RPC code moves over unchanged. Sidecar spawn ported to `std::process` + Job Object (keep the sidecar for 2.0; in-process later).
- Updater: same `latest.json`, download installer, verify the minisign signature with the existing public key (`minisign-verify`), run installer `/P`.
- Installer: keep per-user NSIS (cargo-packager or a hand-written .nsi) installing over the same dir and Uninstall key, accepting the Tauri updater's args.
- File dialog: `rfd`. Custom title bar via winit; Snap Layouts hover may need `WM_NCHITTEST` work.

## 4. Architecture
`shared/` (exists), `server/` (unchanged), `audio/` (engine lib + probe), `app/` (Slint UI: api, state, os/{smtc,tray,single,discord,sidecar,updater}, thumbs, settings), `client/` kept until GA. Slint event loop on the main thread, tokio on a background thread, results via `upgrade_in_event_loop`. Theme tokens ported 1:1 from `styles.css`; i18n via Slint `@tr()` translations converted from `i18n.js`; settings in `%APPDATA%\app.tunebox.desktop\settings.json`.

## 5. User migration (v0.x to v2.0)
1. Bridge release 0.4.x: UI writes all localStorage settings to `settings.json` next to the DB; soak at least 3 weeks.
2. v2 first launch reads `settings.json`, else best-effort WebView2 LevelDB, else defaults. The DB is untouched.
3. Same data dir (`AMBATUNE_DATA_DIR`), same install dir, same sidecar names; install-over tested in a clean VM.
4. Delete `EBWebView` only after the 3rd successful v2 launch. No DB schema migration in 2.0.0, so reinstalling the last 0.x is a working rollback.
5. Beta channel: rolling `beta` prerelease with its own `latest.json`; stable stays on 0.x until GA.

## 6. Roadmap (one developer + agents, ±30 %)
| Phase | Weeks | Content |
|---|---|---|
| Spike | 3 | audio-probe; Slint shell (title bar, sidebar, Home with real thumbnails, 2,000-row table, lyrics scroll, themes); RAM/CPU script; signed install-over proof; SMTC + tray |
| M1 core parity | 6 | sidecar, API, Home, search, lists, player bar, queue, lyrics, likes, crossfade, SMTC, tray, Discord, settings + migration |
| M2 full parity | 4-5 | settings dialog, enhancer + EQ, stats, import, downloads, playlist edit, hidden, share, sleep timer, mini player, shortcuts, menus, drag reorder, i18n |
| Beta | 3-4 | bridge 0.4, beta channel, a11y and perf passes, crash capture |
| GA | 1 | 2.0.0 stable, remove `client/` |

Targets (client tree, excluding server), baseline v0.3 / gate / target: Home idle WS 447 / <= 220 / < 120 MB; private 133 / <= 65 / < 60 MB; hidden to tray 76 / <= 60 / < 40 MB WS; CPU playing <= 3 % / <= 1.5 %; cold start <= 800 / <= 400 ms.

Go/no-go after the spike: G1 RAM at least 50 % lower (else stop and do Option 0); G2 all audio-probe checks pass (else try libmpv for one week, then stop); G3 lyrics smooth at 1080p within the CPU budget; G4 the Tauri updater installs v2 over v0.3 with data and settings intact.

Option 0 (alternative): stay on Tauri and trim further (lazy thumbnails, unmount hidden views, fewer animations), ~1-2 weeks, ~110-120 MB private.

## 7. Risks
Audio stack (high: spike first, libmpv fallback), effort overrun (high: strict parity list), software-render CPU at 4K (femtovg toggle), Slint gaps for drag and nested menus (build with TouchArea), install-over breakage (VM smoke test), lost settings (LevelDB fallback).

Lost or degraded: HTML/CSS iteration speed, some visual polish, possibly Snap Layouts on the custom title bar, Chromium-identical font rendering, a self-maintained updater/installer, our own audio bugs. Gained: ~50-75 % less memory (to prove), no WebView2 dependency, sample-accurate crossfade/gapless, freer DSP.

## 8. Decisions for the owner
1. Rewrite (~18 weeks) or Option 0 (1-2 weeks).
2. License: GPLv3, or Slint Royalty-free with attribution.
3. Framework: Slint (recommended) or iced; confirm after the spike.
4. Renderer: software (lowest RAM) or femtovg (smoother at high DPI).
5. Is the libmpv fallback acceptable?
6. Server: sidecar (recommended) or in-process.
7. Installer: cargo-packager or hand-written NSIS.
8. Exclusive WASAPI: defer (recommended).
9. Bridge 0.4 soak time; build the LevelDB fallback or not.
10. Accepted degradations.
11. RAM targets and gate thresholds.
