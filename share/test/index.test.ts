import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  type D1DatabaseLike,
  type D1PreparedStatementLike,
  type Env,
  escapeHtml,
  handleRequest,
  sanitizeHttpsUrl,
} from "../src/index.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const MIGRATION_SQL = fs.readFileSync(path.join(__dirname, "../migrations/0001_collab.sql"), "utf8");

function createMockD1(): D1DatabaseLike {
  const sqlite = new DatabaseSync(":memory:");
  sqlite.exec("PRAGMA foreign_keys = ON;");
  sqlite.exec(MIGRATION_SQL);

  const makeStmt = (sql: string, params: unknown[] = []): D1PreparedStatementLike => ({
    bind(...values: unknown[]) {
      return makeStmt(sql, values.map((v) => (v === undefined ? null : v)));
    },
    async first<T>(colName?: string): Promise<T | null> {
      const stmt = sqlite.prepare(sql);
      const row = (stmt.get(...(params as [])) as Record<string, unknown> | undefined) ?? null;
      if (!row) return null;
      if (colName) return (row[colName] as T) ?? null;
      return row as T;
    },
    async all<T>(): Promise<{ results: T[] }> {
      const stmt = sqlite.prepare(sql);
      const results = stmt.all(...(params as [])) as T[];
      return { results };
    },
    async run() {
      const stmt = sqlite.prepare(sql);
      const info = stmt.run(...(params as []));
      return { success: true, meta: { changes: Number(info.changes) } };
    },
  });

  return {
    prepare(query: string) {
      return makeStmt(query);
    },
    async batch(statements: D1PreparedStatementLike[]) {
      sqlite.exec("BEGIN");
      try {
        const out: unknown[] = [];
        for (const stmt of statements) out.push(await stmt.run());
        sqlite.exec("COMMIT");
        return out;
      } catch (err) {
        sqlite.exec("ROLLBACK");
        throw err;
      }
    },
  };
}

function req(urlPath: string, init?: RequestInit): Request {
  return new Request(`https://sharemusic.psymariux.dev${urlPath}`, init);
}

const TRACK_A = {
  id: "11111111-1111-4111-8111-111111111111",
  title: "By Myself",
  artist_id: "22222222-2222-4222-8222-222222222222",
  artist_name: "Linkin Park",
  album_id: "33333333-3333-4333-8333-333333333333",
  album_title: "Hybrid Theory",
  duration_ms: 190_000,
  cover_url: "https://cdn.example.test/cover.jpg",
  audio_format: "flac",
  has_video: false,
  downloadable: true,
};

const TRACK_B = {
  id: "44444444-4444-4444-8444-444444444444",
  title: "Numb",
  artist_id: "22222222-2222-4222-8222-222222222222",
  artist_name: "Linkin Park",
  duration_ms: 185_000,
};

test("renders dark Psytify /listen page with OG tags and deep link", async () => {
  const env: Env = { DB: createMockD1() };
  const trackId = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
  const res = await handleRequest(
    req(
      `/listen?track=${trackId}&t=1700000000123&title=In+The+End&artist=Linkin+Park&cover=${encodeURIComponent("https://cdn.example.test/art.jpg")}`,
    ),
    env,
  );
  assert.equal(res.status, 200);
  const html = await res.text();
  assert.match(html, /#0B0B0C/);
  assert.match(html, /#151517/);
  assert.match(html, /#B5A08A/);
  assert.match(html, /Geist/);
  assert.match(html, /<meta property="og:title" content="In The End · Linkin Park — Psytify" \/>/);
  assert.match(html, /<meta property="og:image" content="https:&#x2F;&#x2F;cdn\.example\.test&#x2F;art\.jpg" \/>/);
  assert.match(html, /href="psytify:&#x2F;&#x2F;listen\?track=aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa&amp;t=1700000000123"/);
  assert.match(html, /Apri in Psytify/);
  assert.match(html, /Scarica Psytify/);
  assert.equal(res.headers.get("X-Frame-Options"), "DENY");
  assert.match(res.headers.get("Content-Security-Policy") ?? "", /script-src 'none'/);
});

test("rejects invalid /listen track ID and neutralizes XSS payloads in params", async () => {
  const env: Env = { DB: createMockD1() };
  const bad = await handleRequest(req("/listen?track=not-a-uuid"), env);
  assert.equal(bad.status, 400);

  const trackId = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
  const xssTitle = `"><script>alert(1)</script><img src=x onerror=alert(2)>`;
  const res = await handleRequest(
    req(
      `/listen?track=${trackId}&title=${encodeURIComponent(xssTitle)}&artist=${encodeURIComponent("<b>bad</b>")}&cover=${encodeURIComponent("javascript:alert(1)")}`,
    ),
    env,
  );
  assert.equal(res.status, 200);
  const html = await res.text();
  assert.ok(!html.includes("<script>alert(1)</script>"));
  assert.ok(!html.includes("javascript:alert(1)"));
  assert.ok(!html.includes("<b>bad</b>"));
  assert.ok(html.includes(escapeHtml("<b>bad</b>")));
  assert.equal(sanitizeHttpsUrl("javascript:alert(1)"), null);
  assert.equal(sanitizeHttpsUrl("http://insecure.example/a.jpg"), null);
});

test("renders /jam and /p/<handle>/<id> and /collab/<code> pages", async () => {
  const env: Env = { DB: createMockD1() };

  const jamRes = await handleRequest(req("/jam?code=K7QXM3"), env);
  assert.equal(jamRes.status, 200);
  const jamHtml = await jamRes.text();
  assert.match(jamHtml, /Unisciti in Psytify/);
  assert.match(jamHtml, /psytify:&#x2F;&#x2F;jam\?code=K7QXM3/);

  const plId = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
  const plRes = await handleRequest(req(`/p/mario/${plId}`), env);
  assert.equal(plRes.status, 200);
  const plHtml = await plRes.text();
  assert.match(plHtml, /Apri in Psytify/);
  assert.match(plHtml, /psytify:&#x2F;&#x2F;playlist&#x2F;mario&#x2F;bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb/);

  const missingCollab = await handleRequest(req("/collab/NOPE99"), env);
  assert.equal(missingCollab.status, 404);
});

test("collaborative playlist API: create, accept invite, authorize add/remove, revoke collaborator", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";

  // 1. Create collaborative playlist as owner
  const createRes = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        id: plId,
        title: "Midnight Coding",
        owner_handle: "mario",
        owner_name: "Mario",
        tracks: [TRACK_A],
      }),
    }),
    env,
  );
  assert.equal(createRes.status, 201);
  const created = (await createRes.json()) as {
    playlist: { id: string; invite_code: string; title: string };
    auth_token: string;
    role: string;
    contributors: Array<{ handle: string; role: string }>;
    tracks: Array<{ id: string }>;
  };
  assert.equal(created.playlist.id, plId);
  assert.equal(created.role, "owner");
  assert.ok(created.playlist.invite_code.length >= 4);
  assert.ok(created.auth_token.length >= 16);
  assert.equal(created.contributors.length, 1);
  assert.equal(created.tracks.length, 1);

  // /collab/<code> page now resolves from D1!
  const collabPage = await handleRequest(req(`/collab/${created.playlist.invite_code}`), env);
  assert.equal(collabPage.status, 200);
  const collabHtml = await collabPage.text();
  assert.match(collabHtml, /Accetta invito in Psytify/);
  assert.match(collabHtml, /Midnight Coding/);

  // 2. Accept invite as collaborator "luca"
  const acceptRes = await handleRequest(
    req("/api/v1/collab/accept", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        invite_code: created.playlist.invite_code,
        handle: "luca",
        display_name: "Luca",
      }),
    }),
    env,
  );
  assert.equal(acceptRes.status, 200);
  const accepted = (await acceptRes.json()) as {
    auth_token: string;
    role: string;
    contributors: Array<{ handle: string; role: string }>;
  };
  assert.equal(accepted.role, "collaborator");
  assert.equal(accepted.contributors.length, 2);

  // 3. Unauthenticated track add is rejected (401)
  const unauthRes = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ track: TRACK_B }),
    }),
    env,
  );
  assert.equal(unauthRes.status, 401);

  // 4. Collaborator adds track B
  const addRes = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${accepted.auth_token}`,
      },
      body: JSON.stringify({ track: TRACK_B }),
    }),
    env,
  );
  assert.equal(addRes.status, 200);
  const afterAdd = (await addRes.json()) as { tracks: Array<{ id: string; added_by_handle: string }> };
  assert.equal(afterAdd.tracks.length, 2);
  assert.equal(afterAdd.tracks[1].added_by_handle, "luca");

  // 5. Collaborator cannot revoke owner or others (403)
  const forbiddenRevoke = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/collaborators/mario`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${accepted.auth_token}` },
    }),
    env,
  );
  assert.equal(forbiddenRevoke.status, 403);

  // 6. Owner revokes collaborator "luca"
  const revokeRes = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/collaborators/luca`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${created.auth_token}` },
    }),
    env,
  );
  assert.equal(revokeRes.status, 200);
  const afterRevoke = (await revokeRes.json()) as { contributors: Array<{ handle: string }> };
  assert.deepEqual(
    afterRevoke.contributors.map((c) => c.handle),
    ["mario"],
  );

  // 7. Revoked collaborator can no longer remove tracks (403)
  const revokedDel = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks/${TRACK_B.id}`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${accepted.auth_token}` },
    }),
    env,
  );
  assert.equal(revokedDel.status, 403);

  // 8. Owner removes track B cleanly
  const ownerDel = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks/${TRACK_B.id}`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${created.auth_token}` },
    }),
    env,
  );
  assert.equal(ownerDel.status, 200);
  const fetched = (await ownerDel.json()) as { tracks: Array<{ id: string }> };
  assert.deepEqual(
    fetched.tracks.map((t) => t.id),
    [TRACK_A.id],
  );
});


const JSON_HEADERS = { "Content-Type": "application/json" };

async function createCollab(env: Env, plId: string, handle = "mario") {
  const res = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ id: plId, title: "Shared", owner_handle: handle, tracks: [TRACK_A] }),
    }),
    env,
  );
  assert.equal(res.status, 201);
  return (await res.json()) as {
    auth_token: string;
    playlist: { invite_code: string };
  };
}

async function accept(env: Env, code: string, handle: string) {
  return handleRequest(
    req("/api/v1/collab/accept", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ invite_code: code, handle }),
    }),
    env,
  );
}

test("anonymous readers never receive the invite code, the owner does", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
  const owner = await createCollab(env, plId);

  const anon = await handleRequest(req(`/api/v1/collab/playlists/${plId}`), env);
  assert.equal(anon.status, 200);
  const anonBody = (await anon.json()) as { playlist: { invite_code: string | null } };
  assert.equal(anonBody.playlist.invite_code, null);

  const asOwner = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}`, { headers: { Authorization: `Bearer ${owner.auth_token}` } }),
    env,
  );
  const ownerBody = (await asOwner.json()) as { playlist: { invite_code: string } };
  assert.equal(ownerBody.playlist.invite_code, owner.playlist.invite_code);

  const wrong = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}`, { headers: { Authorization: "Bearer not-the-token" } }),
    env,
  );
  assert.equal(((await wrong.json()) as { playlist: { invite_code: string | null } }).playlist.invite_code, null);
});

test("anonymous or foreign callers cannot edit, republish, revoke or rotate", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
  const other = "ffffffff-ffff-4fff-8fff-ffffffffffff";
  const owner = await createCollab(env, plId);
  await createCollab(env, other, "stranger");

  const attempts: Array<[string, string, unknown]> = [
    ["POST", `/api/v1/collab/playlists/${plId}/tracks`, { track: TRACK_B }],
    ["DELETE", `/api/v1/collab/playlists/${plId}/tracks/${TRACK_A.id}`, undefined],
    ["POST", `/api/v1/collab/playlists/${plId}/invite`, undefined],
    ["DELETE", `/api/v1/collab/playlists/${plId}/collaborators/luca`, undefined],
    ["POST", "/api/v1/collab/playlists", { id: plId, title: "Hijack", owner_handle: "evil", tracks: [] }],
  ];
  for (const [method, path, body] of attempts) {
    const init = (auth?: string): RequestInit => ({
      method,
      headers: { ...JSON_HEADERS, ...(auth ? { Authorization: `Bearer ${auth}` } : {}) },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    assert.equal((await handleRequest(req(path, init()), env)).status, 401, `anon ${method} ${path}`);
    // A valid token of a different playlist's owner proves nothing here.
    const foreign = await handleRequest(req(path, init("0".repeat(48))), env);
    assert.equal(foreign.status, 403, `foreign ${method} ${path}`);
  }
  // Nothing changed.
  const still = await handleRequest(req(`/api/v1/collab/playlists/${plId}`), env);
  const body = (await still.json()) as { playlist: { title: string }; tracks: unknown[] };
  assert.equal(body.playlist.title, "Shared");
  assert.equal(body.tracks.length, 1);
  assert.ok(owner.auth_token);
});

test("a revoked collaborator cannot rejoin and an active handle cannot be hijacked", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "99999999-9999-4999-8999-999999999999";
  const owner = await createCollab(env, plId);
  const code = owner.playlist.invite_code;

  const first = await accept(env, code, "luca");
  assert.equal(first.status, 200);
  const lucaToken = ((await first.json()) as { auth_token: string }).auth_token;

  // Someone else with the invite tries to take over the active handle (any case).
  assert.equal((await accept(env, code, "LUCA")).status, 409);
  // Owner handle cannot be claimed.
  assert.equal((await accept(env, code, "Mario")).status, 400);

  await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/collaborators/luca`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${owner.auth_token}` },
    }),
    env,
  );
  assert.equal((await accept(env, code, "luca")).status, 403);
  const stale = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: { ...JSON_HEADERS, Authorization: `Bearer ${lucaToken}` },
      body: JSON.stringify({ track: TRACK_B }),
    }),
    env,
  );
  assert.equal(stale.status, 403);

  // Rotating the code invalidates the old link.
  const rotate = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/invite`, {
      method: "POST",
      headers: { Authorization: `Bearer ${owner.auth_token}` },
    }),
    env,
  );
  const next = ((await rotate.json()) as { invite_code: string }).invite_code;
  assert.notEqual(next, code);
  assert.equal((await accept(env, code, "marta")).status, 404);
  assert.equal((await accept(env, next, "marta")).status, 200);
});

test("owner republish keeps attribution of collaborator tracks", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "12121212-1212-4212-8212-121212121212";
  const owner = await createCollab(env, plId);
  const luca = (await (await accept(env, owner.playlist.invite_code, "luca")).json()) as { auth_token: string };
  await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: { ...JSON_HEADERS, Authorization: `Bearer ${luca.auth_token}` },
      body: JSON.stringify({ track: TRACK_B }),
    }),
    env,
  );
  const res = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: { ...JSON_HEADERS, Authorization: `Bearer ${owner.auth_token}` },
      body: JSON.stringify({ id: plId, title: "Renamed", owner_handle: "ignored", tracks: [TRACK_A, TRACK_B] }),
    }),
    env,
  );
  assert.equal(res.status, 200);
  const body = (await res.json()) as {
    playlist: { title: string; owner_handle: string };
    tracks: Array<{ id: string; added_by_handle: string }>;
  };
  assert.equal(body.playlist.title, "Renamed");
  assert.equal(body.playlist.owner_handle, "mario");
  assert.deepEqual(
    body.tracks.map((t) => [t.id, t.added_by_handle]),
    [
      [TRACK_A.id, "mario"],
      [TRACK_B.id, "luca"],
    ],
  );
});

test("api reports 503 without a D1 binding and routes fail closed", async () => {
  const noDb: Env = {};
  assert.equal((await handleRequest(req("/api/v1/collab/playlists/x"), noDb)).status, 503);
  const env: Env = { DB: createMockD1() };
  assert.equal((await handleRequest(req("/api/v1/collab/nope"), env)).status, 404);
  assert.equal((await handleRequest(req("/listen"), env)).status, 400);
  assert.equal((await handleRequest(req("/jam?code=a%3Cb"), env)).status, 400);
  assert.equal((await handleRequest(req("/p/ma%20rio/not-a-uuid"), env)).status, 400);
  assert.equal((await handleRequest(req("/collab/%3Cscript%3E"), env)).status, 400);
  assert.equal((await handleRequest(req("/", { method: "POST" }), env)).status, 405);
  assert.equal((await handleRequest(req("/nothing-here"), env)).status, 404);
});
