# Login with Google: analysis

Status: analysis only, nothing implemented. Facts checked against Google docs (Dec 2026) are marked **[verified]**; unconfirmed ones **[verify]**.

## 1. What login would be for

| Use | Value | Requires | Verdict |
|---|---|---|---|
| Cloud sync of playlists, likes, stats across devices | Medium (2+ PCs, reinstall) | Storage, stable IDs, merge rules | Worth it, but login is not the only route |
| Import YouTube / YT Music playlists and likes | High for onboarding | `youtube.readonly` (sensitive), Data API quota | Useful, most Google paperwork |
| Give yt-dlp the user's session/cookies | Age-restricted videos, bot checks | Browser cookies | **Avoid**: ties grey-area downloading to a real account |
| Social features | Low necessity | Hosted backend, moderation, privacy duties | Avoid for now |
| Central stats dashboard | Low (stats are local) | Backend storing listening history | Avoid |

## 2. Architecture options

- **A. Local-only Google sign-in, no backend.** OAuth installed-app flow in the Tauri process (PKCE, system browser, loopback redirect); refresh token in the OS keychain (`keyring` crate). Calls the YouTube Data API (import) and Drive `appDataFolder` (sync) directly. $0, no user data held by us.
- **B. Hosted backend** (Supabase/Firebase or a small Rust service). Real accounts and social features, but we become a data controller, run a service, and a central server tied to a yt-dlp app is easy to act against.
- **C. Hybrid.** Only if social features become a confirmed want.
- **0. No login.** JSON export/import, optionally a "sync folder" on OneDrive/Dropbox/Syncthing. Covers backup and moving PCs with zero OAuth.

### Sync data model (needed by any option)
- Playlists: `uuid`, `updated_at`, `deleted_at` tombstone; integer id stays local.
- Playlist entries: entry uuid + fractional sort key (lexorank) instead of dense `position`; per-entry tombstone.
- plays/listens: append-only with `event_uuid`; merge = set union.
- Likes: set keyed by track id with `liked_at` + tombstone, last write wins.
- Conflict policy: per-entry LWW (recommended) over whole-playlist LWW.
- Drive layout: one file per device (`device-<uuid>.json`); each device writes only its own file and merges the others, so no lost updates.

## 3. Google OAuth for a desktop app
- Client type "Desktop app", PKCE (S256) **[verified]**; loopback redirect `http://127.0.0.1:<random port>` **[verified]**; OOB copy/paste is gone **[verified]**. Use `127.0.0.1`, not `localhost` **[verified]**.
- Desktop client secrets are not secret **[verified]**; shipping it publicly is normal. Risk: others burn the shared quota. Fallback: "bring your own client ID".
- Scopes: `openid email profile` basic; `drive.appdata` non-sensitive **[verified]**; `youtube.readonly` sensitive **[verify]**, which needs an owned domain, privacy policy, demo video and Search Console verification **[verified]**.
- Testing mode: up to 100 named test users, "unverified app" warning, refresh tokens expire after 7 days **[verify]**.
- YouTube Data API: 10,000 units/day per project **[verified]**; list calls cost 1 unit, 50 items each **[verified]**. Fine at friends scale.
- YT Music-only library items are mostly not in the Data API **[verify]**; expect playlists and liked videos only.
- Run the flow in the client process; tokens must never pass through the local HTTP API on :7878.

## 4. Risks
1. Never pass Google tokens or cookies to yt-dlp (account ban risk **[verify]** current yt-dlp wording).
2. YouTube API terms restrict storing API data and require a privacy policy **[verify]**.
3. A backend adds GDPR-style duties; option A keeps data on the user's machine and Drive.
4. Tokens in the keychain only; incremental scopes; "Sign out" revokes.
5. One public client ID shares quota across all users.
6. Sensitive-scope verification takes weeks and repeats on scope changes **[verify]**.
7. Ongoing Google policy churn for a one-developer project.

## 5. Recommendation

No backend. Start without login; add Google only where it pays off.

| Phase | What | Effort |
|---|---|---|
| 0 | JSON export/import of playlists, likes, listens | S |
| 1 | Schema migration for sync (uuids, tombstones, fractional order, event uuids) + merge logic | M |
| 2 | Optional sync folder (OneDrive/Dropbox), one file per device | S |
| 3 | Google sign-in with `drive.appdata` only, background sync | M |
| 4 | YouTube import (`youtube.readonly`), opt-in, BYO client ID or Testing mode first | M code, L calendar |
| Avoid | yt-dlp cookies/login, hosted backend, social, central dashboard | - |

### Decisions for the owner
1. Cross-device sync, or backup/restore only (stop after phase 0)?
2. Sync downloads? Recommendation: metadata only, never audio files.
3. Sync target: own cloud folder, Google Drive appData, or both.
4. Is YouTube import worth a domain, privacy policy, demo video and verification wait?
5. Who owns the Google Cloud project; is a public client ID acceptable?
6. Conflict policy: per-entry LWW (recommended).
7. Hard rule: the Google account never touches the yt-dlp path.
