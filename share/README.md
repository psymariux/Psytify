# Psytify Share & Collaborative Playlists Worker

Cloudflare Worker serving dark Psytify share pages (`sharemusic.psymariux.dev`) and the D1-backed collaborative playlists API (`/api/v1/collab/...`).

## Routes

- `GET /listen?track=<id>&t=<epoch_ms>&title=...&artist=...&cover=...`: track listen-along landing page (`psytify://listen?...`)
- `GET /jam?code=<code>`: Jam session invite landing page (`psytify://jam?code=...`)
- `GET /p/<handle>`: the playlists that person made public (`public: true`). A browser gets a page; a client that asks for `Accept: application/json` (or `?format=json`) gets `{ handle, playlists: [{ id, slug, title, owner_handle, owner_name, cover_url, track_count, updated_at, path }] }`, most recently changed first, at most 100.
- `PATCH /p/<handle>/<slug>` with `{ "public": true | false }`: lists the playlist on the profile or takes it off. Owner token only (`Authorization: Bearer`); 401 without it, 403 for anyone else. It does not change `updated_at`, so it never makes an owner's republish stale.
- `GET /p/<handle>/<slug-or-playlist-id>`: public / shared playlist landing page, by the playlist's name (`/p/mario/notti-d-estate-k7qxm3wd9hf2ra4n`) or, for the links published before names, by id. The slug is looked up first, then the id.
- (Same route, details) public / shared playlist landing page (`psytify://playlist/<handle>/<id>`). If the playlist is stored here and the handle in the URL is not its owner, the page is a 404; the owner shown is always the stored one.
- `GET /collab/<invite-code>`: collaborative playlist invite landing page (`psytify://collab/<invite-code>`). It never accepts anything: acceptance happens inside the app, after the user confirms.
- `GET /.well-known/assetlinks.json`: Android App Links (see below)
- `/api/v1/collab/...`: D1 collaborative playlists REST API (see below)

## Opening the app directly

Share links must open Psytify, not stay in a browser.

- **Android App Links.** `GET /.well-known/assetlinks.json` (`Content-Type: application/json`) declares `delegate_permission/common.handle_all_urls` for package `dev.psytify.app` and the SHA-256 fingerprint(s) of the signing certificate. The default is the release certificate (CN=Psytify, read from the v0.8.6 APK). Override or extend it with the `ANDROID_CERT_SHA256` variable in `wrangler.toml` `[vars]` (comma-separated, `AA:BB:...` form; malformed entries are ignored, an empty result falls back to the default), for example to add a Play App Signing key. The app manifest needs `android:autoVerify="true"` intent filters for `https://sharemusic.psymariux.dev` on `/listen`, `/jam`, `/p/` and `/collab/`; once verified, Android opens those links in the app without ever loading the page.
- **Everywhere else (desktop, Discord, browsers without a verified link).** The link has to pass through the browser once, so each page bounces straight into the app with a script-free `<meta http-equiv="refresh" content="0;url=psytify://...">` (the CSP keeps `script-src 'none'`). The deep link is HTML-escaped in the attribute. The page still shows a short "Apertura di Psytify…" line with the "Apri in Psytify" button and "Scarica Psytify" for people without the app. Error pages (400/404) do not try to open the app.

## Playlist slugs and public playlists

- Every published playlist gets a **slug**: its title as lowercase ASCII words joined by hyphens (accents folded, symbols dropped, at most 47 characters) plus `-` and 16 random characters, 80 bits (`notti-d-estate-k7qxm3wd9hf2ra4n`). It is unique per owner (`lower(owner_handle)`, `slug`). The random tail is deliberate: a playlist that is not public is reachable only through its link, so the link must stay unguessable. The slug is assigned once (a republish or a rename keeps it) and a playlist published before slugs gets one on its next publish.
- The UUID remains the internal id and keeps working in links, in `psytify://playlist/<handle>/<id>` and in every `/api/v1/collab/playlists/<id>` call. `GET /api/v1/collab/by-slug/<handle>/<slug>` returns the same bundle as `GET /playlists/<id>`; the app uses it to resolve a pasted or opened slug link.
- Playlist objects carry `slug` and `public`. `POST /api/v1/collab/playlists` accepts an optional boolean `public` (create and republish); omitted on a republish it leaves the flag as it was. New playlists are private.
- Migration `0002_slug_public.sql` adds `slug` and `public` to `collab_playlists`: `npx wrangler d1 migrations apply psytify-collab --remote` before deploying this version.

## Who can edit a playlist (auth model)

There are no accounts: a request proves who it is with a **bearer token** (`Authorization: Bearer <token>`) that the Worker mints once and stores only as a SHA-256 hash in D1.

- Publishing a playlist (`POST /api/v1/collab/playlists`) returns an owner `auth_token` in the response, once. The app keeps it in `collab.json` next to `session.json`, never in `config.json`.
- Accepting an invite (`POST /api/v1/collab/accept`) returns a collaborator `auth_token`, once. The invite code is only the right to join; it never edits anything by itself.
- Add/remove tracks need the owner or an active collaborator token. Republishing, rotating the invite code and revoking a collaborator need the owner token. Anonymous calls get 401, wrong or revoked tokens get 403.
- **Collaborators can remove any track, including the ones the owner added.** This is intended: a collaborative playlist is a shared list. The owner can always re-add or revoke.
- The public playlist link (`/p/<handle>/<id>`) and anonymous `GET /api/v1/collab/playlists/<id>` never include the invite code, otherwise a shared link would hand out edit rights. Only the owner's token unlocks it.
- A handle can be claimed once per playlist (matched case-insensitively): an invite holder cannot take over an active collaborator, and a revoked collaborator cannot rejoin under the same handle. Revoking also rotates the invite code, so the revoked person cannot come back under another handle with the old link.
- Handles are display labels, not verified identities. Format: 2-40 characters of `A-Z a-z 0-9 . _ -`, alphanumeric at both ends (`..` or `.a` are rejected).
- Page images come only from the owner-set playlist cover, never from a collaborator's track art.

## API reference (changes that matter to clients)

All `POST` bodies must be `Content-Type: application/json` (otherwise 415) and at most 512 000 bytes (otherwise 413, checked from `Content-Length` first, then while streaming). Invalid JSON is 400.

- `POST /api/v1/collab/playlists`: create (201, returns `auth_token`, `playlist.updated_at`) or, when `id` already exists, republish (owner token).
  - **Republish precondition.** When the body has a `tracks` array it replaces the playlist's tracks, so it must carry `if_updated_at` (integer): the `playlist.updated_at` the owner last received. Missing: `428 {code:"precondition_required"}`. Not an integer: 400. Playlist changed since (a collaborator added or removed a track, or the owner republished from elsewhere): `409 {code:"playlist_changed", current_updated_at}`; the client must `GET /playlists/<id>`, merge and retry with the new value. A body without `tracks` (title/cover only) needs no precondition. Max 500 tracks; extras are dropped.
- `POST /api/v1/collab/accept`: `{invite_code, handle, display_name?}`. 409 `Troppi collaboratori` when the playlist already has 50 active members (owner included); 409 when the handle is taken; 403 when the handle was revoked.
- `POST /api/v1/collab/playlists/<id>/revoke`: owner token, `{ "handle": "luca" }` (case-insensitive). 200 with the full playlist as owner sees it, plus a top-level `invite_code`: **the invite code is rotated automatically**, the previous link stops working. `DELETE /api/v1/collab/playlists/<id>/collaborators/<handle>` is kept for compatibility and behaves identically.
- `POST /api/v1/collab/playlists/<id>/invite`: rotate the code manually; `{invite_code}`. It does not change `updated_at`.
- Adding or removing a track changes `playlist.updated_at`.

Publishing writes tracks with multi-row inserts (6 tracks per statement, D1's 100 bound-parameter limit) inside one `batch()`; 500 tracks are about 85 statements, within the 100-statement batch size, so a publish stays all-or-nothing. If the cap ever grows past that, `runAll` splits into batches of 100 and a failure in a later batch would leave a partial write.

## Abuse protection: rate limiting

The Worker only enforces payload and membership limits. Add a Cloudflare rate-limiting rule for the API in the dashboard (Security > WAF > Rate limiting rules); it is **not** created by this repo. Suggested rule:

- Expression: `(http.host eq "sharemusic.psymariux.dev" and starts_with(http.request.uri.path, "/api/v1/collab/"))`
- Characteristics: IP; 60 requests per 1 minute; action Block (or Managed Challenge) for 10 minutes.
- Optionally a stricter rule (10 per minute) on `POST /api/v1/collab/accept` and `POST /api/v1/collab/playlists`, the endpoints that create rows.

`workers_dev = false`: the Worker is reachable only on `sharemusic.psymariux.dev`, not on a `*.workers.dev` hostname that would bypass the rule.

## Third-party requests

The pages load the Geist fonts from Google Fonts (`fonts.googleapis.com`, `fonts.gstatic.com`, allowed by the CSP). Visitors' IPs are therefore visible to Google; self-hosting the fonts is not done yet.

## Prerequisites

1. A Cloudflare account with the `psymariux.dev` zone active.
2. Node.js 22.6+ (24 recommended: tests use `node:sqlite` and native TypeScript stripping) and Wrangler installed:
   ```bash
   cd share
   npm install
   npx wrangler login
   ```

## D1 Database Setup

1. Create the production D1 database:
   ```bash
   npx wrangler d1 create psytify-collab
   ```
2. Copy the printed `database_id` into `share/wrangler.toml`:
   ```toml
   [[d1_databases]]
   binding = "DB"
   database_name = "psytify-collab"
   database_id = "<YOUR_DATABASE_ID>"
   migrations_dir = "migrations"
   ```
3. Apply the schema migrations locally (for dev) and remotely (production):
   ```bash
   npx wrangler d1 migrations apply psytify-collab --local
   npx wrangler d1 migrations apply psytify-collab --remote
   ```

## Domain

`sharemusic.psymariux.dev` is a Workers **custom domain** (`custom_domain = true` in `wrangler.toml`): `wrangler deploy` creates its DNS record and certificate in the `psymariux.dev` zone, so there is no DNS record to add by hand.

Live since 2026-12-16: D1 database `psytify-collab` (`f8b2a3a7-6382-45c0-a1c1-e59908fe1512`, region EEUR, migrations `0001` and `0002` applied).

## Local Development & Tests

Run automated tests (no network or Cloudflare account required):
```bash
cd share
npm test
# or directly:
node --test test/*.test.ts
```

Run the Worker locally with local D1:
```bash
npx wrangler dev
```

## Deploy

From scratch:

1. `cd share && npm install && npx wrangler login`
2. Only for a new account: `npx wrangler d1 create psytify-collab`, then put the printed `database_id` in `wrangler.toml` (the current one is already there).
3. `npx wrangler d1 migrations apply psytify-collab --remote` (applies every file in `migrations/`; never edit an applied one, add `0003_*.sql` instead).
4. Nothing to do for DNS: the custom domain is created by the deploy (see «Domain»).
5. Optional: set `ANDROID_CERT_SHA256` (extra signing certificates) and `DOWNLOAD_URL` in `[vars]`.
6. `npx wrangler deploy`
7. Add the rate-limiting rule above.
8. Check `curl -s https://sharemusic.psymariux.dev/.well-known/assetlinks.json` and, on a device, `adb shell pm get-app-links dev.psytify.app`.

Updates: `npm test && npx tsc --noEmit`, apply any new migration with `--remote`, then `npx wrangler deploy`.
