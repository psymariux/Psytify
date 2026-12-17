-- Playlist slugs for readable share links (`/p/<handle>/<slug>`) and the public flag that puts a
-- playlist on its owner's profile. The UUID stays the internal id and keeps working in old links.
-- Rows published before this migration have no slug until their owner republishes: their link is
-- still `/p/<handle>/<uuid>`.

ALTER TABLE collab_playlists ADD COLUMN slug TEXT;
ALTER TABLE collab_playlists ADD COLUMN public INTEGER NOT NULL DEFAULT 0;

CREATE UNIQUE INDEX IF NOT EXISTS idx_collab_playlists_owner_slug
    ON collab_playlists (lower(owner_handle), slug)
    WHERE slug IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_collab_playlists_public
    ON collab_playlists (lower(owner_handle), updated_at)
    WHERE public = 1;
