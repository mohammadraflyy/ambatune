# Ambatune v2 spike: gate results

Plan: `docs/superpowers/plans/2026-12-20-v2-spike.md`. High-level plan and thresholds: `docs/analysis/2026-12-20-native-v2-plan.md`.
Machine: AMD Ryzen AI 5 330 (4 cores / 8 threads), 15.1 GB RAM, Radeon 820M, one 1920x1200 60 Hz display at 125 % scale (no 1080p panel available; "1080p maximized" was run at 1920x1200). Date: 2026-12-20. Commit: 789d29a (code), this report on top.

## Summary

| Gate | Threshold | Result | Evidence |
|---|---|---|---|
| G1 RAM | client tree at least 50 % lower than v0.4 (Home idle WS <= 220 MB, private <= 65 MB; hidden WS <= 60 MB) | PASS with one miss (software renderer): Home idle WS 70.8 MB (-82 %), private WS 27.4 MB (-65 %); hidden WS 72.7 MB misses the 60 MB ceiling (-64 % vs v0.4). femtovg: FAIL (116-140 MB private) | measurements table below |
| G2 audio | every `audio-probe` check PASS on the real server | PASS (two runs, 11/11 checks each) | probe output below |
| G3 lyrics | eased lyrics scroll at display rate at 1080p, CPU playing <= 3 % of machine | FAIL: CPU 0.19 % is well inside budget, but the 450 ms glide never rendered at display rate; in the default (lazy) render mode the lyrics view stayed on its start line until an input event arrived | checklist items 6 and 11 |
| G4 upgrade | v0.4 updater installs the spike over v0.4; likes, playlists, downloads intact; reinstalling 0.4 rolls back | PASS (on an isolated copy of v0.4.0, see Execution notes) | install-over steps below |

Recommendation: **NO-GO today, GO to M1 once G3 is fixed and retested.** G1 (software renderer), G2 and G4 show that the native client is roughly 4-5x lighter, that the own audio engine is sample-exact, and that the existing Tauri updater can carry users over with their library. G3 fails on a Slint animation/redraw behaviour, not on renderer cost (full-speed mode holds 60 FPS maximized at 0.19 % CPU). Before committing to M1, spend 2-3 days on: (1) making the lyric glide render every frame (drive the offset from Rust on a 16 ms timer while a transition runs, or a Slint fix/upstream issue), then rerun checklist items 6 and 11; (2) trimming the hidden working set under 60 MB (e.g. `SetProcessWorkingSetSizeEx`/`EmptyWorkingSet` on hide). If the glide cannot be made smooth in that time, fall back to Option 0. Use the software renderer; femtovg costs ~90-110 MB more and keeps it while hidden.

## G1: memory and CPU

Copied from `docs/analysis/v2-spike-measurements.md` (client tree only; server subtree excluded; 30 s samples, 15 s after each scenario change, window 1280x800 logical, same library copy and same track "STAY" for both builds):

| Build | Scenario | Processes | Working set MB | Private WS MB (Task Manager) | Private bytes MB | CPU % of machine |
|---|---|---|---|---|---|---|
| v2 spike (software) | Home idle | 1 | 70.8 | 27.4 | 28.9 | 0.08 |
| v2 spike (software) | Playing + lyrics | 1 | 83.6 | 33.2 | 35.8 | 0.19 |
| v2 spike (software) | Hidden (tray), playing | 1 | 72.7 | 22.1 | 25.1 | 0.11 |
| v2 spike (femtovg) | Home idle | 1 | 169.6 | 116.6 | 139.3 | 0.06 |
| v2 spike (femtovg) | Playing + lyrics | 1 | 200.1 | 139.6 | 155.1 | 0.35 |
| v2 spike (femtovg) | Hidden (tray), playing | 1 | 186.9 | 126.4 | 139.4 | 0.40 |
| v0.4.0 (isolated AmbatuneG4) | Home idle | 7 | 394.1 | 79.1 | 117.5 | 0.04 |
| v0.4.0 (isolated AmbatuneG4) | Playing + lyrics | 8 | 471.1 | 95.6 | 138.7 | 0.96 |
| v0.4.0 (isolated AmbatuneG4) | Hidden (tray), playing | 8 | 204.7 | 40.0 | 138.1 | 0.32 |

Software renderer vs v0.4.0:

| Scenario | v0.4 private WS MB | v2 private WS MB | Reduction | v0.4 WS MB | v2 WS MB | Reduction |
|---|---|---|---|---|---|---|
| Home idle | 79.1 | 27.4 | 65 % | 394.1 | 70.8 | 82 % |
| Playing + lyrics | 95.6 | 33.2 | 65 % | 471.1 | 83.6 | 82 % |
| Hidden (tray), playing | 40.0 | 22.1 | 45 % | 204.7 | 72.7 | 64 % |

Private bytes drop 75-82 % in every scenario (117.5 -> 28.9, 138.7 -> 35.8, 138.1 -> 25.1 MB).

Other numbers:

| Metric | v0.4.0 | v2 software | v2 femtovg |
|---|---|---|---|
| CPU while playing with lyrics (% of machine) | 0.96 | 0.19 | 0.35 |
| Launch to visible window, 3 runs (ms) | 484, 178, 813 | 3024, 2882, 3306 | 5643, 3920, 4236 |
| Client exe size | 15.8 MB + system WebView2 | 21.6 MB | 22.5 MB |
| Server exe size (unchanged) | 8.8 MB | 8.8 MB | 8.8 MB |
| Installer size (incl. yt-dlp, deno) | 59.1 MB | 62.0 MB (spike NSIS) | not built |

The v2 cold start misses the plan's <= 800 ms gate because `main` waits for the sidecar's `/health` (the first call runs `yt-dlp --version`) before creating the window; v0.4 shows its window first. This is an ordering issue, not a Slint cost: create the window, then start the sidecar in the background (M1).

## G2: audio-probe

`target\probe\g2.txt` from Task 6, Step 5 (server on 127.0.0.1:7879 with a throwaway data dir; A = `HYJs5_gz4V8`, B = `9II3OGZETo4` through `/tracks/{id}/stream`; AAC = itag 140 fixture through the built-in range server). Run 1 of 2; run 2 was also 11/11 PASS (seeks 0-41 ms):

```
PASS play A (opus/webm, itag 251): position 35.03s after 5s from 30s; CPU 0.11% of machine; RSS 17.4 MB
PASS play AAC (m4a, itag 140): position 35.08s after 5s from 30s; CPU 0.23% of machine; RSS 21.9 MB
PASS seek 10%: to 19.017s (asked 19.017s) in 0 ms (open 2 ms)
PASS seek 50%: to 95.086s (asked 95.086s) in 2 ms (open 1 ms)
PASS seek 90%: to 171.154s (asked 171.154s) in 5 ms (open 1 ms)
PASS seek 10%: to 19.012s (asked 19.012s) in 0 ms (open 40 ms)
PASS seek 50%: to 95.060s (asked 95.061s) in 40 ms (open 39 ms)
PASS seek 90%: to 171.108s (asked 171.109s) in 94 ms (open 59 ms)
PASS gapless join: engine-inserted silence 0.00 ms; silence at the join incl. the tracks' own 505.02 ms; wav target/probe\gapless.wav
PASS 8 s crossfade: max deviation from the equal-power mix 1.34e-6 over 8 s; wav target/probe\crossfade.wav
PASS EQ + limiter vs bypass: bypass bit-exact true; boosted RMS +8.20 dB; boosted peak 0.891 (ceiling 0.891)
G2: PASS
```

The first three seek lines are the AAC fixture, the last three are track A through the real server. Notes: engine-inserted silence is the gate value; the raw join silence includes the tracks' own fade and, for AAC, ~48 ms encoder priming that Symphonia 0.6 does not trim (deviation 5; owner accepted this for now). The 505 ms raw value is track A's own silent ending inside the 0.5 s analysis window. The offline fixture run (Task 6, Step 4) was also all PASS.

## G3: shell checklist (Task 9, Step 5)

Driven without real input: posted window messages and `PrintWindow` captures on the spike's own windows, the WinRT SMTC session API filtered to the spike's own session, and UI Automation; no full-screen capture, no input to other apps. Run on the release build (software renderer) with `SLINT_DEBUG_PERFORMANCE=refresh_lazy,console` unless noted.

| # | Check | Result | Note |
|---|---|---|---|
| 1 | Frameless window: drag, double-click maximize, min/max/close | PARTIAL | Minimize, maximize and close-to-tray buttons work. The maximize and close glyphs (☐ ✕) do not render in the system font (invisible with software, tofu boxes with femtovg). Double-click on the title bar did nothing with posted input, likely because `drag_window()` on press enters the OS move loop and eats the second click; drag itself needs a real pointer and was not verified. Maximized, the frameless window extends 9 px past the top and bottom screen edges. |
| 2 | Server is a child process and dies on Quit | PASS | `ambatune-server.exe` is a child of `ambatune-v2.exe` and was gone 2 s after the app process was killed (Job Object). Quit from the tray menu could not be clicked (see 9). |
| 3 | Home: 50 real thumbnails | PASS | 50 cards with real art; 50 JPEGs in the thumbs cache. YouTube `hqdefault` art shows its black letterbox bars in the square crop. |
| 4 | 2,000-row table scrolls smoothly | PASS | Maximized (1860x1200 px), fling of 120 wheel steps at 40 events/s: 38-42 FPS, i.e. every input event rendered. |
| 5 | Play/pause/next/seek, gapless next | PASS (seek slider not exercised) | Card click plays; pause/play and next work; natural hand-over STAY -> Khalid -> Glass Animals happened without a gap. Next updates the UI and SMTC several seconds late because `on_advanced` opens the following track (`engine.queue`) on the UI thread. |
| 6 | Lyrics glide to the active line | FAIL | In lazy mode the view stayed on line 0 at 40 s into the song; one posted mouse move made it jump to the right line. Frame sampling of the lyrics panel showed one change per line change, never in-between frames. Reproduced in a 30-line Slint program (timer-driven index, `animate y`, both on the binding and on an assigned property, 450 ms ease and 2 s linear): one rendered frame per change; with a no-op 16 ms timer the loop renders 60 FPS. |
| 7 | Dark/Black/Light match v0.4 | PASS (visual, not pixel-compared) | All three switch instantly; tokens are the ported `styles.css` values. |
| 8 | Media keys and SMTC overlay with timeline | PASS | SMTC shows title, artist, thumbnail, position and end time. Play/pause and next sent to the spike's own SMTC session while the window was hidden worked (same path as media keys; physical keys were not pressed). Timeline refresh every 5 s as designed. |
| 9 | Tray show/hide, play/pause, quit | PARTIAL | Left click toggles the window; right click opens the menu with Show/Hide, Play/Pause, separator, Quit. Activating a menu item needs real input (posted keys and UIA did not reach the `TrackPopupMenu` loop), so those three items are unverified. |
| 10 | Single instance brings the window back | PASS | Second launch exited in 67 ms with code 0 and the hidden first window became visible. |
| 11 | Lyrics at 1080p maximized: FPS at display rate | FAIL | FPS: 10 in lazy mode (only the 100 ms position tick) during line changes at 1860x1200; `refresh_full_speed` holds 59-62 FPS maximized, so renderer capacity is not the limit. |

## G4: install over v0.4

Run against an isolated copy, not the user's real install: v0.4.0 built from this branch as product `AmbatuneG4`, identifier `app.tunebox.g4test`, binary `ambatune-g4.exe`, updater endpoint `http://127.0.0.1:8765/latest.json`; the spike installer built with the matching `PRODUCTNAME`/`MAINBINARYNAME` defines and signed with the real updater key. The library was seeded through the v0.4 server API: 3 likes, playlist "G4 test" with 2 songs, 1 download (`BWC9OS45HAM`, 3,092,095 bytes); appearance set to Light + Blue.

| Step | Expected | Observed |
|---|---|---|
| Update offered by v0.4.0 (local endpoint) | banner within ~10 s | "Update now" banner 13 s after launch (`GET /latest.json` 200) |
| Passive install, relaunch as v2 | no prompts, Slint window opens | Download, passive install and relaunch in ~12 s; the relaunched `ambatune-g4.exe` owns a winit `Window Class` window and a `SlintSystemTrayWindow`, with its server as child |
| Uninstall key | DisplayVersion 0.5.0-spike.1, same InstallLocation, MainBinaryName ambatune.exe | DisplayVersion 0.5.0-spike.1, InstallLocation unchanged (`...\Local\AmbatuneG4`), MainBinaryName `ambatune-g4.exe` (the isolated name); files: exe, server, yt-dlp, deno, uninstall |
| Likes / playlist "G4 test" / downloaded song | all present, download plays offline | 3 likes, "G4 test" with its 2 tracks, download `done`; `/tracks/BWC9OS45HAM/stream` answers 206 with total 3,092,095 = the local file (served from disk; the network was not disconnected) |
| Appearance settings | not migrated (localStorage, M1 work) | not migrated, as expected (spike opens Dark); the WebView2 localStorage was untouched and came back after rollback |
| Reinstall v0.4.0 over the spike | v0.4 starts with the same data | v0.4.0 reports version 0.4.0, theme light, accent blue, "Liked Songs · 3 songs", the playlist and the download |
| GitHub prerelease host (opt-in) | `latest` tag unchanged | not run (owner chose local only) |

## Open issues found during the spike

- Lyrics glide does not render in-between frames, and timer-driven changes can stay unrendered until input (G3) -> M1 "lyrics view": drive the scroll offset from Rust per frame or fix upstream; retest before M1 starts.
- Hidden working set 72.7 MB > 60 MB gate -> M1 "tray/hide": trim the working set on hide.
- Cold start ~3 s because the window waits for the sidecar's `/health` -> M1 "startup": show the window first, start the server in the background.
- `engine.queue()` runs HTTP open + probe on the UI thread, stalling Next by seconds on a cold track -> M1 "audio engine": open decks off the UI thread.
- ☐ and ✕ title-bar glyphs missing from the system font -> M1 "title bar": ship icon glyphs (SVG or a bundled icon font).
- Double-click-to-maximize likely swallowed by `drag_window()` on press; maximized frameless window overhangs the screen by 9 px -> M1 "title bar": hit-test `HTCAPTION` via `WM_NCHITTEST` instead of `drag_window()`, clamp the maximized rect to the work area.
- Square crop of `hqdefault` thumbnails keeps the letterbox bars -> M1 "thumbnails": use the 16:9 variant or trim the bars.
- femtovg keeps ~90-110 MB of GL driver memory, also while hidden -> keep the software renderer.
- AAC joins keep ~48 ms encoder priming (accepted) -> M1 "audio engine": MP4 edit list / `iTunSMPB` trimming if AAC ever becomes common.

## Execution notes

Where reality differed from the plan and what was done (Tasks 1-12 executed in the worktree `C:\Work\ambatune-v2`, branch `v2-native`):

- CMake: used the VS Build Tools copy through `CMAKE` (owner decision); nothing installed system-wide.
- Task 2: `scripts/prepare-bundle.ps1` stops on cargo's progress output under Windows PowerShell 5.1 (`$ErrorActionPreference = 'Stop'` turns native stderr into an error); building the server first, then running the script, worked. yt-dlp saved the itag 140 fixture as DASH m4a; Symphonia decodes it fine.
- Task 3/4/5: plan code used as written; all tests pass (21 audio tests with fixtures).
- Task 8: the plan's `thumbs.rs` code blocks are interleaved (Step 1's block contains the tail of the `Lru` impl, Step 3's block is cut off); the file was assembled in the intended order. `Lru::used` is test-only and produced the only build warning, so it is `#[cfg(test)]`.
- Task 9: added an `AMBATUNE_DATA_DIR` override to the spike's `data_dir()` so measurements and the install-over test never touch `%APPDATA%\app.tunebox.desktop`. The spike's thumbnail cache (`%LOCALAPPDATA%\app.tunebox.desktop\thumbs`) was deleted after the runs.
- Task 10: v0.4 was measured as the isolated v0.4.0 build (not the user's installed v0.4.1) with a copy of the same library as the spike, so both ran the same Home and the same track; that build also carried `--remote-debugging-port=9333` in its WebView2 arguments so the test could drive its own window. femtovg was built into `target/femtovg` and measured too (owner decision).
- Task 11: the plan would install over the user's real Ambatune; instead everything ran against `AmbatuneG4` (see G4). `nsis/spike.nsi` takes `PRODUCTNAME`/`MAINBINARYNAME` overrides and `build-spike-installer.ps1` gained `-NsisDefine`. Tauri CLI 2.13.1 ignores `TAURI_SIGNING_PRIVATE_KEY_PATH`; `TAURI_SIGNING_PRIVATE_KEY` set to the key path works. Passing `-NsisDefine A,B` through `powershell -File` arrives as one string; the first update attempt therefore installed into a junk `AmbatuneG4,MAINBINARYNAME=ambatune-g4` folder, which was removed with its own uninstaller before the real run (call the script from PowerShell with an array).
- The user's installed v0.4.1 and the dev server on 7878 were stopped from about 11:17 to 11:58 for G1/G4 and restarted exactly as before (v0.4.1 again reuses the dev server). `%APPDATA%\app.tunebox.desktop\ambatune.db` SHA-256 before and after: `13faae5e...ef404026` (unchanged). The real Uninstall and `tunebox` registry keys match their pre-run exports. All test artifacts (AmbatuneG4 install, its data and WebView2 folders, registry keys, local update server) were removed. No `Ambatune.lnk` exists in the Start menu; no step referenced that name, but its pre-run state was not recorded.
- `cargo build` of the `client` crate rewrites `client/gen/schemas/*.json` and `client/permissions/autogenerated/*.toml` with LF line endings; those files were never staged, so `client/` is unchanged in git.
- No GitHub release, prerelease or tag was created; only the `v2-native` branch was pushed.

## Retest (M1 build, 2026-12-20)

Commits on `v2-native` after 680ac72. Same machine, release build, software renderer, window 1280x800 logical (1600x1000 px at 125 %), dev server on 127.0.0.1:7878, test runs with `AMBATUNE_DATA_DIR` pointing at a scratch folder. Input to the test window went through UI Automation (`scripts/uia.ps1`, AccessKit) because winit reads the real cursor position for posted mouse messages; captures are `PrintWindow` of that window only (`scripts/capture.ps1`).

| Spike issue | Fix | Retest |
|---|---|---|
| G3 lyrics glide rendered no in-between frames | The lyric track's offset is eased in Rust (`lyrics::Glide`, cubic-bezier(.22,.61,.36,1), 450 ms); a 16 ms `slint::Timer` runs only while a glide or the instrumental dots move, sets the property and requests a redraw, then stops. A general frame pump (16 ms, stops after 300-400 ms) follows every window event so hover fades also finish. | PASS. With `AMBATUNE_LYRICS_LOG=1` and the window untouched, each line change logged ~27 offsets 16 ms apart over 450 ms (e.g. -331.7 → -405.5 px), three transitions in 13 s; a 70-frame `PrintWindow` burst caught mid-glide frames (`target/shots/burst`, not committed). CPU playing with lyrics 0.76 % of machine (budget 3 %). |
| ☐/✕ glyphs missing | Title-bar icons are the v0.4 SVG paths drawn with Slint `Path`; close hover #e81123 | PASS (captures) |
| Maximized frameless window overhung the screen by 9 px | `WM_GETMINMAXINFO` subclass pins the maximized size/position to the monitor work area | PASS: maximized client 1860x1200 = work area (taskbar on the side) |
| Double-click on the title bar did nothing | Press timing against `GetDoubleClickTime()` around `drag_window()` | Not verifiable without real input (posted clicks are not usable, see above) |
| Next froze the UI while the track opened | `deck::spawn` runs on a worker; the feed is handed to the engine with `play_feed`/`queue_feed`; stale opens are dropped by an epoch counter; the play button shows a spinner meanwhile | PASS: UI stays responsive; the next track is pre-opened so Next skips at once |
| Cold start ~3 s | Window shows first, the server is found or started on a thread, Home shows skeletons until it answers | PASS: launch to visible window 593 / 40 / 45 ms (first run cold) |
| Hidden working set 72.7 MB > 60 MB | Hiding drops every image model and the decoded-image LRU, then `SetProcessWorkingSetSize(-1,-1)` after 800 ms | PASS: 27.0 MB WS / 16.4 MB private while hidden and playing |

Measurements (client tree only, 30 s samples, `docs/analysis/v2-m1-measurements.md`):

| Scenario | v0.4.1 WS / private WS MB | v2 M1 WS / private WS MB | v0.4.1 CPU % | v2 CPU % |
|---|---|---|---|---|
| Home idle | 400.8 / 82.3 (7 processes) | 48.3 / 16.9 (1 process) | 0.05 | 0.04 |
| Playing + lyrics | 479.4 / 103.9 | 68.8 / 25.5 | 0.85 | 0.76 |
| Hidden (tray), playing | 480.4 / 102.1 (hidden through JS, which skips v0.4's tray memory trim; the spike measured 204.7 / 40.0 with a real tray hide) | 27.0 / 16.4 | 0.90 | 1.91 in the first 30 s after the trim (pages faulting back in), 0.29 after 20 s more |

Startup to visible window: v0.4.1 340 / 41 / 36 ms, v2 593 / 40 / 45 ms. Client exe 32.8 MB (Inter TTF and more UI embedded; spike 21.6 MB).

Side-by-side captures (v0.4.1 left, v2 right, same size and data): `docs/analysis/m1-shots/v04-*.png` and `v2-*.png` for home, list, search, queue, lyrics, rail and Light theme (v2 also settings-light).

## M2 (2026-12-20)

Same machine and method as the Retest above; release build, software renderer, `AMBATUNE_DATA_DIR` scratch folder, dev server on 7878, input through UI Automation only.

Done: full Settings parity with one page per category (appearance incl. background layer and custom accent, radius, text size, font, density, animations; layout incl. sidebar side/width, compact bar, right panel, Home section order, card size, quality badge, lyrics button; playback quality/crossfade/autoplay/resume; Sound Enhancer wired to the engine DSP; library with hidden items; window/tray; Discord with live status; language; updates; about/feedback), search across settings and per-section/global reset; track menu download/remove download and hide song/channel; playlist rename/edit details/cover upload/delete/export/copy as text; + menu with import dialog (/imports with progress and unmatched list) and import from file; drag and Alt+Up/Down reorder for playlists and the queue; stats page; downloads view with status and size; sleep timer; mini player; updater (latest.json, minisign check with the v0.4 key, passive install) behind `updates`/`AMBATUNE_UPDATES`, endpoint in `updateUrl`; animations for state changes.

Animations: Slint's `animate` eases changes driven by input (hover, press) but did not repaint state-driven changes (sidebar collapse, panel slide, page and pop-in): a frame-by-frame capture of the sidebar collapse showed no intermediate frames. Those now run on a Rust tween (16 ms timer, ease-out, stops when done); with `AMBATUNE_ANIM_LOG=1` and no input the sidebar collapse logged 13 steps over 250 ms and the captures show widths 385 → 227 → 122 → 102 → 100 px. This machine has Windows animations off (SPI_GETCLIENTAREAANIMATION = 0), so with the default "Follow Windows" every duration is 0; the checks above used Settings > Animations = Always on.

Lyrics hover flicker (user report): StyledText, used for the hovered line's underline, accepts pointer moves (link and selection handling in i-slint-core), so once it appeared it took the hover from the line's TouchArea, which removed it, which returned the hover: a loop at frame rate. A top-most TouchArea per line now owns hover and click.

Accessibility: the list action mix-up is in Slint's AccessKit adapter, not in labels. Node ids are `(component id, item index)` and component ids of destroyed components (ListView rows, `if` blocks) go back to a free list and are reused (`free_component_ids` in i-slint-backend-winit accesskit.rs). A screen reader or UIA client that acts on a node id it read before a row was recreated reaches whatever component now owns that id (here the window's Minimize/Mute/Settings buttons). Fix belongs upstream (never reuse component ids, or version node ids); until then, actions on list rows through assistive technology can land on the wrong control.

Measurements (`docs/analysis/v2-m2-measurements.md`, client only, 30 s samples, animations on):

| Scenario | Working set MB | Private WS MB | Private bytes MB | CPU % |
|---|---|---|---|---|
| Home idle | 49.6 | 17.2 | 19.2 | 0.07 |
| Playing + lyrics | 69.9 | 25.7 | 29.0 | 0.74 |
| Settings open, paused (idle) | 70.2 | 25.3 | 28.7 | 0.25 |
| Hidden (tray), playing | 9.5 | 5.2 | 26.5 | 0.36 |

Startup to visible window: 93 / 51 / 38 ms. Visible private WS stays far under the 65 MB gate. Client exe 37.8 MB (was 64.8 MB in the first M2 build: the UI copy was a 300-field struct cloned at every use; it is now a global with one property per string, generated by build.rs).

Side-by-side captures (v0.4.1 isolated profile vs v2, 1600x1000 px): `docs/analysis/m2-shots/v04-*.png` and `v2-*.png` for settings (appearance, sound; v2 also layout, playback, library, about), stats, downloads, + menu, import dialog, mini player, search results header.
