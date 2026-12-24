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
  androidCertFingerprints,
  cleanText,
  escapeHtml,
  handleRequest,
  isValidHandle,
  isValidSlug,
  sanitizeHttpsUrl,
  slugifyTitle,
} from "../src/index.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const MIGRATIONS_DIR = path.join(__dirname, "../migrations");
// Every migration in order, as `wrangler d1 migrations apply` runs them.
const MIGRATION_SQL = fs
  .readdirSync(MIGRATIONS_DIR)
  .filter((name) => name.endsWith(".sql"))
  .sort()
  .map((name) => fs.readFileSync(path.join(MIGRATIONS_DIR, name), "utf8"))
  .join("\n");

/** Batch sizes seen by the mock, to prove a publish stays within the statement cap. */
const batchSizes: number[] = [];

function createMockD1(): D1DatabaseLike {
  const sqlite = new DatabaseSync(":memory:");
  sqlite.exec("PRAGMA foreign_keys = ON;");
  sqlite.exec(MIGRATION_SQL);

  const makeStmt = (sql: string, params: unknown[] = []): D1PreparedStatementLike => ({
    bind(...values: unknown[]) {
      // D1 rejects statements with more than 100 bound parameters.
      assert.ok(values.length <= 100, `statement binds ${values.length} parameters (D1 allows 100)`);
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
      batchSizes.push(statements.length);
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
  assert.match(html, /#FF8552/);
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
  assert.match(jamHtml, /Apri in Psytify/);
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
  assert.match(collabHtml, /Apri in Psytify/);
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
  // A refusal for a member who still has access is not a revocation.
  assert.notEqual(((await forbiddenRevoke.json()) as { code?: string }).code, "access_revoked");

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
  // The app drops a collaborator binding only on this code, never on the wording.
  assert.equal(((await revokedDel.json()) as { code?: string }).code, "access_revoked");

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

async function updatedAt(env: Env, plId: string): Promise<number> {
  const res = await handleRequest(req(`/api/v1/collab/playlists/${plId}`), env);
  return ((await res.json()) as { playlist: { updated_at: number } }).playlist.updated_at;
}

function authed(token: string, extra: Record<string, string> = {}): Record<string, string> {
  return { ...JSON_HEADERS, Authorization: `Bearer ${token}`, ...extra };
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
  // The revoke rotated the code: the old link is dead for everybody, including the revoked person.
  assert.equal((await accept(env, code, "luca")).status, 404);
  assert.equal((await accept(env, code, "luca2")).status, 404);
  const stale = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: { ...JSON_HEADERS, Authorization: `Bearer ${lucaToken}` },
      body: JSON.stringify({ track: TRACK_B }),
    }),
    env,
  );
  assert.equal(stale.status, 403);

  // The new code works for newcomers, but the revoked handle stays blocked (403, not 409/200).
  const afterRevoke = (await (
    await handleRequest(req(`/api/v1/collab/playlists/${plId}`, { headers: { Authorization: `Bearer ${owner.auth_token}` } }), env)
  ).json()) as { playlist: { invite_code: string } };
  assert.notEqual(afterRevoke.playlist.invite_code, code);
  assert.equal((await accept(env, afterRevoke.playlist.invite_code, "LUCA")).status, 403);

  // Rotating the code invalidates the old link.
  const rotate = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/invite`, {
      method: "POST",
      headers: { Authorization: `Bearer ${owner.auth_token}` },
    }),
    env,
  );
  const next = ((await rotate.json()) as { invite_code: string }).invite_code;
  assert.notEqual(next, afterRevoke.playlist.invite_code);
  assert.equal((await accept(env, afterRevoke.playlist.invite_code, "marta")).status, 404);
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
      body: JSON.stringify({
        id: plId,
        title: "Renamed",
        owner_handle: "ignored",
        if_updated_at: await updatedAt(env, plId),
        tracks: [TRACK_A, TRACK_B],
      }),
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

// ---------------------------------------------------------------------------------------------
// Android App Links
// ---------------------------------------------------------------------------------------------

const RELEASE_FP =
  "AA:B7:55:43:89:99:B1:39:6E:93:85:75:AB:68:1E:ED:98:14:F8:BD:A3:D6:09:95:F5:80:0E:57:95:6D:BF:77";

test("serves assetlinks.json for the release certificate, overridable by ANDROID_CERT_SHA256", async () => {
  const res = await handleRequest(req("/.well-known/assetlinks.json"), {});
  assert.equal(res.status, 200);
  assert.equal(res.headers.get("Content-Type"), "application/json");
  const body = (await res.json()) as Array<{
    relation: string[];
    target: { namespace: string; package_name: string; sha256_cert_fingerprints: string[] };
  }>;
  assert.equal(body.length, 1);
  assert.deepEqual(body[0].relation, ["delegate_permission/common.handle_all_urls"]);
  assert.equal(body[0].target.namespace, "android_app");
  assert.equal(body[0].target.package_name, "dev.psytify.app");
  assert.deepEqual(body[0].target.sha256_cert_fingerprints, [RELEASE_FP]);

  const other = "11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF:00";
  const custom = await handleRequest(req("/.well-known/assetlinks.json"), {
    ANDROID_CERT_SHA256: `${other.toLowerCase()}, ${RELEASE_FP} ,not-a-fingerprint`,
  });
  const customBody = (await custom.json()) as Array<{ target: { sha256_cert_fingerprints: string[] } }>;
  assert.deepEqual(customBody[0].target.sha256_cert_fingerprints, [other, RELEASE_FP]);

  // Garbage-only or empty overrides fall back to the release certificate.
  assert.deepEqual(androidCertFingerprints("nope"), [RELEASE_FP]);
  assert.deepEqual(androidCertFingerprints(""), [RELEASE_FP]);

  assert.equal((await handleRequest(req("/.well-known/assetlinks.json", { method: "POST" }), {})).status, 405);
});

// ---------------------------------------------------------------------------------------------
// Pages bounce into the app
// ---------------------------------------------------------------------------------------------

function refreshOf(html: string): string | null {
  const m = /<meta http-equiv="refresh" content="([^"]*)" \/>/.exec(html);
  return m ? m[1] : null;
}

test("every page carries a meta refresh to its escaped psytify:// deep link and keeps the fallback", async () => {
  const env: Env = { DB: createMockD1() };
  const trackId = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
  const plId = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
  const owner = await createCollab(env, plId);

  const cases: Array<[string, string]> = [
    [`/listen?track=${trackId}&t=1700000000123`, `0;url=psytify:&#x2F;&#x2F;listen?track=${trackId}&amp;t=1700000000123`],
    ["/jam?code=K7QXM3", "0;url=psytify:&#x2F;&#x2F;jam?code=K7QXM3"],
    [`/p/mario/${plId}`, `0;url=psytify:&#x2F;&#x2F;playlist&#x2F;mario&#x2F;${plId}`],
    [`/collab/${owner.playlist.invite_code}`, `0;url=psytify:&#x2F;&#x2F;collab&#x2F;${owner.playlist.invite_code}`],
  ];
  for (const [path, expected] of cases) {
    const res = await handleRequest(req(path), env);
    assert.equal(res.status, 200, path);
    const html = await res.text();
    assert.equal(refreshOf(html), expected, path);
    assert.match(html, /Apertura di Psytify…/, path);
    assert.match(html, />Apri in Psytify</, path);
    assert.match(html, />Scarica Psytify</, path);
    assert.match(res.headers.get("Content-Security-Policy") ?? "", /script-src 'none'/);
    assert.ok(!/<script/i.test(html), path);
  }

  // Error pages must not try to open the app.
  for (const path of ["/listen?track=nope", "/jam?code=a%3Cb", "/collab/NOPE99", "/nothing", "/"]) {
    const html = await (await handleRequest(req(path), env)).text();
    assert.equal(refreshOf(html), null, path);
  }
});

test("the deep link in the refresh cannot break out of the attribute", async () => {
  const env: Env = { DB: createMockD1() };
  // A handle is restricted to [A-Za-z0-9._-]; the code to [A-Za-z0-9_-]. Anything else is a 400
  // and renders no refresh at all.
  for (const path of ['/jam?code=a"b', "/jam?code=a%22%3E%3Cmeta", "/p/a%22b/bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"]) {
    const res = await handleRequest(req(path), env);
    assert.equal(res.status, 400, path);
    assert.equal(refreshOf(await res.text()), null, path);
  }
  const html = await (await handleRequest(req("/jam?code=K7-QXM_3"), env)).text();
  const refresh = refreshOf(html) ?? "";
  assert.ok(!refresh.includes('"') && !refresh.includes("<") && !refresh.includes("'"));
});

test("the /collab page never accepts anything by itself", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
  const owner = await createCollab(env, plId);
  for (let i = 0; i < 3; i += 1) {
    assert.equal((await handleRequest(req(`/collab/${owner.playlist.invite_code}`), env)).status, 200);
    assert.equal((await handleRequest(req(`/collab/${owner.playlist.invite_code}`, { method: "HEAD" }), env)).status, 200);
  }
  const pl = (await (await handleRequest(req(`/api/v1/collab/playlists/${plId}`), env)).json()) as {
    contributors: unknown[];
  };
  assert.equal(pl.contributors.length, 1);
  const html = await (await handleRequest(req(`/collab/${owner.playlist.invite_code}`), env)).text();
  assert.ok(!html.includes("Accetta invito"));
  assert.match(html, /dopo la tua conferma/);
});

test("css respects prefers-reduced-motion", async () => {
  const html = await (await handleRequest(req("/"), { DB: createMockD1() })).text();
  assert.match(html, /@media \(prefers-reduced-motion: reduce\)\s*\{\s*\.btn \{ transition: none; \}/);
});

// ---------------------------------------------------------------------------------------------
// Review fixes
// ---------------------------------------------------------------------------------------------

test("handles need 2-40 chars with alphanumeric ends", async () => {
  for (const ok of ["ab", "a.b", "mario_rossi", "Mario-99", "a".repeat(40)]) assert.ok(isValidHandle(ok), ok);
  for (const bad of ["..", "...", "a", ".a", "a.", "-ab", "ab-", "_a_", "a b", "a".repeat(41), "", "a/b"]) {
    assert.ok(!isValidHandle(bad), bad);
  }
  const env: Env = { DB: createMockD1() };
  const res = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ title: "x", owner_handle: "..", tracks: [] }),
    }),
    env,
  );
  assert.equal(res.status, 400);
  assert.equal((await handleRequest(req("/p/.../bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"), env)).status, 400);
});

test("revoke by POST: case-insensitive handle, rotates the invite code and returns it to the owner", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "abababab-abab-4bab-8bab-abababababab";
  const owner = await createCollab(env, plId);
  const oldCode = owner.playlist.invite_code;
  const luca = (await (await accept(env, oldCode, "Luca")).json()) as { auth_token: string };

  // Not the owner: 403. Missing content type: 415. Bad handle: 400. Unknown: 404 and no rotation.
  const revoke = (token: string | null, body: unknown, headers: Record<string, string> = {}) =>
    handleRequest(
      req(`/api/v1/collab/playlists/${plId}/revoke`, {
        method: "POST",
        headers: token ? authed(token, headers) : { ...JSON_HEADERS, ...headers },
        body: typeof body === "string" ? body : JSON.stringify(body),
      }),
      env,
    );
  assert.equal((await revoke(null, { handle: "luca" })).status, 401);
  assert.equal((await revoke(luca.auth_token, { handle: "luca" })).status, 403);
  assert.equal((await revoke(owner.auth_token, { handle: ".." })).status, 400);
  assert.equal((await revoke(owner.auth_token, { handle: "mario" })).status, 400);
  assert.equal((await revoke(owner.auth_token, "x", { "Content-Type": "text/plain" })).status, 415);
  assert.equal((await revoke(owner.auth_token, { handle: "nobody" })).status, 404);
  const unchanged = (await (
    await handleRequest(req(`/api/v1/collab/playlists/${plId}`, { headers: authed(owner.auth_token) }), env)
  ).json()) as { playlist: { invite_code: string } };
  assert.equal(unchanged.playlist.invite_code, oldCode, "a failed revoke must not rotate the code");

  const res = await revoke(owner.auth_token, { handle: "LUCA" });
  assert.equal(res.status, 200);
  const body = (await res.json()) as {
    invite_code: string;
    playlist: { invite_code: string };
    contributors: Array<{ handle: string }>;
  };
  assert.notEqual(body.invite_code, oldCode);
  assert.equal(body.playlist.invite_code, body.invite_code);
  assert.deepEqual(body.contributors.map((c) => c.handle), ["mario"]);

  // Old code is dead; the revoked person cannot come back under another handle with it.
  assert.equal((await accept(env, oldCode, "luca-two")).status, 404);
  assert.equal((await accept(env, body.invite_code, "luca")).status, 403);
  assert.equal((await accept(env, body.invite_code, "luca-two")).status, 200);
  // Revoked token is dead.
  const add = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: authed(luca.auth_token),
      body: JSON.stringify({ track: TRACK_B }),
    }),
    env,
  );
  assert.equal(add.status, 403);
});

test("revoke by DELETE still works, also case-insensitively, and rotates the code", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "acacacac-acac-4cac-8cac-acacacacacac";
  const owner = await createCollab(env, plId);
  const oldCode = owner.playlist.invite_code;
  await accept(env, oldCode, "Luca");
  const res = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/collaborators/lUcA`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${owner.auth_token}` },
    }),
    env,
  );
  assert.equal(res.status, 200);
  const body = (await res.json()) as { invite_code: string };
  assert.notEqual(body.invite_code, oldCode);
  assert.equal((await accept(env, oldCode, "other")).status, 404);
});

test("a playlist holds at most 50 active members", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "adadadad-adad-4dad-8dad-adadadadadad";
  const owner = await createCollab(env, plId);
  const code = owner.playlist.invite_code;
  for (let i = 0; i < 49; i += 1) assert.equal((await accept(env, code, `user${i}`)).status, 200, `user${i}`);
  const full = await accept(env, code, "one-too-many");
  assert.equal(full.status, 409);
  assert.equal(((await full.json()) as { error: string }).error, "Troppi collaboratori");
  // A taken handle still reports the handle conflict, not the cap.
  assert.equal((await accept(env, code, "user3")).status, 409);

  // Revoking one frees a slot (under the rotated code).
  const res = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/revoke`, {
      method: "POST",
      headers: authed(owner.auth_token),
      body: JSON.stringify({ handle: "user0" }),
    }),
    env,
  );
  const next = ((await res.json()) as { invite_code: string }).invite_code;
  assert.equal((await accept(env, next, "newcomer")).status, 200);
  assert.equal((await accept(env, next, "newcomer-2")).status, 409);
});

test("bodies: JSON content type only, size checked before and while reading, measured in bytes", async () => {
  const env: Env = { DB: createMockD1() };
  const post = (init: RequestInit) => handleRequest(req("/api/v1/collab/playlists", { method: "POST", ...init }), env);
  const ok = JSON.stringify({ title: "T", owner_handle: "mario" });

  assert.equal((await post({ headers: { "Content-Type": "text/plain" }, body: ok })).status, 415);
  assert.equal((await post({ body: ok })).status, 415, "no Content-Type is not JSON");
  assert.equal((await post({ headers: { "Content-Type": "application/json; charset=utf-8" }, body: ok })).status, 201);
  assert.equal((await post({ headers: JSON_HEADERS, body: "{not json" })).status, 400);
  assert.equal((await post({ headers: JSON_HEADERS, body: "[]" })).status, 400);
  assert.equal((await post({ headers: JSON_HEADERS, body: "" })).status, 400);

  // Declared length over the cap: rejected without reading (the body here is tiny).
  const declared = await post({ headers: { ...JSON_HEADERS, "Content-Length": "512001" }, body: ok });
  assert.equal(declared.status, 413);

  // 3-byte characters: 200k chars is only 200k "length" but 600k bytes.
  const euro = JSON.stringify({ title: "T", owner_handle: "mario2", pad: "€".repeat(200_000) });
  assert.ok(euro.length < 512_000);
  assert.equal((await post({ headers: JSON_HEADERS, body: euro })).status, 413);

  // Just under the cap in bytes still works.
  const fits = JSON.stringify({ title: "T", owner_handle: "mario3", pad: "a".repeat(500_000) });
  assert.equal((await post({ headers: JSON_HEADERS, body: fits })).status, 201);
});

function manyTracks(n: number) {
  return Array.from({ length: n }, (_, i) => ({
    id: `00000000-0000-4000-8000-${i.toString().padStart(12, "0")}`,
    title: `Track ${i}`,
    artist_id: "22222222-2222-4222-8222-222222222222",
    artist_name: "Artist",
    duration_ms: 1000 + i,
    cover_url: `https://cdn.example.test/${i}.jpg`,
  }));
}

test("publishing and republishing 500 tracks stays inside D1's limits and atomic", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "aeaeaeae-aeae-4eae-8eae-aeaeaeaeaeae";
  batchSizes.length = 0;
  const create = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ id: plId, title: "Big", owner_handle: "mario", tracks: manyTracks(520) }),
    }),
    env,
  );
  assert.equal(create.status, 201);
  const created = (await create.json()) as { auth_token: string; tracks: unknown[]; playlist: { updated_at: number } };
  assert.equal(created.tracks.length, 500, "the 500-track cap holds");
  assert.equal(batchSizes.length, 1, "one all-or-nothing batch");
  assert.ok(batchSizes.every((n) => n <= 100), `batch sizes ${batchSizes}`);

  batchSizes.length = 0;
  const republish = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: authed(created.auth_token),
      body: JSON.stringify({
        id: plId,
        title: "Big 2",
        owner_handle: "mario",
        if_updated_at: created.playlist.updated_at,
        tracks: manyTracks(500).reverse(),
      }),
    }),
    env,
  );
  assert.equal(republish.status, 200);
  const re = (await republish.json()) as { tracks: Array<{ title: string }>; playlist: { title: string } };
  assert.equal(re.tracks.length, 500);
  assert.equal(re.tracks[0].title, "Track 499");
  assert.equal(re.playlist.title, "Big 2");
  assert.equal(batchSizes.length, 1);
  assert.ok(batchSizes.every((n) => n <= 100));
});

test("republish needs if_updated_at and refuses (409) when collaborators changed the playlist", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "afafafaf-afaf-4faf-8faf-afafafafafaf";
  const owner = await createCollab(env, plId);
  const luca = (await (await accept(env, owner.playlist.invite_code, "luca")).json()) as { auth_token: string };
  const synced = await updatedAt(env, plId);

  const republish = (extra: Record<string, unknown>) =>
    handleRequest(
      req("/api/v1/collab/playlists", {
        method: "POST",
        headers: authed(owner.auth_token),
        body: JSON.stringify({ id: plId, title: "Mine", owner_handle: "mario", tracks: [TRACK_A], ...extra }),
      }),
      env,
    );

  const missing = await republish({});
  assert.equal(missing.status, 428);
  assert.equal(((await missing.json()) as { code: string }).code, "precondition_required");
  assert.equal((await republish({ if_updated_at: "123" })).status, 400);

  // Luca adds a track after the owner's last sync.
  await new Promise((r) => setTimeout(r, 3));
  await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: authed(luca.auth_token),
      body: JSON.stringify({ track: TRACK_B }),
    }),
    env,
  );
  const stale = await republish({ if_updated_at: synced });
  assert.equal(stale.status, 409);
  const staleBody = (await stale.json()) as { code: string; current_updated_at: number };
  assert.equal(staleBody.code, "playlist_changed");
  assert.ok(staleBody.current_updated_at > synced);
  // Nothing was deleted and the title is untouched.
  const still = (await (await handleRequest(req(`/api/v1/collab/playlists/${plId}`), env)).json()) as {
    playlist: { title: string };
    tracks: Array<{ id: string }>;
  };
  assert.equal(still.playlist.title, "Shared");
  assert.deepEqual(still.tracks.map((t) => t.id), [TRACK_A.id, TRACK_B.id]);

  // After refreshing, the owner can republish (and drop Luca's track on purpose).
  const ok = await republish({ if_updated_at: staleBody.current_updated_at });
  assert.equal(ok.status, 200);
  const okBody = (await ok.json()) as { tracks: unknown[]; playlist: { updated_at: number } };
  assert.equal(okBody.tracks.length, 1);
  // The old precondition is now stale again.
  assert.equal((await republish({ if_updated_at: staleBody.current_updated_at })).status, 409);
  assert.equal((await republish({ if_updated_at: okBody.playlist.updated_at })).status, 200);

  // A metadata-only update (no tracks array) needs no precondition and cannot lose tracks.
  const meta = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: authed(owner.auth_token),
      body: JSON.stringify({ id: plId, title: "Only title", owner_handle: "mario" }),
    }),
    env,
  );
  assert.equal(meta.status, 200);
  assert.equal(((await meta.json()) as { tracks: unknown[] }).tracks.length, 1);
});

test("rotating the invite code is not a content change (keeps updated_at)", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "b0b0b0b0-b0b0-40b0-80b0-b0b0b0b0b0b0";
  const owner = await createCollab(env, plId);
  const before = await updatedAt(env, plId);
  await new Promise((r) => setTimeout(r, 3));
  const res = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/invite`, { method: "POST", headers: { Authorization: `Bearer ${owner.auth_token}` } }),
    env,
  );
  assert.equal(res.status, 200);
  assert.equal(await updatedAt(env, plId), before);
});

test("/p/<handle>/<id> shows the stored owner, never a spoofed handle", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "b1b1b1b1-b1b1-41b1-81b1-b1b1b1b1b1b1";
  await createCollab(env, plId, "mario");

  const spoofed = await handleRequest(req(`/p/ceo/${plId}`), env);
  assert.equal(spoofed.status, 404);
  const spoofedHtml = await spoofed.text();
  assert.ok(!/@ceo/.test(spoofedHtml));
  assert.equal(refreshOf(spoofedHtml), null);

  const ok = await handleRequest(req(`/p/MARIO/${plId}`), env);
  assert.equal(ok.status, 200);
  const html = await ok.text();
  assert.match(html, /<meta property="og:title" content="Shared · @mario — Psytify" \/>/);
  assert.ok(!html.includes("@MARIO"));
  // Deep link uses the stored handle too.
  assert.equal(refreshOf(html), `0;url=psytify:&#x2F;&#x2F;playlist&#x2F;mario&#x2F;${plId}`);

  // A playlist this Worker does not know: the URL handle is not presented as its owner.
  const unknownId = "b2b2b2b2-b2b2-42b2-82b2-b2b2b2b2b2b2";
  const unknown = await handleRequest(req(`/p/ceo/${unknownId}`), env);
  assert.equal(unknown.status, 200);
  const unknownHtml = await unknown.text();
  assert.ok(!/@ceo/.test(unknownHtml));
  assert.ok(!/<h1>[^<]*ceo/.test(unknownHtml));
});

test("page images come only from the owner-set playlist cover, never a collaborator's track art", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "b3b3b3b3-b3b3-43b3-83b3-b3b3b3b3b3b3";
  // TRACK_A carries a cover_url but the playlist has none.
  const owner = await createCollab(env, plId);
  const luca = (await (await accept(env, owner.playlist.invite_code, "luca")).json()) as { auth_token: string };
  await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks`, {
      method: "POST",
      headers: authed(luca.auth_token),
      body: JSON.stringify({ track: { ...TRACK_B, cover_url: "https://evil.example.test/pixel.png" } }),
    }),
    env,
  );
  for (const path of [`/p/mario/${plId}`, `/collab/${owner.playlist.invite_code}`]) {
    const html = await (await handleRequest(req(path), env)).text();
    assert.ok(!html.includes("og:image"), path);
    assert.ok(!html.includes("cdn.example.test") && !html.includes("evil.example.test"), path);
    assert.ok(!html.includes("<img"), path);
  }

  // With an owner cover it is used.
  const withCover = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: authed(owner.auth_token),
      body: JSON.stringify({
        id: plId,
        title: "Shared",
        owner_handle: "mario",
        cover_url: "https://cdn.example.test/owner.jpg",
        if_updated_at: await updatedAt(env, plId),
        tracks: [TRACK_A, TRACK_B],
      }),
    }),
    env,
  );
  assert.equal(withCover.status, 200);
  const html = await (await handleRequest(req(`/p/mario/${plId}`), env)).text();
  assert.match(html, /og:image" content="https:&#x2F;&#x2F;cdn\.example\.test&#x2F;owner\.jpg"/);
});

test("/listen text is length-capped, stripped of bidi/control characters and escaped", async () => {
  const env: Env = { DB: createMockD1() };
  const trackId = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
  const long = "A".repeat(500);
  const bidi = "\u202Eevil\u202C\u2066x\u2069\u0007";
  const res = await handleRequest(
    req(`/listen?track=${trackId}&title=${encodeURIComponent(long)}&artist=${encodeURIComponent(bidi)}`),
    env,
  );
  const html = await res.text();
  assert.ok(html.includes(`<h1>${"A".repeat(120)}</h1>`));
  // The echoed request URL (og:url) is the only place the raw query may still appear.
  assert.ok(!html.replace(/<meta property="og:url"[^>]*>/, "").includes("A".repeat(121)));
  assert.match(html, /<p class="subtitle">evilx<\/p>/);
  assert.ok(!/[\u202A-\u202E\u2066-\u2069]/.test(html));
});

test("cleanText drops bidi and control characters", () => {
  assert.equal(cleanText("a\u202Eb\u202Ac\u2066d\u2069e\u200Ef\u200Fg\uFEFFh", 50), "abcdefgh");
  assert.equal(cleanText("tab\there\nnew\u0000\u0085line\u007f", 50), "tab here newline");
  assert.equal(cleanText("  spaced   out  ", 50), "spaced out");
  assert.equal(cleanText("😀😀😀", 2), "😀😀");
});

const SLUG_PL = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";

async function publishNamed(env: Env, id: string, title: string, handle = "mario", extra: Record<string, unknown> = {}) {
  const res = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ id, title, owner_handle: handle, tracks: [TRACK_A], ...extra }),
    }),
    env,
  );
  assert.equal(res.status, 201);
  return (await res.json()) as { auth_token: string; playlist: { slug: string; public: boolean; id: string } };
}

test("slugifyTitle folds accents, drops symbols, caps the length and never comes out empty", () => {
  assert.equal(slugifyTitle("Città d'estate!"), "citta-d-estate");
  assert.equal(slugifyTitle("  Mix   2026 -- Night  "), "mix-2026-night");
  assert.equal(slugifyTitle("日本語!!!"), "playlist");
  assert.equal(slugifyTitle(""), "playlist");
  const long = slugifyTitle("word ".repeat(40));
  assert.ok(long.length <= 47 && !long.endsWith("-"), long);
  assert.ok(isValidSlug("citta-d-estate-k7qxm3"));
  assert.ok(!isValidSlug("Bad_Slug"));
  assert.ok(!isValidSlug("-lead"));
});

test("a published playlist gets a slug made of its title and the link opens by slug or by UUID", async () => {
  const env: Env = { DB: createMockD1() };
  const owner = await publishNamed(env, SLUG_PL, "Notti d'estate");
  assert.match(owner.playlist.slug, /^notti-d-estate-[a-z0-9]{16}$/);
  assert.equal(owner.playlist.public, false);

  const bySlug = await handleRequest(req(`/p/mario/${owner.playlist.slug}`), env);
  assert.equal(bySlug.status, 200);
  const html = await bySlug.text();
  assert.match(html, /Notti d&#39;estate|Notti d'estate/);
  // The app link names the playlist by UUID.
  assert.ok(html.includes(`playlist&#x2F;mario&#x2F;${SLUG_PL}`));

  assert.equal((await handleRequest(req(`/p/mario/${SLUG_PL}`), env)).status, 200);
  // The slug belongs to its owner: another handle does not resolve it.
  // A link that matches nothing shows the generic page: no title, no tracks.
  for (const path of [`/p/ceo/${owner.playlist.slug}`, "/p/mario/notti-d-estate-zzzzzz"]) {
    const other = await (await handleRequest(req(path), env)).text();
    assert.ok(!other.includes("Notti"), path);
  }

  const api = await handleRequest(req(`/api/v1/collab/by-slug/mario/${owner.playlist.slug}`), env);
  assert.equal(api.status, 200);
  const bundle = (await api.json()) as { playlist: { id: string; invite_code: string | null } };
  assert.equal(bundle.playlist.id, SLUG_PL);
  assert.equal(bundle.playlist.invite_code, null);
});

test("two playlists with the same title get different slugs; a republish keeps the slug", async () => {
  const env: Env = { DB: createMockD1() };
  const a = await publishNamed(env, SLUG_PL, "Mix");
  const b = await publishNamed(env, "dddddddd-dddd-4ddd-8ddd-dddddddddddd", "Mix");
  assert.notEqual(a.playlist.slug, b.playlist.slug);

  const res = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: authed(a.auth_token),
      body: JSON.stringify({ id: SLUG_PL, title: "Renamed", owner_handle: "mario" }),
    }),
    env,
  );
  assert.equal(res.status, 200);
  assert.equal(((await res.json()) as { playlist: { slug: string } }).playlist.slug, a.playlist.slug);
});

test("a playlist from before slugs gets one on its next publish", async () => {
  const db = createMockD1();
  const env: Env = { DB: db };
  const owner = await publishNamed(env, SLUG_PL, "Old one");
  await db.prepare("UPDATE collab_playlists SET slug = NULL WHERE id = ?").bind(SLUG_PL).run();
  assert.equal((await handleRequest(req(`/p/mario/${SLUG_PL}`), env)).status, 200);
  const res = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: authed(owner.auth_token),
      body: JSON.stringify({ id: SLUG_PL, title: "Old one", owner_handle: "mario" }),
    }),
    env,
  );
  assert.match(((await res.json()) as { playlist: { slug: string } }).playlist.slug, /^old-one-[a-z0-9]{16}$/);
});

test("the profile lists only public playlists, and PATCH /p/<handle>/<slug> flips the flag for the owner only", async () => {
  const env: Env = { DB: createMockD1() };
  const hidden = await publishNamed(env, SLUG_PL, "Private mix");
  const shown = await publishNamed(env, "dddddddd-dddd-4ddd-8ddd-dddddddddddd", "Open mix", "mario", { public: true });
  assert.equal(shown.playlist.public, true);

  const list = async () =>
    (await (await handleRequest(req("/p/mario", { headers: { Accept: "application/json" } }), env)).json()) as {
      playlists: Array<{ id: string; slug: string; path: string; track_count: number }>;
    };
  let profile = await list();
  assert.deepEqual(profile.playlists.map((p) => p.id), [shown.playlist.id]);
  assert.equal(profile.playlists[0].path, `/p/mario/${shown.playlist.slug}`);
  assert.equal(profile.playlists[0].track_count, 1);

  const html = await (await handleRequest(req("/p/mario"), env)).text();
  assert.ok(html.includes("Playlist pubbliche") && html.includes("Open mix") && !html.includes("Private mix"));

  const patch = (slug: string, token: string | null, body: unknown) =>
    handleRequest(
      req(`/p/mario/${slug}`, {
        method: "PATCH",
        headers: token ? authed(token) : JSON_HEADERS,
        body: JSON.stringify(body),
      }),
      env,
    );
  assert.equal((await patch(hidden.playlist.slug, null, { public: true })).status, 401);
  assert.equal((await patch(hidden.playlist.slug, shown.auth_token, { public: true })).status, 403);
  assert.equal((await patch(hidden.playlist.slug, hidden.auth_token, { public: "yes" })).status, 400);
  const on = await patch(hidden.playlist.slug, hidden.auth_token, { public: true });
  assert.equal(on.status, 200);
  assert.equal(((await on.json()) as { public: boolean }).public, true);
  profile = await list();
  assert.equal(profile.playlists.length, 2);

  assert.equal((await patch(shown.playlist.slug, shown.auth_token, { public: false })).status, 200);
  profile = await list();
  assert.deepEqual(profile.playlists.map((p) => p.id), [hidden.playlist.id]);
  // Visibility does not move updated_at: an owner's republish in progress stays valid.
  const before = await updatedAt(env, SLUG_PL);
  await patch(hidden.playlist.slug, hidden.auth_token, { public: false });
  assert.equal(await updatedAt(env, SLUG_PL), before);

  assert.equal((await handleRequest(req("/p/not%20valid", { headers: { Accept: "application/json" } }), env)).status, 400);
  // Missing token is always 401 even for unknown slugs (no slug-existence oracle).
  assert.equal((await patch("nonexistent-slug-aaaaaaaa", null, { public: true })).status, 401);
  // `?format=json` works the same as `Accept: application/json`.
  const byQuery = await handleRequest(req("/p/mario?format=json"), env);
  assert.equal(byQuery.status, 200);
  assert.deepEqual(((await byQuery.json()) as { playlists: unknown[] }).playlists, []);
});

test("audit fixes: cover preservation, public validation, monotonic updated_at, uppercase UUIDs, URL creds, whitespace paths", async () => {
  const env: Env = { DB: createMockD1() };
  const plId = "d0d0d0d0-d0d0-40d0-80d0-d0d0d0d0d0d0";

  // Non-boolean `public` on publish is rejected.
  const badPub = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ id: plId, title: "Bad", owner_handle: "mario", public: "yes", tracks: [] }),
    }),
    env,
  );
  assert.equal(badPub.status, 400);

  // Create with an owner cover URL.
  const create = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({
        id: plId,
        title: "Cover Test",
        owner_handle: "mario",
        cover_url: "https://cdn.example.test/keep-me.jpg",
        tracks: [TRACK_A],
      }),
    }),
    env,
  );
  assert.equal(create.status, 201);
  const created = (await create.json()) as {
    auth_token: string;
    playlist: { id: string; cover_url: string | null; updated_at: number; invite_code: string };
  };
  assert.equal(created.playlist.cover_url, "https://cdn.example.test/keep-me.jpg");

  // Republish omitting cover_url preserves the existing cover; uppercase UUID matches the same row.
  const republish = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: authed(created.auth_token),
      body: JSON.stringify({
        id: plId.toUpperCase(),
        title: "Cover Test 2",
        owner_handle: "mario",
        if_updated_at: created.playlist.updated_at,
        tracks: [TRACK_A],
      }),
    }),
    env,
  );
  assert.equal(republish.status, 200);
  const afterRepublish = (await republish.json()) as {
    playlist: { id: string; cover_url: string | null; updated_at: number };
  };
  assert.equal(afterRepublish.playlist.id, plId);
  assert.equal(afterRepublish.playlist.cover_url, "https://cdn.example.test/keep-me.jpg");

  // Explicit cover_url: null clears it.
  const cleared = await handleRequest(
    req("/api/v1/collab/playlists", {
      method: "POST",
      headers: authed(created.auth_token),
      body: JSON.stringify({
        id: plId,
        title: "Cover Test 3",
        owner_handle: "mario",
        cover_url: null,
      }),
    }),
    env,
  );
  assert.equal(cleared.status, 200);
  const afterClear = (await cleared.json()) as { playlist: { cover_url: string | null; updated_at: number } };
  assert.equal(afterClear.playlist.cover_url, null);

  // Track add advances updated_at monotonically even without sleeping.
  const addRes = await handleRequest(
    req(`/api/v1/collab/playlists/${plId.toUpperCase()}/tracks`, {
      method: "POST",
      headers: authed(created.auth_token),
      body: JSON.stringify({ track: { ...TRACK_B, id: TRACK_B.id.toUpperCase() } }),
    }),
    env,
  );
  assert.equal(addRes.status, 200);
  const afterAdd = (await addRes.json()) as { playlist: { updated_at: number }; tracks: Array<{ id: string }> };
  assert.ok(afterAdd.playlist.updated_at > afterClear.playlist.updated_at);
  assert.equal(afterAdd.tracks[1].id, TRACK_B.id);

  // Deleting a nonexistent track does not bump updated_at.
  const noopDel = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${created.auth_token}` },
    }),
    env,
  );
  assert.equal(noopDel.status, 200);
  assert.equal(((await noopDel.json()) as { playlist: { updated_at: number } }).playlist.updated_at, afterAdd.playlist.updated_at);

  // Deleting an existing track advances updated_at monotonically.
  const delRes = await handleRequest(
    req(`/api/v1/collab/playlists/${plId}/tracks/${TRACK_B.id.toUpperCase()}`, {
      method: "DELETE",
      headers: { Authorization: `Bearer ${created.auth_token}` },
    }),
    env,
  );
  assert.equal(delRes.status, 200);
  assert.ok(((await delRes.json()) as { playlist: { updated_at: number } }).playlist.updated_at > afterAdd.playlist.updated_at);

  // URLs with embedded credentials are rejected.
  assert.equal(sanitizeHttpsUrl("https://user:pass@cdn.example.test/cover.jpg"), null);

  // Whitespace-padded path segments are rejected with 400.
  assert.equal((await handleRequest(req("/p/%20mario%20"), env)).status, 400);
  assert.equal((await handleRequest(req("/p/%20mario%20", { headers: { Accept: "application/json" } }), env)).status, 400);
  assert.equal((await handleRequest(req(`/p/%20mario%20/${plId}`), env)).status, 400);
});
