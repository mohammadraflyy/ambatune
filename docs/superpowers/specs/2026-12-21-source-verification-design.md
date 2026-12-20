# YouTube source verification (phases 1 and 2 of the music discovery spec)

## Decisions taken with the user

- Metadata comes from yt-dlp, as today. No YouTube Data API: its 10,000 units/day per project
  quota (search.list costs 100) cannot serve every user from one key.
- Related artists and genres (later phases) come from YouTube Mix and the local listening
  history; no MusicBrainz or Last.fm.
- yt-dlp stays the one exception to "no undocumented endpoints"; nothing new such as YouTube
  Music's internal API is added.
- One release per phase. This one covers source verification, the channel registry and the
  track-level checks, applied wherever tracks are chosen for the user.

## What yt-dlp gives us (measured)

- Flat listings: id, title, channel, channel_id, duration, and `channel_is_verified`.
- `channel_is_verified` is the badge, not proof of an official source: 7clouds, a lyrics
  re-upload channel, has it.
- Art tracks carry artist, album, track and release year only in a full extraction (2-3 s per
  video); flat search reports the artist's channel for them. Not used in this phase.

## Verification (`server/src/source.rs`)

Pure function over one track, the search query (if any), the registry and the badge.

Score = 0.40 channel + 0.30 metadata + 0.20 artist + 0.10 content (weights in one struct).

- Channel: registry official/topic/vevo/distributor 1.0; name ends " - Topic" 0.9; ends "VEVO"
  0.8; name matches the artist named in the title 0.8 with the badge, 0.7 without; bare title
  (no artist named) from a badged channel 0.7; label-like name ("Records", "Music",
  "Entertainment", "Studios", ...) with an artist in the title 0.6; badge only 0.4; unknown 0.3.
  A channel marked unofficial in the registry is REJECTED outright.
- Metadata: cover, remix, nightcore, slowed, reverb, sped up, 8D, fan made, reaction, mashup,
  karaoke → 0; lyrics/lirik (not "official lyric video"), compilations ("greatest hits",
  "top 10", "full album", "best of", "nonstop") → 0.4. From a channel scoring 0.8 or more the
  penalties are 0.6 and 0.8: an official channel's lyric video or remix is an official release.
  A marker the search query itself contains is not penalised.
- Artist: channel name inside the title 1.0; no artist named in the title 0.8; label-like
  channel naming an artist 0.5; another artist named 0.
- Content: 60-900 s 1.0, 30-59 s 0.5, otherwise 0.
- Status: ≥ 0.85 ACCEPTED, 0.65-0.84 NEEDS_REVIEW, below REJECTED.

## Registry

Table `artist_channels(channel_id PK, artist, kind, source, verified_at)`; kind is official,
topic, vevo, distributor or rejected; source is auto or manual. Manual rows always win.

Learned automatically: a badged channel whose name matches the artist named in one of its own
titles becomes official; a " - Topic" channel becomes topic; a "VEVO" channel naming its artist
becomes vevo. The track ⋯ menu marks a channel official or unofficial (`PUT
/channels/{id}/source`).

## Where it applies

- Search (songs): ordered ACCEPTED, NEEDS_REVIEW, REJECTED (nothing removed, the user may want a
  cover), and the same song from several sources is shown once, best source first.
- Radio and autoplay, the per-artist Home mixes, Daily Mix radio lists and the curated Home
  playlists: REJECTED never enters; NEEDS_REVIEW never ranks above ACCEPTED.

## Limits

- Labels and distributors are not known up front (no channel ids are invented); their uploads
  land in NEEDS_REVIEW until marked official.
- A fan channel named exactly like the artist passes as the artist's own channel.
- The badge is remembered per run; the registry keeps what was learned from it.
