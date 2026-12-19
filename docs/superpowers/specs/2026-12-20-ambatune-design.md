# ambatune design

Personal music streaming app: Rust server streams YouTube audio (via yt-dlp) to a native Rust desktop client.
Single user, LAN only, no auth. Using yt-dlp violates YouTube ToS; personal use only, never expose the server publicly.

## Workspace

- `shared/` - serde API types used by both sides (`Track`, `Playlist`, `NewPlaylist`, `ApiError`).
- `server/` - axum + rusqlite + tokio::process calling `yt-dlp`. Binds `127.0.0.1:7878`, DB `ambatune.db` in cwd.
- `client/` - eframe/egui UI, rodio (symphonia-aac + symphonia-isomp4) audio, reqwest (blocking) HTTP.

## Types

`Track { id, title, channel, channel_id, duration: u32 /* seconds */ }`, thumbnail derived: `https://i.ytimg.com/vi/{id}/hqdefault.jpg`.
`Playlist { id: i64, name }`.

## Server API

| Method | Path | Behaviour |
|---|---|---|
| GET | `/search?q=` | `yt-dlp --js-runtimes node ytsearch20:<q> --flat-playlist -J`; drop entries with no duration or `live_status == "is_live"` |
| GET | `/channels/{channel_id}/tracks` | same on `https://www.youtube.com/channel/{id}/videos`, `--playlist-end 50` |
| GET | `/tracks/{id}/stream` | resolve via `yt-dlp --js-runtimes node -f bestaudio[ext=m4a] -j -- <id>` (url, http_headers, filesize), cache in memory until `expire` query param minus 5 min; proxy upstream forwarding `Range` + the format's `http_headers`; a freshly resolved URL 403s for its first ~1-2s, so a 403 on a just-resolved URL waits 1s and retries it, a 403 on a cached URL drops it and re-resolves, at most 5 upstream tries; respond `audio/mp4` with upstream status / Content-Range / Content-Length / Accept-Ranges |
| GET/POST | `/playlists` | list / create `{name}` |
| PUT/DELETE | `/playlists/{id}` | rename `{name}` / delete |
| GET/POST | `/playlists/{id}/tracks` | list / append a `Track` |
| DELETE | `/playlists/{id}/tracks/{position}` | remove one entry |

Validation at the boundary: video id `^[A-Za-z0-9_-]{11}$`, channel id `^UC[A-Za-z0-9_-]{22}$`, `q` non-empty and at most 200 chars. yt-dlp is always spawned with separate args, never through a shell.
Errors: JSON `{error}` with 400 (bad input), 404 (missing playlist), 502 (yt-dlp failed, message = last stderr line).

## Client

- Left sidebar: Search, Playlists (create/rename/delete). Main panel: track list with thumbnail, title, channel (clickable, opens channel tracks), duration, "add to playlist" menu.
- Bottom bar: thumbnail, title, prev/play-pause/next, seek slider, volume, error/status line.
- Clicking a track sets the queue to the visible list starting at that track; track end advances automatically; decode/stream failure skips to next with a status message.
- Audio thread owns the rodio sink; UI sends commands over `std::sync::mpsc`, reads position/state back.
- Streaming reader: a background thread downloads the whole track into a shared growing buffer; a `Read + Seek` reader over that buffer blocks until the requested bytes arrive. Whole track kept in memory (fine for songs, heavy for multi-hour mixes).
- Server URL editable in a settings field, default `http://localhost:7878`.
- Thumbnails loaded straight from i.ytimg.com via egui_extras image loaders.

## Testing

- Server unit tests: parse `tests/fixtures/search.json` (real yt-dlp output) into tracks with live entries dropped; id/channel validation; playlist CRUD against in-memory SQLite.
- Manual end-to-end: run server, `curl /search`, `curl -r 0-1023 /tracks/{id}/stream` returns 206, run client and play/seek/next.

## Out of scope

Auth, local files, other sources, transcoding, recommendations, lyrics, mobile.
