# Taste profile and recommendation score (phases 5 and 6 of the music discovery spec)

## Signals (`server/src/taste.rs`)

Read on demand from what is already stored and synced between devices; no new table.

| Signal | Source | Weight |
| --- | --- | --- |
| Finished (80% or more heard) | `listens` | +1 |
| Early skip (under 30 s and under half) | `listens` | -2 |
| Late skip (any other unfinished listen) | `listens` | -0.5 |
| Liked | `likes` | +3 |
| In a playlist | `playlist_tracks` | +2 |

A replay is another finished listen, so it adds again. Listens of the last 90 days count; likes
and playlists always. Each signal adds to the song and to its channel (the artist).

- Preference (0 to 1, 0.5 when unknown): logistic of artist sum / 4 + song sum / 2.
- A song at -4 or lower (two early skips, nothing positive) and an artist at -6 or lower (three
  early skips) are left out of radio, autoplay and Daily Mix.
- Favourites, the personal pool of artist and track radio: songs with song sum + artist sum / 4
  above 0, strongest first. They replace the most-played list, which counted skipped plays too.

## Score (`radio::rank`)

Within each status group (verified before uncertain), candidates are ordered by

    0.35 artist + 0.25 musical + 0.10 preference

- Artist: how often the candidate's channel appears among the candidates, against the most
  frequent one. Merged mixes repeat the artists YouTube pairs most with the seed.
- Musical: position in the mix, first = 1.
- Preference: the taste above.

The spec also weighs genre (0.20) and popularity (0.10). Flat yt-dlp listings carry neither, so
they are left out rather than invented; the remaining weights keep their ratio. The weights
replace the earlier fixed boosts for the user's top channels and songs played before.

## Also changed

Track radio's lead artist is the seed's channel when the seed is an ACCEPTED upload, not only
when the registry knows the channel: mix listings carry no verified badge, so channels were not
learned from them.

## Limits

- Skips are known only from listens the app reports when a song ends or changes; a skip in the
  first second is not recorded.
- Channel, not artist identity: an artist's Topic and VEVO channels collect taste separately.
- No audio features, genre or popularity data.
