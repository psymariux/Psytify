-- Collaborative playlists schema for Psytify Share Worker (Cloudflare D1 / SQLite).

CREATE TABLE IF NOT EXISTS collab_playlists (
    id TEXT PRIMARY KEY,
    owner_handle TEXT NOT NULL,
    owner_name TEXT NOT NULL,
    title TEXT NOT NULL,
    cover_url TEXT,
    invite_code TEXT UNIQUE,
    owner_token_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_collab_playlists_invite
    ON collab_playlists (invite_code);

CREATE INDEX IF NOT EXISTS idx_collab_playlists_owner
    ON collab_playlists (owner_handle, id);

CREATE TABLE IF NOT EXISTS collab_members (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    playlist_id TEXT NOT NULL REFERENCES collab_playlists(id) ON DELETE CASCADE,
    handle TEXT NOT NULL,
    display_name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner', 'collaborator')),
    token_hash TEXT NOT NULL,
    joined_at INTEGER NOT NULL,
    revoked_at INTEGER,
    UNIQUE (playlist_id, handle)
);

CREATE INDEX IF NOT EXISTS idx_collab_members_playlist_active
    ON collab_members (playlist_id, revoked_at);

CREATE TABLE IF NOT EXISTS collab_tracks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    playlist_id TEXT NOT NULL REFERENCES collab_playlists(id) ON DELETE CASCADE,
    track_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    artist_id TEXT NOT NULL,
    artist_name TEXT NOT NULL,
    album_id TEXT,
    album_title TEXT,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    cover_url TEXT,
    audio_format TEXT NOT NULL DEFAULT 'm4a',
    has_video INTEGER NOT NULL DEFAULT 0,
    downloadable INTEGER NOT NULL DEFAULT 0,
    added_by_handle TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    UNIQUE (playlist_id, track_id)
);

CREATE INDEX IF NOT EXISTS idx_collab_tracks_playlist_pos
    ON collab_tracks (playlist_id, position, id);
