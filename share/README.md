# Psytify Share & Collaborative Playlists Worker

Cloudflare Worker serving dark Psytify share pages (`sharemusic.psymariux.dev`) and the D1-backed collaborative playlists API (`/api/v1/collab/...`).

## Routes

- `GET /listen?track=<id>&t=<epoch_ms>&title=...&artist=...&cover=...` — Track listen-along landing page (`psytify://listen?...`)
- `GET /jam?code=<code>` — Jam session invite landing page (`psytify://jam?code=...`)
- `GET /p/<handle>/<playlist-id>` — Public / shared playlist landing page (`psytify://playlist/<handle>/<id>`)
- `GET /collab/<invite-code>` — Collaborative playlist invite landing page (`psytify://collab/<invite-code>`)
- `/api/v1/collab/...` — D1 collaborative playlists REST API

## Who can edit a playlist (auth model)

There are no accounts: a request proves who it is with a **bearer token** (`Authorization: Bearer <token>`) that the Worker mints once and stores only as a SHA-256 hash in D1.

- Publishing a playlist (`POST /api/v1/collab/playlists`) returns an owner `auth_token` in the response, once. The app keeps it in `collab.json` next to `session.json`, never in `config.json`.
- Accepting an invite (`POST /api/v1/collab/accept`) returns a collaborator `auth_token`, once. The invite code is only the right to join; it never edits anything by itself.
- Add/remove tracks need the owner or an active collaborator token. Republishing metadata, rotating the invite code and revoking a collaborator need the owner token. Anonymous calls get 401, wrong or revoked tokens get 403.
- The public playlist link (`/p/<handle>/<id>`) and anonymous `GET /api/v1/collab/playlists/<id>` never include the invite code, otherwise a shared link would hand out edit rights. Only the owner's token unlocks it.
- A handle can be claimed once per playlist: an invite holder cannot take over an active collaborator, and a revoked collaborator cannot rejoin under the same handle. Rotate the code (`POST .../invite`) to invalidate a leaked link.
- Handles are display labels, not verified identities.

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

## DNS & Custom Route

In Cloudflare Dashboard → `psymariux.dev` → DNS:
- Ensure an `A` or `AAAA` proxied (orange cloud) DNS record exists for `sharemusic` (e.g., `AAAA sharemusic 100::` proxied) so the Worker route `sharemusic.psymariux.dev/*` in `wrangler.toml` receives traffic.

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

```bash
cd share
npx wrangler deploy
```
