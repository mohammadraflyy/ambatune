# Artist and track radio, dynamic queue (phases 3 and 4 of the music discovery spec)

Builds on the source verification of phases 1 and 2. Same constraints: yt-dlp only, no YouTube
Data API, related artists from YouTube Mix and the listening history.

## What YouTube gives us (measured)

- A channel's Videos tab (`/channel/<id>/videos`) is mostly live cuts, trailers and tour diaries
  for an established artist: of Linkin Park's latest 50 uploads, none was a studio recording.
- The Releases tab (`/channel/<id>/releases`) lists the artist's albums and singles as official
  `OLAK5uy_...` playlists, newest first. Their tracks are the artist's official uploads.
- A YouTube Mix seeded by a recent song is mostly the same artist (22 of 25 for "The Emptiness
  Machine"); one seeded by an older hit carries more related artists (16 of 25 for "Numb").

## Modes

- Search result (a song): track radio. Unchanged entry point, new content.
- Artist page, play button: artist playback (`GET /channels/{id}/radio`).
- Artist page, a row: plays the page's list from that row; autoplay then continues the artist.
- Playlists and YouTube playlists (albums): played in order as before; autoplay only appends after
  the last song, never inside the album.

## Pools (`server/src/discover.rs`, `mixed_radio` in lib.rs)

- Primary: the artist's catalog. Up to 6 studio releases from the Releases tab (live, a cappella,
  instrumental, karaoke, remix, commentary and demo editions skipped), one song from each album
  in turn so neighbouring songs come from different records. Channels without a Releases tab
  fall back to the Videos tab. Cached like the other lists (1 h in memory, stale copy in the DB).
  In track radio the mix's songs by the same artist lead, ahead of the catalog.
- Related: the mix's songs by other artists. Artist playback merges the mixes of three catalog
  songs of at least 2 minutes from different albums.
- Personal: the user's most played songs of the last 90 days by other artists.

Each pool goes through `radio::rank` (rejected sources, hidden items, songs played in the last
3 hours and duplicate songs dropped; verified before uncertain). Then a smooth weighted round
robin mixes them 60 / 25 / 15 (`discover::QUEUE`): the first two songs are the primary artist's,
an empty pool's share goes to the others, and a song already taken from another pool or upload
is skipped. At most 30 songs per reply.

Who leads a track radio: the `artist` query parameter (autoplay during artist playback), else the
seed's channel when the registry knows it as the artist's own, else the artist the seed's title
names. A re-upload channel never leads.

## Queue (app)

- `Queue.artist` holds the artist of an artist playback; autoplay passes it as `?artist=` so the
  artist stays the lead. Any new queue clears it.
- More songs are fetched when `RADIO_AHEAD` (2) or fewer remain; they are appended, so songs the
  user queued keep their place (unchanged behaviour of `Queue::append`).
- Recently played songs stay out through the 3 hour window on the server (`RECENT_SECS`).

## Unavailable videos

When a song fails to open the first time, the app asks `GET /tracks/{id}/alternative` for another
upload of the same song: a search for the song and artist, keeping the first ACCEPTED result whose
title, with its channel's artist name removed, names the same song (`source::same_song`). It plays
in place of the failed one; with none found, or if it fails too, the song is skipped as before.

## Source checks added

Uploads about the music rather than a song (trailer, teaser, interview, behind the scenes,
documentary, episode, podcast, making of, vlog, sneak preview, inside the studio) score 0 on
metadata and content, so even an official channel's upload is rejected, unless the search asked
for those words.

## Limits

- No popularity data in flat listings: the catalog follows release order, not hits.
- `same_song` needs the channel's artist name in the title or channel; a label upload of a song
  is not matched to the artist's own upload.
- Personal songs are play counts only until phase 5 brings skips and likes in.
