# Backend contract

Psytify is a client. This page describes what it expects from a backend, so that you can point it at
your own service. The client opens connections to **one** origin only (the `api_base_url`, see the
[README](../README.md#configuration)): audio, video, downloads and cover art are all fetched from that
origin, never from third-party hosts.

**One exception, configurable in *Settings › Fonti* (Spotify by default):** Search can use Spotify's web-player catalog
even without signing in (or the Psytify server catalog when selected in *Settings › Fonti*), and desktop listeners can
optionally connect their own Spotify library. The client then reads `open.spotify.com` (web-player token, server time,
and bundle metadata), `api-partner.spotify.com` (GraphQL Pathfinder), `api.spotify.com` (account profile and top
tracks), the TOTP fallback gist on `api.github.com`, and covers from Spotify's image hosts, read-only. Spotify gives
names only: titles, artists, what is in a playlist. The audio still comes from the backend, song by song, through
`GET /v1/meta/search` and `POST /v1/meta/tracks/{id}/resolve`. See [Your Spotify library](../README.md#configuration).

The server is not part of this repository.

## Conventions

- JSON, UTF-8. Dates are RFC 3339 in UTC; identifiers are UUID v4.
- Lists are paginated with `limit` (1–100, default 20) and `offset`, and answer
  `{"items": [], "limit": 20, "offset": 0, "next_offset": 20}`; `next_offset` is `null` on the last page.
- Errors have the shape `{"error": "not_found", "message": "…", "request_id": "…"}`. The client reads
  `error` and the HTTP status; `message` is for logs.
- `429` carries `Retry-After` (seconds). `503` means a dependency of the backend is down; the client
  shows a notice and retries on demand.
- The client sends no cookies. Sign-in is optional and adds `Authorization: Bearer <jwt>` to the
  requests that need it (`/v1/me…`, `/v1/users…`, `/v1/friends…`).

## Endpoints used by the client

| Endpoint | Purpose |
|---|---|
| `GET /v1/catalog/tracks`, `/v1/catalog/tracks/{id}` | Browse and read tracks (`q`, `sort=recent\|title`) |
| `GET /v1/catalog/search?q=` | Search tracks, albums and artists |
| `GET /v1/catalog/albums`, `/v1/catalog/albums/{id}`, `GET /v1/catalog/artists/{id}` | Albums and artists |
| `GET /v1/releases/new?limit=&artists=` | Optional: new albums, singles and EPs of the last eight weeks, the followed artists first (see *New releases*) |
| `GET /v1/meta/search?q=`, `/v1/meta/artists?name=`, `/v1/meta/{artists,albums,playlists}/{id}` | Official-catalog metadata: search, artist pages with their full discography, albums, playlists |
| `POST /v1/meta/artists/{id}/open`, `POST /v1/meta/tracks/{id}/resolve` | Prepare an artist page; turn an official-catalog track into a playable one |
| `GET /v1/discover?q=`, `GET /v1/libraries/{identifier}`, `POST /v1/discover/{identifier}/import` | Open-licensed music from a public library |
| `GET /v1/sources?q=`, `/v1/sources/playlists…`, `POST /v1/sources/{source}/{id}/import` | Search and import from external sources |
| `GET /v1/tracks/{id}/stream-url` | Signed link to play a track (`quality=lossless\|standard`) |
| `GET /v1/tracks/{id}/download-url` | Signed link to save a track (`quality=low\|medium\|high\|lossless`); `403 not_downloadable` when the license does not allow it; `202` with `retry_after_secs` while a version is prepared |
| `GET /v1/tracks/{id}/video-url`, `POST /v1/tracks/{id}/video/prepare` | Optional music video |
| `GET /v1/tracks/{id}/lyrics` | Lyrics: `synced` (LRC) and/or `plain`; `found: false` is a `200` |
| `POST /v1/jam`, `GET /v1/jam/{code}/ws?name=` | Shared listening room (WebSocket) |
| `GET /v1/me` | Optional: who is signed in, with their profile (or `null`) |
| `PUT /v1/me/profile` | Create or update your profile: `handle` (3–30 of `a-z0-9_`, unique), `display_name`, `avatar_url`, `share_activity` |
| `PUT /v1/me/presence`, `DELETE /v1/me/presence` | What you are playing now (`track_id`, `position_ms`, `paused`); expires on its own |
| `POST /v1/me/listens` | A track you listened to (feeds recent listens and top artists) |
| `PUT /v1/me/playlists/{id}`, `DELETE /v1/me/playlists/{id}` | Publish or withdraw a public playlist (`name`, up to 500 `track_ids`) |
| `PUT /v1/me/playlists/{id}/cover`, `DELETE /v1/me/playlists/{id}/cover`, `GET /v1/me/playlist-covers` | Give a playlist an image of its own, take it away, list the account's images (see *Playlist covers*) |
| `GET /v1/users?q=` | Find people by username or name |
| `GET /v1/users/{handle}`, `GET /v1/users/{handle}/playlists/{id}` | A profile page and one of its public playlists |
| `GET /v1/friends`, `POST /v1/friends/{handle}`, `DELETE /v1/friends/{handle}` | Friends with what they are playing, incoming and outgoing requests; send or accept, decline or remove |
| `GET /v1/media?t=…`, `GET /v1/cover?url=…` | Media and cover bytes (see below) |

## Track

```json
{
  "id": "6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b",
  "title": "Low Tide",
  "track_no": 1,
  "duration_ms": 215000,
  "audio_format": "flac",
  "downloadable": true,
  "has_video": false,
  "video_ready": false,
  "artist": {"id": "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d", "name": "Marea", "fans": 120400},
  "album": {"id": "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e", "title": "Banchi di sabbia"},
  "licence": {"kind": "cc-by", "attribution": "Marea"},
  "cover_url": "https://example.org/cover.jpg",
  "created_at": "2026-10-01T09:30:00Z",
  "released_on": "2026-09-26",
  "original_released_on": null,
  "popularity": 18250
}
```

- `album` and `track_no` may be `null`; `cover_url` may be `null` (the client draws a cover itself).
- `audio_format`: `flac`, `mp3`, `ogg`, `wav`, `m4a`.
- `licence.kind` is one of `owned`, `cc0`, `cc-by`, `cc-by-sa`, `cc-by-nc`, `cc-by-nc-sa`, `cc-by-nd`,
  `cc-by-nc-nd`, `public-domain`, `live-trade`, `licensed-agreement`, `external`. The client shows the
  attribution for every `cc-by*` license.
- `downloadable` says whether the track can be saved offline. The client also offers the download for a track whose
  `licence.kind` is `external` (owner decision, 2026-12-13; `core/src/api/models.rs`, `Track::can_download`), because
  copies saved in `config.json` before the server allowed it still carry `false`. A backend that refuses answers
  `403 not_downloadable` and the download is shown as failed.
- `created_at` is when the track entered the catalogue (imported, indexed, re-indexed). It orders «Aggiunti di
  recente» and nothing else: the client never reads it as a release date.

### Release dates and «Nuova uscita»

The client labels a release «Nuova uscita» only from an **original release date**, never from `created_at`
(`core/src/novelty.rs`, one pure rule used by the desktop and the phone):

- `released_on` (optional): the release date of this track's album or single, `YYYY-MM-DD`. `YYYY-MM` and `YYYY`
  are accepted but too coarse to call anything new. An ISO time after the day is ignored.
- `original_released_on` (optional): the date the music was first published, sent when the release is a later
  edition (remaster, reissue, deluxe, anniversary). Send it whenever the backend knows it.
- A release is new only if its date is valid, precise to the day, no more than 2 days in the future and no more
  than 56 days (eight weeks) in the past, its title is not marked as an edition (`Remaster(ed)`, `Deluxe`,
  `Anniversary`, `Reissue`, `Expanded`, `Edition`, a year at least 5 years older than the date, …) unless
  `original_released_on` vouches for a recent original, and the two dates, if both are sent, agree.
- Anything else is not new: a missing, malformed, future or coarse date, a date that is only `created_at`, two
  dates that disagree (the earliest is kept as the original and the release is called ambiguous).
- A backend that sends neither field gets no «Nuova uscita» label and no «Novità» unread count at all, on
  purpose: the client degrades to a neutral kicker («Scelto per te») rather than guess. The album endpoints
  already carry `released_on`; the recent-tracks list (`GET /v1/catalog/tracks?sort=recent`) must carry it per
  track to light the label up.

### Which new release leads the Home

Only releases that pass the rule above are ranked as new (`core/src/feed.rs`, `rank`; the desktop and the phone
share it). The order follows the person's taste, not the service's charts, so one very popular artist the person
never plays does not lead the Home week after week. Among the new releases:

1. releases by artists the person follows;
2. then by the artists the person plays (the play counts the client keeps locally), a play `d` days old
   weighing `30 / (30 + d)` of a play today; an artist the server marks `followed` (it was passed in `artists`)
   is in this step too;
3. then by artists heard next to theirs: featured on the tracks the person plays (`feat.`, `ft.`, `with …` in a
   title), or featuring one of their artists;
4. within each of those steps, the closest first (the most weighted plays);
5. then, for artists the person does not know: the freshest week of original release date first, then the order
   of magnitude of the artist's optional `fans`, then the newest date, then the exact `fans` and `popularity`;
6. then the most recently added.

Then two rules keep the Home varied:

- **Spread**: two releases of one artist stay at least six places apart where the others allow it, so one artist
  never fills the first shelf or the carousel; nothing is dropped.
- **Rotating lead**: the release shown large (and first in the carousel) turns once a day among the first three
  new releases of the top step (`feed::lead`): the same day always gives the same lead.

- `artist.fans` (optional, a non-negative integer): how many fans the artist has across the service (the
  official catalogue's count). It is the one popularity both sources share (the recent tracks and the new
  releases below), so it is compared first.
- `popularity` (optional, a non-negative integer): how popular the track is across the service (today the
  official catalogue's rank). Larger is more popular; the client only compares values from the same response
  and takes a release's highest track value. The recent-tracks list (`GET /v1/catalog/tracks?sort=recent`) is
  where it matters.
- Both are read leniently: absent, `null`, a numeric string or a whole float are accepted, and anything else
  (a negative number, an object) is treated as unknown rather than failing the list. The client then ranks by
  the other steps and never treats a missing value as a signal.
- When no release is new, the Home shows the release of most interest to the person (followed, then played,
  then heard next to theirs, then popular, then the most recently added) under «Scelto per te», never «Nuova
  uscita».

### New releases

`GET /v1/releases/new?limit=50&artists=<id>,<id>,…` is the backend's own list of new releases. The client asks it
with the Home (again at a later visit when the followed artists changed or after 30 minutes, never per frame).
In `artists` it passes up to 40 ids, comma-separated, of the person's artists, the most relevant first: the
followed artists they play (most played first), then up to 12 artists they play without following, then the
other followed artists, then the rest of the played ones (`feed::release_artists`). Each is sent by its catalogue
UUID and, right after it, by its official catalogue (Deezer) id when the client knows it (from the artist's
official sheet opened in this session). The production server matches the official ids today; accepting catalogue
UUIDs too is requested, and it matters more now that played artists are sent: without it the list stays the
service's most popular for an artist whose sheet was not opened. With no followed or played artist the parameter is
left out. Because the server echoes every passed artist as `followed`, «Novità» shows the releases of the artists
the person follows and of those they play.

The production server answers (`GET /v1/releases/new?limit=3`, 2026-12-11, cover addresses shortened):

```json
{"from":"2026-10-16","to":"2026-12-11","items":[
 {"id":1158800201,"title":"Rien à prouver","artist":{"id":1191615,"name":"Jul"},
  "cover_url":"https://cdn-images.dzcdn.net/images/cover/…/1000x1000-000000-80-0-0.jpg","released_on":"2026-12-04",
  "kind":"album","track_count":null,"fans":20485,"artist_fans":11471502,"followed":false},
 {"id":1158800301,"title":"Bellissima","artist":{"id":1191615,"name":"Jul"},"cover_url":"…",
  "released_on":"2026-12-03","kind":"single","track_count":null,"fans":108,"artist_fans":11471502,"followed":false}]}
```

- The items are the albums, singles and EPs released between `from` and `to` (eight weeks), with full original
  dates, no reissues and no future dates, sorted: the artists passed in `artists` first, then by the artist's
  fans, then the newest.
- `id` and `artist.id` are the **official catalogue's numeric ids** (JSON numbers), not catalogue UUIDs. `kind` is
  `album`, `single` or `ep`; `fans` is the release's fans, `artist_fans` the artist's; `followed` says the artist
  is one of those passed in `artists`; `track_count` is `null` in the list.
- **Opening and playing**: such a release is an official album. It opens on the same page as an official album
  of the search, `GET /v1/meta/albums/{id}` (`{album, tracks}`, the tracks with numeric ids, `duration_ms`,
  `cover_url`, maybe `released_on`, `popularity`); `GET /v1/catalog/albums/{numeric}` answers 400 and is never
  asked. Its tracks have no audio until `POST /v1/meta/tracks/{id}/resolve` (which finds the audio and imports the
  track into the catalogue): «Riproduci» on the Home opens the album and plays it through that same resolve flow
  as soon as its tracks arrive (`ExternalCmd::PlayRelease`). The artist's name on the Home's hero opens their page
  through `POST /v1/meta/artists/{id}/open`.
- **Parsed defensively** (`core/src/api/releases.rs`, tested with the answer above): `id` (or `album_id`) may be
  a JSON number or a numeric string (an official id, kept with that origin and never mixed with catalogue
  UUIDs: the feed names such a release by a synthetic UUID of version 0, which no catalogue id can equal) or a
  UUID string (a catalogue album, opened on its album page and played with `PlayAlbum`). Only `id`, `title` (or
  `name`) and an artist `name` (`artist`, or the first named one of `artists`) are required; `artist.id` may be
  a number, a numeric string, a UUID or absent. Everything else is optional: `cover_url` (or `cover`,
  `image_url`), `released_on` (or `release_date`), `original_released_on`, `kind` (or `record_type`, `type`;
  anything unknown reads as an album), `fans`, `artist_fans` (or `artist.fans`), `followed` (a boolean, else
  false), `popularity` (or `rank`), `track_count` (or `nb_tracks`). Unknown fields are ignored; a field of the
  wrong type is read as absent; an item that lacks a required field is skipped alone, never the whole list; the
  same id twice keeps the first. A bare array instead of the envelope is accepted; an object without an `items`
  array is an invalid answer.
- **Checked again**: the client does not take the list's word for «new». Each item passes the same novelty rule
  as the recent tracks (above); one that fails it (an old classic, a reissue, an undated or future release) is
  left out of the Home. An item that is also among the recent tracks becomes one release with them: same
  catalogue album id, or (the ids of the two sources never match) the same artist name and title, ignoring case,
  spaces and punctuation; that release keeps the catalogue's id and tracks, so it plays without resolving, and the
  dates of both sources must agree.
- **Ranked by the client**, with the order above, together with the recent tracks; the server's order is not
  kept. `followed: true` counts as followed. The artist of a release known only from the list has an official id,
  so the client's own follows and play counts recognise that artist by name. Among equals, `artist_fans`, then the
  release's popularity, then the release's own `fans` decide.
- **Optional**: an older server answers `404`; then, or on any error or timeout, the client silently falls back
  to the recent tracks alone (no message, no retry button), and asks again at the next Home visit that
  qualifies.

## Signed links

`stream-url`, `download-url` and `video-url` answer:

```json
{"kind": "stream", "url": "/v1/media?t=…", "expires_at": "2026-10-01T09:35:00Z"}
```

- `url` is relative to the backend origin (an absolute URL is accepted too). The client joins it with
  `api_base_url`, and never logs it or writes it to disk.
- The target must support `Range` requests: playback starts before the file is complete, and seeking
  re-requests the byte range.
- When the target answers `401` or `403` the link has expired: the client asks for a new one and
  retries **once**.
- `download` links also carry `format` and `quality`, which say what is actually delivered.
- While a download version is prepared the endpoint answers `202`; the client waits `Retry-After` (header) or
  `retry_after_secs` (JSON body), 1 to 10 seconds, and asks again, up to 90 times.
- The target of a download link must answer with the audio bytes. A `200` whose body is empty or starts like an
  HTML, XML or JSON document (an error page) is refused by the client and nothing is saved.
- `video` links also carry `height`.
- `video` links may also carry `video`, an object that says what the served video is: `title` and `channel`
  (the upload's own), `duration_ms` and `still_image` (a still picture with the song). Optional: when it is there the
  client judges it (`core/src/clip_pick.rs`) and shows the video in the cover's place only if it is a music video
  of the track (official video, then live; never a lyric video, an audio upload, a cover, a sped-up or slowed
  version); when it is missing the video is trusted as it comes. The server should prefer the official music
  video, then a live recording, and send no lyric video at all. Every field of `video` is optional: the first
  version served while the video is still being downloaded (`/video-file/360`) may carry only a thumbnail, and an
  object without a `title` is treated as not described (trusted).
- `video-url` and `video/prepare` for a track without a music video answer `404 not_found`: the client shows the
  cover or the lyrics and reports nothing. `video/prepare` is also sent for tracks with `has_video: false`; a
  `2xx` tells the client the track has one after all, and it starts offering the video. `video-url` may answer
  `202` while the video is prepared: the client asks again after 2, 4, 8, 15… seconds (at most six times), and
  re-asks every 6 then 15 seconds (about three minutes) until it gets the 720p version.

## Media and covers

- `GET /v1/media?t=<token>` returns `200`, `206` or `416` with `Content-Type`, `Content-Length`,
  `Content-Range` and `Accept-Ranges`. An invalid, tampered or expired token is `403`.
- `GET /v1/cover?url=<cover_url>` returns the image bytes (a size limit and a host allowlist are the
  backend's responsibility).

Serving everything through the backend keeps the client's network footprint to a single host and lets
the operator apply caching, authorization and rights checks in one place.

## Playlist covers

A person can choose any image on their device as the image of one of their playlists. The client sends
the file as it is (it never asks the person to convert it) and the backend turns it into a small WebP.
Signing in is required: the image is kept with the account, and the client explains that when someone who
is signed out asks to change it.

The playlist `{id}` is the UUID the client created. The client keeps playlists on the device, so the
backend may never have seen it: the endpoints work for private playlists too (the first `PUT` for an id
creates the cover record for that caller; it does **not** publish the playlist or make anything visible to
anyone). `403` is for an id whose cover belongs to someone else.

```
PUT /v1/me/playlists/{id}/cover
Authorization: Bearer <jwt>
Content-Type: image/png

<the file's bytes>
```

- The body is the **raw file**, not a form. `Content-Type` is the image's own (`image/png`, `image/jpeg`,
  `image/webp`, `image/gif`, `image/bmp`) and `application/octet-stream` for anything else (AVIF, HEIC); it
  is a hint, not trusted. At most **10 MB**.
- Same Clerk bearer as the other `/v1/me/*` calls; only the owner can change a cover.
- The server finds the format from the **magic bytes**, decodes it, applies the EXIF orientation, strips
  every metadata block, refuses an image of more than **40 megapixels** once decoded, fits it inside
  1024 x 1024 (the server may use 768) without upscaling, keeps the alpha channel and stores WebP under its
  content hash. The client crops to a square when it draws, so the stored image may be any aspect ratio.
- `200`:

```json
{"cover_url": "/v1/user-media/covers/3f9a….webp", "cover_version": 4}
```

  `cover_url` is relative to the API base (an absolute address on the same origin is accepted too).
  `cover_version` is an integer that grows each time the playlist's cover changes; the client adds it to the
  address as `?v=`, so a replaced image is never taken from a cache.
- `GET cover_url` is public (the client fetches covers without credentials), must be on the same origin as
  the API (the client reads nothing else as a playlist cover) and may be cached for a long time, since the
  address changes with the content.

```
DELETE /v1/me/playlists/{id}/cover
```

`204 No Content`; removing a cover that is not there is not an error. Deleting a playlist
(`DELETE /v1/me/playlists/{id}`) also drops its cover, and the client sends a `DELETE …/cover` when a
playlist that had one leaves the library.

```
GET /v1/me/playlist-covers
→ [{"playlist_id": "<uuid>", "cover_url": "/v1/user-media/covers/….webp", "cover_version": 4}]
```

The images of every playlist of the account, private ones included. The client reads it after each
sign-in (and when the Library asks for it) so a playlist shows its image on a new device. It gives an
image to a playlist that has none and replaces an older one; it never takes one away, and an entry it
cannot read is skipped.

Public playlist objects (`GET /v1/users/{handle}/playlists/{id}`, and the `playlists` of a user page) carry
`"cover_url": string | null`. `null` means no custom cover: the client draws the playlist's own generated
art (the first cover its tracks have). A cover chosen for a private playlist shows on it as soon as the
playlist is published.

Errors: the client maps the **HTTP status** to an Italian message and treats the body as optional (its shape
is not fixed; a proxy may answer with a page, and an unexpected body is never a failure):

| Status | Meaning |
|---|---|
| `400` | the bytes do not decode as an image |
| `401` | missing or expired token (the client signs in again) |
| `403` | the id belongs to someone else |
| `404` | the route or the owner is unknown |
| `413` | more than 10 MB |
| `415` | the magic bytes are not a supported format |
| `422` | more than 40 megapixels once decoded |

For any other status the client reads a plain-string `error` (or `code`) from a JSON body, if there is one.

## Jam (shared listening)

A room holds up to 8 people who listen to the same queue in sync. The server only relays track
identifiers, position and members; each client resolves its own `stream-url`.

Client → server (JSON over the WebSocket):

```json
{"type": "state", "queue": ["<track id>"], "index": 0, "position_ms": 73500, "playing": true}
```

Server → client: `welcome` (your id, the code, members, last state or `null`), `members`, `state`
(the same fields plus `from` and `at_ms`) and `error` (`bad_message`, `invalid_state`, `not_in_room`,
`rate_limited`). At most 500 queued tracks and 10 messages per second per connection.

## Sign-in

Optional. The client has its own sign-in form and talks to the identity provider (Clerk) as a native
app: password, email code, or GitHub, Google and Discord through the system browser with a loopback
redirect. It sends the short-lived session token as a bearer. The backend validates it (signature,
issuer, expiry, and that it is a native session rather than a web one). Browsing and playback do not
require sign-in.

## Profiles and friends

A profile page always shows username, name, avatar, friend count, public playlists and mutual
friends. What someone is playing now, their recent listens and top artists of the last 30 days are
visible only to their friends, and only while they share activity (`share_activity`). `relation`
tells the client which button to show: `self`, `friend`, `incoming`, `outgoing` or `none`.

## Health

`GET /health` (liveness) and `GET /ready` (dependencies) are conventional for the operator and are not
called by the client.

## Rights

Every track served must have a documented source and license. The backend decides whether a track is
downloadable; the client only reflects that decision.
