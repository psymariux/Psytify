export interface D1PreparedStatementLike {
  bind(...values: unknown[]): D1PreparedStatementLike;
  first<T = Record<string, unknown>>(colName?: string): Promise<T | null>;
  all<T = Record<string, unknown>>(): Promise<{ results: T[] }>;
  run(): Promise<{ success: boolean; meta?: { changes?: number } }>;
}

export interface D1DatabaseLike {
  prepare(query: string): D1PreparedStatementLike;
  /** D1 `batch()`: runs the statements in one implicit transaction. */
  batch?(statements: D1PreparedStatementLike[]): Promise<unknown[]>;
}

export interface Env {
  DB?: D1DatabaseLike;
  DOWNLOAD_URL?: string;
  /** Comma-separated SHA-256 signing-certificate fingerprints for Android App Links. */
  ANDROID_CERT_SHA256?: string;
}

export interface CollabTrackInput {
  id: string;
  title: string;
  artist_id: string;
  artist_name: string;
  album_id?: string | null;
  album_title?: string | null;
  duration_ms: number;
  cover_url?: string | null;
  audio_format?: string;
  has_video?: boolean;
  downloadable?: boolean;
}

interface PlaylistRow {
  id: string;
  owner_handle: string;
  owner_name: string;
  title: string;
  cover_url: string | null;
  invite_code: string | null;
  owner_token_hash: string;
  created_at: number;
  updated_at: number;
  /** URL-friendly name of the playlist, unique per owner; `null` for rows older than the slug column. */
  slug: string | null;
  /** 1 when the playlist is listed on the owner's profile. */
  public: number;
}

interface MemberRow {
  id: number;
  playlist_id: string;
  handle: string;
  display_name: string;
  role: "owner" | "collaborator";
  token_hash: string;
  joined_at: number;
  revoked_at: number | null;
}

interface TrackRow {
  id: number;
  playlist_id: string;
  track_id: string;
  position: number;
  title: string;
  artist_id: string;
  artist_name: string;
  album_id: string | null;
  album_title: string | null;
  duration_ms: number;
  cover_url: string | null;
  audio_format: string;
  has_video: number;
  downloadable: number;
  added_by_handle: string;
  added_at: number;
}

const DEFAULT_DOWNLOAD_URL = "https://github.com/psymariux/Psytify/releases/latest";
const MAX_TITLE_LEN = 120;
const MAX_ARTIST_LEN = 120;
const MAX_URL_LEN = 512;
const MAX_TRACKS = 500;
/** Longest accepted JSON request body, in bytes. */
const MAX_BODY_BYTES = 512_000;
/** Active members (owner included) per playlist. */
const MAX_ACTIVE_MEMBERS = 50;
/** D1 allows at most 100 bound parameters per statement: 6 tracks x 15 columns = 90. */
const TRACKS_PER_INSERT = 6;
/** Statements per `batch()` call. 500 tracks fit in ~85, so a publish stays one atomic batch. */
const MAX_BATCH_STATEMENTS = 100;
/** `/listen` shows sender-supplied text on a Psytify page: keep it short. */
const MAX_LISTEN_TEXT_LEN = 120;

const ANDROID_PACKAGE = "dev.psytify.app";
const DEFAULT_ANDROID_CERT_SHA256 =
  "AA:B7:55:43:89:99:B1:39:6E:93:85:75:AB:68:1E:ED:98:14:F8:BD:A3:D6:09:95:F5:80:0E:57:95:6D:BF:77";
const SHA256_FINGERPRINT_RE = /^(?:[0-9A-F]{2}:){31}[0-9A-F]{2}$/;

/** Longest readable part of a slug; the `-<suffix>` that follows keeps the whole within `MAX_SLUG_LEN`. */
const SLUG_BASE_MAX = 47;
/**
 * Random tail of a slug: 16 characters of a 32-letter alphabet, 80 bits. The title part is guessable, so
 * this alone keeps a private playlist's link (its only access) out of reach of enumeration.
 */
const SLUG_SUFFIX_LEN = 16;
const MAX_SLUG_LEN = 64;
/** Public playlists listed on a profile. */
const MAX_PUBLIC_PLAYLISTS = 100;

const SLUG_RE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const HANDLE_RE = /^[a-zA-Z0-9](?:[a-zA-Z0-9._-]{0,38}[a-zA-Z0-9])$/;
const CODE_RE = /^[a-zA-Z0-9_-]{4,32}$/;
const EPOCH_MS_RE = /^\d{1,13}$/;

const PSYTIFY_MARK_SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="28" height="28" aria-hidden="true"><path fill="#EAE9E6" d="M119.5 88C119.5 89.08 119.49 90.19 119.45 91.27C119.42 92.02 119.37 92.8 119.3 93.55C119.24 94.2 119.15 94.88 119.05 95.53C118.96 96.12 118.84 96.73 118.7 97.31C118.58 97.85 118.43 98.41 118.26 98.93C118.1 99.43 117.91 99.93 117.71 100.41C117.52 100.86 117.31 101.31 117.07 101.74C116.85 102.15 116.6 102.56 116.34 102.94C116.09 103.3 115.81 103.66 115.51 104C115.23 104.32 114.91 104.63 114.59 104.92C114.27 105.2 113.92 105.47 113.57 105.7C113.21 105.94 112.83 106.16 112.45 106.35C112.05 106.54 111.63 106.71 111.21 106.85C110.77 107 110.3 107.12 109.84 107.21C109.32 107.31 108.79 107.39 108.26 107.43C107.52 107.48 106.75 107.5 106 107.5C105.25 107.5 104.48 107.48 103.74 107.43C103.21 107.39 102.68 107.31 102.16 107.21C101.7 107.12 101.23 107 100.79 106.85C100.37 106.71 99.95 106.54 99.55 106.35C99.17 106.16 98.79 105.94 98.43 105.7C98.08 105.47 97.73 105.2 97.41 104.92C97.09 104.63 96.77 104.32 96.49 104C96.19 103.66 95.91 103.3 95.66 102.94C95.4 102.56 95.15 102.15 94.93 101.74C94.69 101.31 94.48 100.86 94.29 100.41C94.09 99.93 93.9 99.43 93.74 98.93C93.57 98.41 93.42 97.85 93.3 97.31C93.16 96.73 93.04 96.12 92.95 95.53C92.85 94.88 92.76 94.2 92.7 93.55C92.63 92.8 92.58 92.02 92.55 91.27C92.51 90.19 92.5 89.08 92.5 88C92.5 86.92 92.51 85.81 92.55 84.73C92.57 84.25 92.6 83.76 92.63 83.27C92.24 83.49 91.84 83.7 91.44 83.9C90.6 84.3 89.72 84.65 88.87 84.96C88.02 85.26 87.15 85.5 86.34 85.71C85.53 85.93 84.82 86.1 83.99 86.25C83.16 86.41 82.26 86.55 81.37 86.65C80.48 86.74 79.56 86.79 78.66 86.8C77.77 86.81 76.85 86.77 75.97 86.69C75.09 86.62 74.21 86.5 73.37 86.36C72.52 86.21 71.72 86.07 70.89 85.83C70.06 85.59 69.22 85.31 68.4 84.93C67.58 84.55 66.73 84.06 65.98 83.55C65.23 83.04 64.53 82.44 63.89 81.86C63.24 81.28 62.68 80.66 62.11 80.08C61.54 79.51 61.04 78.93 60.49 78.4C59.95 77.88 59.41 77.38 58.84 76.94C58.27 76.49 57.35 75.95 57.05 75.76C54.7 74.49 56.61 70.97 58.95 72.24C59.31 72.42 60.36 72.98 61.07 73.33C61.78 73.67 62.5 74.01 63.22 74.31C63.93 74.62 64.65 74.9 65.35 75.14C66.05 75.38 66.75 75.59 67.41 75.75C68.08 75.92 68.71 76.03 69.33 76.13C69.95 76.24 70.52 76.29 71.13 76.37C71.74 76.45 72.37 76.52 73.01 76.63C73.65 76.73 74.32 76.89 74.96 76.99C75.6 77.1 76.22 77.19 76.84 77.25C77.45 77.31 78.05 77.34 78.65 77.35C79.26 77.35 79.85 77.33 80.46 77.28C81.07 77.23 81.71 77.15 82.31 77.05C82.92 76.95 83.5 76.83 84.1 76.69C84.7 76.55 85.35 76.39 85.92 76.2C86.49 76.02 87.02 75.82 87.54 75.59C88.06 75.36 88.55 75.1 89.05 74.8C89.54 74.5 90.02 74.17 90.51 73.79C91 73.42 91.49 73 91.99 72.55C92.49 72.11 93.04 71.59 93.5 71.13C93.96 70.67 94.33 70.22 94.76 69.79C95.18 69.36 95.56 68.97 96.06 68.55C96.56 68.13 97.16 67.74 97.76 67.29C98.31 66.88 98.93 66.44 99.51 65.97C99.47 65.58 99.43 65.2 99.39 64.83C99.24 63.48 99.07 62.26 98.87 61C98.66 59.73 98.43 58.48 98.16 57.23C97.9 55.99 97.62 54.81 97.27 53.53C96.91 52.26 96.47 50.81 96.04 49.57C95.62 48.33 95.19 47.23 94.71 46.09C94.23 44.96 93.72 43.84 93.17 42.75C92.61 41.67 92.06 40.66 91.4 39.59C90.74 38.52 89.94 37.33 89.2 36.34C88.46 35.35 87.75 34.49 86.97 33.64C86.19 32.79 85.38 31.98 84.54 31.23C83.7 30.48 82.82 29.78 81.91 29.14C81.01 28.5 80.12 27.93 79.11 27.39C78.09 26.85 76.9 26.31 75.84 25.89C74.77 25.48 73.78 25.19 72.71 24.92C71.64 24.66 70.56 24.46 69.44 24.31C68.33 24.16 67.26 24.08 66.01 24.03C64.77 23.99 63.23 23.99 61.99 24.03C60.74 24.08 59.67 24.16 58.56 24.31C57.44 24.46 56.36 24.66 55.29 24.92C54.22 25.19 53.23 25.48 52.16 25.89C51.1 26.31 49.91 26.85 48.89 27.39C47.88 27.93 46.99 28.5 46.09 29.14C45.18 29.78 44.3 30.48 43.46 31.23C42.62 31.98 41.81 32.79 41.03 33.64C40.25 34.49 39.54 35.35 38.8 36.34C38.06 37.33 37.26 38.52 36.6 39.59C35.94 40.66 35.39 41.67 34.83 42.75C34.28 43.84 33.77 44.96 33.29 46.09C32.81 47.23 32.38 48.33 31.96 49.57C31.53 50.81 31.09 52.26 30.73 53.53C30.38 54.81 30.1 55.99 29.84 57.23C29.57 58.48 29.34 59.73 29.13 61C28.93 62.26 28.76 63.48 28.61 64.83C28.46 66.18 28.32 67.73 28.23 69.09C28.22 69.24 28.21 69.39 28.2 69.54C28.28 69.57 28.37 69.61 28.45 69.65C28.83 69.84 29.21 70.06 29.57 70.3C29.92 70.53 30.27 70.8 30.59 71.08C30.91 71.37 31.23 71.68 31.51 72C31.81 72.34 32.09 72.7 32.34 73.06C32.6 73.44 32.85 73.85 33.07 74.26C33.31 74.69 33.52 75.14 33.71 75.59C33.91 76.07 34.1 76.57 34.26 77.07C34.43 77.59 34.58 78.15 34.7 78.69C34.84 79.27 34.96 79.88 35.05 80.47C35.15 81.12 35.24 81.8 35.3 82.45C35.37 83.2 35.42 83.98 35.45 84.73C35.49 85.81 35.5 86.92 35.5 88C35.5 89.08 35.49 90.19 35.45 91.27C35.42 92.02 35.37 92.8 35.3 93.55C35.24 94.2 35.15 94.88 35.05 95.53C34.96 96.12 34.84 96.73 34.7 97.31C34.58 97.85 34.43 98.41 34.26 98.93C34.1 99.43 33.91 99.93 33.71 100.41C33.52 100.86 33.31 101.31 33.07 101.74C32.85 102.15 32.6 102.56 32.34 102.94C32.09 103.3 31.81 103.66 31.51 104C31.23 104.32 30.91 104.63 30.59 104.92C30.27 105.2 29.92 105.47 29.57 105.7C29.21 105.94 28.83 106.16 28.45 106.35C28.05 106.54 27.63 106.71 27.21 106.85C26.77 107 26.3 107.12 25.84 107.21C25.32 107.31 24.79 107.39 24.26 107.43C23.52 107.48 22.75 107.5 22 107.5C21.25 107.5 20.48 107.48 19.74 107.43C19.21 107.39 18.68 107.31 18.16 107.21C17.7 107.12 17.23 107 16.79 106.85C16.37 106.71 15.95 106.54 15.55 106.35C15.17 106.16 14.79 105.94 14.43 105.7C14.08 105.47 13.73 105.2 13.41 104.92C13.09 104.63 12.77 104.32 12.49 104C12.19 103.66 11.91 103.3 11.66 102.94C11.4 102.56 11.15 102.15 10.93 101.74C10.69 101.31 10.48 100.86 10.29 100.41C10.09 99.93 9.9 99.43 9.74 98.93C9.57 98.41 9.42 97.85 9.3 97.31C9.16 96.73 9.04 96.12 8.95 95.53C8.85 94.88 8.76 94.2 8.7 93.55C8.63 92.8 8.58 92.02 8.55 91.27C8.51 90.19 8.5 89.08 8.5 88C8.5 86.92 8.51 85.81 8.55 84.73C8.58 83.98 8.63 83.2 8.7 82.45C8.76 81.8 8.85 81.12 8.95 80.47C9.04 79.88 9.16 79.27 9.3 78.69C9.42 78.15 9.57 77.59 9.74 77.07C9.9 76.57 10.09 76.07 10.29 75.59C10.48 75.14 10.69 74.69 10.93 74.26C11.15 73.85 11.4 73.44 11.66 73.06C11.91 72.7 12.19 72.34 12.49 72C12.77 71.68 13.09 71.37 13.41 71.08C13.73 70.8 14.08 70.53 14.43 70.3C14.79 70.06 15.17 69.84 15.55 69.65C15.75 69.56 15.95 69.47 16.15 69.38C16.17 69.06 16.18 68.72 16.2 68.38C16.29 66.86 16.41 65.11 16.56 63.58C16.7 62.05 16.86 60.67 17.06 59.21C17.26 57.75 17.5 56.29 17.77 54.83C18.04 53.37 18.32 51.99 18.69 50.47C19.06 48.95 19.53 47.21 19.99 45.69C20.45 44.18 20.92 42.82 21.46 41.4C22 39.97 22.58 38.56 23.23 37.16C23.88 35.77 24.53 34.45 25.33 33.03C26.14 31.61 27.13 30 28.07 28.64C29.01 27.28 29.93 26.08 30.96 24.86C32 23.64 33.11 22.45 34.28 21.33C35.46 20.21 36.71 19.14 38.02 18.15C39.33 17.17 40.64 16.27 42.15 15.42C43.66 14.56 45.48 13.67 47.09 13.01C48.7 12.35 50.23 11.86 51.82 11.44C53.42 11.02 55.05 10.7 56.66 10.47C58.27 10.23 59.82 10.11 61.47 10.04C63.11 9.97 64.89 9.97 66.53 10.04C68.18 10.11 69.73 10.23 71.34 10.47C72.95 10.7 74.58 11.02 76.18 11.44C77.77 11.86 79.3 12.35 80.91 13.01C82.52 13.67 84.34 14.56 85.85 15.42C87.36 16.27 88.67 17.17 89.98 18.15C91.29 19.14 92.54 20.21 93.72 21.33C94.89 22.45 96 23.64 97.04 24.86C98.07 26.08 98.99 27.28 99.93 28.64C100.87 30 101.86 31.61 102.67 33.03C103.47 34.45 104.12 35.77 104.77 37.16C105.42 38.56 106 39.97 106.54 41.4C107.08 42.82 107.55 44.18 108.01 45.69C108.47 47.21 108.94 48.95 109.31 50.47C109.68 51.99 109.96 53.37 110.23 54.83C110.5 56.29 110.74 57.75 110.94 59.21C111.14 60.67 111.3 62.05 111.44 63.58C111.59 65.11 111.71 66.86 111.8 68.38C111.82 68.72 111.83 69.06 111.85 69.38C112.05 69.47 112.25 69.56 112.45 69.65C112.83 69.84 113.21 70.06 113.57 70.3C113.92 70.53 114.27 70.8 114.59 71.08C114.91 71.37 115.23 71.68 115.51 72C115.81 72.34 116.09 72.7 116.34 73.06C116.6 73.44 116.85 73.85 117.07 74.26C117.31 74.69 117.52 75.14 117.71 75.59C117.91 76.07 118.1 76.57 118.26 77.07C118.43 77.59 118.58 78.15 118.7 78.69C118.84 79.27 118.96 79.88 119.05 80.47C119.15 81.12 119.24 81.8 119.3 82.45C119.37 83.2 119.42 83.98 119.45 84.73C119.49 85.81 119.5 86.92 119.5 88ZM42 88Q42 86 41.95 84.5Q41.9 83.21 41.77 81.85Q41.66 80.64 41.47 79.45Q41.29 78.31 41.03 77.21Q40.78 76.12 40.45 75.09Q40.12 74.05 39.7 73.07Q39.29 72.08 38.79 71.16Q38.28 70.22 37.69 69.36Q37.08 68.48 36.38 67.7Q35.72 66.95 34.99 66.29Q35.03 65.92 35.07 65.55Q35.26 63.8 35.55 62.04Q35.84 60.25 36.19 58.6Q36.58 56.76 37 55.27Q37.52 53.38 38.1 51.68Q38.63 50.15 39.28 48.62Q39.93 47.07 40.63 45.7Q41.4 44.19 42.13 43.01Q43.05 41.51 44.01 40.22Q44.85 39.09 45.83 38.02Q46.79 36.97 47.78 36.09Q48.8 35.18 49.84 34.45Q50.94 33.67 51.96 33.13Q53.2 32.46 54.51 31.96Q55.56 31.55 56.86 31.23Q58.05 30.93 59.41 30.75Q60.67 30.58 62.23 30.53Q64 30.46 65.77 30.53Q67.33 30.58 68.59 30.75Q69.95 30.93 71.14 31.23Q72.44 31.55 73.49 31.96Q74.8 32.46 76.04 33.13Q77.06 33.67 78.16 34.45Q79.2 35.18 80.22 36.09Q81.21 36.97 82.17 38.02Q83.15 39.09 83.99 40.22Q84.83 41.35 85.65 42.65C83.42 43.62 81.29 45.11 79.07 46.67C77.46 47.8 75.8 48.97 74 50C68.39 53.23 64.76 55.73 61 61C56.94 66.68 55.45 71.17 54 78C52.56 84.79 52.73 90.1 52.92 95.93C53.03 99.04 53.13 102.29 53 106L46 99L38.24 105.79Q38.52 105.33 38.79 104.84Q39.29 103.92 39.7 102.93Q40.12 101.95 40.45 100.91Q40.78 99.88 41.03 98.79Q41.29 97.69 41.47 96.55Q41.66 95.36 41.77 94.15Q41.9 92.79 41.95 91.5Q42 90 42 88Z"/></svg>`;

export function escapeHtml(raw: string): string {
  return raw
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;")
    .replaceAll("/", "&#x2F;");
}

/**
 * Characters that can reorder or hide text (bidi embeddings/overrides/isolates and marks),
 * line/paragraph separators and the BOM.
 */
const INVISIBLE_FORMAT_RE = /[\u061C\u200E\u200F\u202A-\u202E\u2028\u2029\u2066-\u2069\uFEFF]/u;

export function cleanText(raw: string | null | undefined, maxLen: number): string {
  if (!raw) return "";
  let cleaned = "";
  for (const ch of raw.trim()) {
    const code = ch.codePointAt(0) ?? 0;
    if (code === 0x09 || code === 0x0a || code === 0x0d) {
      cleaned += " ";
    } else if (code < 0x20 || (code >= 0x7f && code <= 0x9f) || INVISIBLE_FORMAT_RE.test(ch)) {
      // C0/C1 control characters and bidi/format controls are dropped.
    } else {
      cleaned += ch;
    }
  }
  return Array.from(cleaned.replace(/\s+/g, " ").trim()).slice(0, maxLen).join("");
}

export function sanitizeHttpsUrl(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > MAX_URL_LEN || /\s/.test(trimmed)) return null;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "https:") return null;
    if (!parsed.hostname || parsed.username || parsed.password) return null;
    return parsed.toString();
  } catch {
    return null;
  }
}

export function isValidUuid(raw: string): boolean {
  return UUID_RE.test(raw.trim());
}

export function isValidSlug(raw: string): boolean {
  const trimmed = raw.trim();
  return trimmed.length <= MAX_SLUG_LEN && SLUG_RE.test(trimmed);
}

/**
 * The readable part of a slug: lowercase ASCII words joined by hyphens, accents folded
 * (`Città d'estate!` -> `citta-d-estate`), at most `SLUG_BASE_MAX` characters. `playlist` when
 * nothing usable is left.
 */
export function slugifyTitle(raw: string): string {
  const folded = raw
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, SLUG_BASE_MAX)
    .replace(/-+$/g, "");
  return folded || "playlist";
}

export function isValidHandle(raw: string): boolean {
  return HANDLE_RE.test(raw.trim());
}

export function isValidCode(raw: string): boolean {
  return CODE_RE.test(raw.trim());
}

export function parseEpochMs(raw: string | null): number | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!EPOCH_MS_RE.test(trimmed)) return null;
  const num = Number(trimmed);
  if (!Number.isSafeInteger(num) || num < 0) return null;
  return num;
}

function formatDurationMs(ms: number): string {
  const totalSecs = Math.max(0, Math.floor(ms / 1000));
  const mins = Math.floor(totalSecs / 60);
  const secs = totalSecs % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

function securityHeaders(contentType: string): Record<string, string> {
  return {
    "Content-Type": contentType,
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Referrer-Policy": "no-referrer",
    "Cache-Control": "no-store",
    "Content-Security-Policy":
      "default-src 'none'; style-src 'unsafe-inline' https://fonts.googleapis.com; font-src https://fonts.gstatic.com; img-src https:; script-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
  };
}

function htmlResponse(status: number, html: string): Response {
  return new Response(html, {
    status,
    headers: securityHeaders("text/html; charset=utf-8"),
  });
}

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "X-Content-Type-Options": "nosniff",
      "Cache-Control": "no-store",
    },
  });
}

interface PageOptions {
  pageTitle: string;
  ogTitle: string;
  ogDescription: string;
  ogType: string;
  ogUrl: string;
  ogImage?: string | null;
  kicker: string;
  heading: string;
  subtitle?: string;
  meta?: string;
  coverUrl?: string | null;
  primaryLabel?: string;
  /** `psytify://` deep link behind the primary button. */
  primaryHref?: string;
  /** Bounce straight into the app with a script-free `<meta http-equiv="refresh">`. */
  autoOpen?: boolean;
  downloadUrl: string;
  extraHtml?: string;
}

function renderPage(opts: PageOptions): string {
  const titleEsc = escapeHtml(opts.pageTitle);
  const ogTitleEsc = escapeHtml(opts.ogTitle);
  const ogDescEsc = escapeHtml(opts.ogDescription);
  const ogTypeEsc = escapeHtml(opts.ogType);
  const ogUrlEsc = escapeHtml(opts.ogUrl);
  const safeImage = sanitizeHttpsUrl(opts.ogImage);
  const safeCover = sanitizeHttpsUrl(opts.coverUrl);
  const safeDownload = sanitizeHttpsUrl(opts.downloadUrl) ?? DEFAULT_DOWNLOAD_URL;

  const ogImageTag = safeImage
    ? `<meta property="og:image" content="${escapeHtml(safeImage)}" />\n  <meta name="twitter:card" content="summary_large_image" />`
    : `<meta name="twitter:card" content="summary" />`;

  const coverHtml = safeCover
    ? `<div class="cover-wrap"><img class="cover" src="${escapeHtml(safeCover)}" alt="${escapeHtml(opts.heading)}" loading="eager" /></div>`
    : `<div class="cover-wrap cover-fallback">${PSYTIFY_MARK_SVG}</div>`;

  const primaryBtn =
    opts.primaryHref && opts.primaryLabel
      ? `<a class="btn btn-primary" href="${escapeHtml(opts.primaryHref)}">${escapeHtml(opts.primaryLabel)}</a>`
      : "";

  // The deep link is escaped as a whole: it lands inside a double-quoted attribute.
  const refreshTag =
    opts.autoOpen && opts.primaryHref
      ? `\n  <meta http-equiv="refresh" content="${escapeHtml(`0;url=${opts.primaryHref}`)}" />`
      : "";
  const openingNote =
    opts.autoOpen && opts.primaryHref
      ? `<p class="note">Apertura di Psytify… Se non succede nulla, tocca «Apri in Psytify» o scarica l'app.</p>`
      : "";

  return `<!DOCTYPE html>
<html lang="it">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />${refreshTag}
  <title>${titleEsc}</title>
  <meta property="og:site_name" content="Psytify" />
  <meta property="og:title" content="${ogTitleEsc}" />
  <meta property="og:description" content="${ogDescEsc}" />
  <meta property="og:type" content="${ogTypeEsc}" />
  <meta property="og:url" content="${ogUrlEsc}" />
  ${ogImageTag}
  <link rel="preconnect" href="https://fonts.googleapis.com" />
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
  <link href="https://fonts.googleapis.com/css2?family=Geist+Mono:wght@400;500&family=Geist:wght@400;500;600&display=swap" rel="stylesheet" />
  <style>
    :root {
      --bg: #0B0B0C;
      --surface: #151517;
      --surface-elevated: #252528;
      --border: #343438;
      --text: #EAE9E6;
      --muted: #929296;
      --accent: #FF8552;
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      min-height: 100vh;
      background: var(--bg);
      color: var(--text);
      font-family: 'Geist', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
      display: flex;
      align-items: center;
      justify-content: center;
      padding: 24px;
      -webkit-font-smoothing: antialiased;
    }
    .card {
      width: 100%;
      max-width: 480px;
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 28px;
    }
    .brand {
      display: flex;
      align-items: center;
      gap: 10px;
      margin-bottom: 24px;
    }
    .brand-name {
      font-size: 14px;
      font-weight: 600;
      letter-spacing: 0.04em;
      text-transform: uppercase;
      color: var(--text);
    }
    .hero {
      display: flex;
      gap: 18px;
      align-items: center;
      margin-bottom: 22px;
    }
    .cover-wrap {
      width: 88px;
      height: 88px;
      border-radius: 10px;
      overflow: hidden;
      flex: 0 0 88px;
      background: var(--surface-elevated);
      border: 1px solid var(--border);
      display: flex;
      align-items: center;
      justify-content: center;
    }
    .cover {
      width: 100%;
      height: 100%;
      object-fit: cover;
      display: block;
    }
    .cover-fallback svg { width: 38px; height: 38px; opacity: 0.9; }
    .kicker {
      font-family: 'Geist Mono', ui-monospace, monospace;
      font-size: 11px;
      font-weight: 500;
      letter-spacing: 0.08em;
      text-transform: uppercase;
      color: var(--accent);
      margin: 0 0 6px;
    }
    h1 {
      margin: 0;
      font-size: 22px;
      line-height: 1.2;
      font-weight: 600;
      color: var(--text);
      word-break: break-word;
    }
    .subtitle {
      margin: 6px 0 0;
      font-size: 14px;
      color: var(--muted);
      word-break: break-word;
    }
    .meta {
      margin: 8px 0 0;
      font-family: 'Geist Mono', ui-monospace, monospace;
      font-size: 12px;
      color: var(--muted);
    }
    .actions {
      display: flex;
      flex-direction: column;
      gap: 10px;
      margin-top: 22px;
    }
    .btn {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      height: 44px;
      padding: 0 18px;
      border-radius: 999px;
      font-size: 14px;
      font-weight: 500;
      text-decoration: none;
      transition: background-color 140ms ease, border-color 140ms ease;
    }
    .btn-primary {
      background: var(--accent);
      color: #0B0B0C;
    }
    .btn-primary:hover { background: #c5b29e; }
    .btn-secondary {
      background: var(--surface-elevated);
      color: var(--text);
      border: 1px solid var(--border);
    }
    .btn-secondary:hover { border-color: var(--accent); }
    @media (prefers-reduced-motion: reduce) {
      .btn { transition: none; }
    }
    .section {
      margin-top: 20px;
      padding-top: 16px;
      border-top: 1px solid var(--border);
    }
    .section-label {
      font-family: 'Geist Mono', ui-monospace, monospace;
      font-size: 11px;
      letter-spacing: 0.08em;
      text-transform: uppercase;
      color: var(--muted);
      margin: 0 0 10px;
    }
    .chips {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
    }
    .chip {
      font-family: 'Geist Mono', ui-monospace, monospace;
      font-size: 11px;
      color: var(--text);
      background: var(--surface-elevated);
      border: 1px solid var(--border);
      border-radius: 999px;
      padding: 4px 10px;
    }
    .tracks {
      list-style: none;
      margin: 0;
      padding: 0;
      display: flex;
      flex-direction: column;
      gap: 8px;
    }
    .track-row {
      display: flex;
      justify-content: space-between;
      align-items: baseline;
      gap: 12px;
      font-size: 13px;
    }
    .track-name { color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .track-dur { font-family: 'Geist Mono', ui-monospace, monospace; font-size: 11px; color: var(--muted); flex-shrink: 0; }
    .note {
      margin: 18px 0 0;
      font-size: 12px;
      line-height: 1.45;
      color: var(--muted);
    }
  </style>
</head>
<body>
  <main class="card">
    <div class="brand">
      ${PSYTIFY_MARK_SVG}
      <span class="brand-name">Psytify</span>
    </div>
    <div class="hero">
      ${coverHtml}
      <div class="info">
        <p class="kicker">${escapeHtml(opts.kicker)}</p>
        <h1>${escapeHtml(opts.heading)}</h1>
        ${opts.subtitle ? `<p class="subtitle">${escapeHtml(opts.subtitle)}</p>` : ""}
        ${opts.meta ? `<p class="meta">${escapeHtml(opts.meta)}</p>` : ""}
      </div>
    </div>
    ${opts.extraHtml ?? ""}
    <div class="actions">
      ${primaryBtn}
      <a class="btn btn-secondary" href="${escapeHtml(safeDownload)}" rel="noopener noreferrer">Scarica Psytify</a>
    </div>
    ${openingNote}
  </main>
</body>
</html>`;
}

async function sha256Hex(value: string): Promise<string> {
  const data = new TextEncoder().encode(value);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

function constantTimeEqualHex(a: string, b: string): boolean {
  if (a.length !== b.length || a.length === 0) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i += 1) {
    diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  }
  return diff === 0;
}

function randomCode(len: number): string {
  const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  const bytes = new Uint8Array(len);
  crypto.getRandomValues(bytes);
  let out = "";
  for (const b of bytes) {
    out += alphabet[b % alphabet.length];
  }
  return out;
}

function randomSlugSuffix(): string {
  const alphabet = "abcdefghijkmnpqrstuvwxyz23456789";
  const bytes = new Uint8Array(SLUG_SUFFIX_LEN);
  crypto.getRandomValues(bytes);
  let out = "";
  for (const b of bytes) out += alphabet[b % alphabet.length];
  return out;
}

/**
 * A slug nobody else of this owner has: `<title-words>-<16 random characters>`. The suffix is what
 * keeps a private playlist's link unguessable (the link is its only access) and unique.
 */
async function allocateSlug(db: D1DatabaseLike, ownerHandle: string, title: string): Promise<string> {
  const base = slugifyTitle(title);
  for (let attempt = 0; attempt < 5; attempt += 1) {
    const candidate = `${base}-${randomSlugSuffix()}`;
    const taken = await db
      .prepare("SELECT 1 AS taken FROM collab_playlists WHERE lower(owner_handle) = lower(?) AND slug = ?")
      .bind(ownerHandle, candidate)
      .first();
    if (!taken) return candidate;
  }
  const shortBase = base.slice(0, MAX_SLUG_LEN - 1 - SLUG_SUFFIX_LEN).replace(/-+$/g, "") || "p";
  return `${shortBase}-${randomSlugSuffix()}`;
}

function randomToken(): string {
  const bytes = new Uint8Array(24);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

function bearerToken(request: Request): string | null {
  const header = request.headers.get("Authorization") ?? "";
  const match = /^Bearer\s+(\S+)$/i.exec(header.trim());
  return match ? match[1] : null;
}

type JsonBody<T> = { ok: true; value: T } | { ok: false; response: Response };

/**
 * Reads a JSON object body: `Content-Type: application/json` only (415), `Content-Length` checked
 * before reading and the streamed size capped in bytes (413), anything else unparsable is 400.
 */
async function readJsonBody<T>(request: Request): Promise<JsonBody<T>> {
  const invalid = (): JsonBody<T> => ({ ok: false, response: jsonResponse(400, { error: "Payload JSON non valido." }) });
  const contentType = (request.headers.get("Content-Type") ?? "").split(";")[0].trim().toLowerCase();
  if (contentType !== "application/json") {
    return {
      ok: false,
      response: jsonResponse(415, { error: "Content-Type deve essere application/json." }),
    };
  }
  const tooLarge = (): JsonBody<T> => ({
    ok: false,
    response: jsonResponse(413, { error: "Payload troppo grande." }),
  });
  const declared = request.headers.get("Content-Length");
  if (declared !== null && /^\d+$/.test(declared.trim()) && Number(declared) > MAX_BODY_BYTES) {
    return tooLarge();
  }
  try {
    const reader = request.body?.getReader();
    if (!reader) return invalid();
    const chunks: Uint8Array[] = [];
    let total = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      total += value.byteLength;
      if (total > MAX_BODY_BYTES) {
        await reader.cancel();
        return tooLarge();
      }
      chunks.push(value);
    }
    if (total === 0) return invalid();
    const bytes = new Uint8Array(total);
    let offset = 0;
    for (const chunk of chunks) {
      bytes.set(chunk, offset);
      offset += chunk.byteLength;
    }
    const parsed = JSON.parse(new TextDecoder("utf-8", { fatal: true, ignoreBOM: false }).decode(bytes)) as unknown;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return invalid();
    return { ok: true, value: parsed as T };
  } catch {
    return invalid();
  }
}

function sanitizeTrack(raw: unknown): CollabTrackInput | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const obj = raw as Record<string, unknown>;
  const id = typeof obj.id === "string" ? obj.id.trim().toLowerCase() : "";
  const title = cleanText(typeof obj.title === "string" ? obj.title : "", MAX_TITLE_LEN);
  const artistId = typeof obj.artist_id === "string" ? obj.artist_id.trim().toLowerCase() : "";
  const artistName = cleanText(typeof obj.artist_name === "string" ? obj.artist_name : "", MAX_ARTIST_LEN);
  if (!isValidUuid(id) || !title || !isValidUuid(artistId) || !artistName) return null;
  const albumId =
    typeof obj.album_id === "string" && isValidUuid(obj.album_id) ? obj.album_id.trim().toLowerCase() : null;
  const albumTitle =
    typeof obj.album_title === "string" ? cleanText(obj.album_title, MAX_TITLE_LEN) || null : null;
  const durationRaw = typeof obj.duration_ms === "number" ? obj.duration_ms : 0;
  const durationMs = Number.isFinite(durationRaw) && durationRaw >= 0 ? Math.floor(durationRaw) : 0;
  const coverUrl = sanitizeHttpsUrl(typeof obj.cover_url === "string" ? obj.cover_url : null);
  const audioFormat =
    cleanText(typeof obj.audio_format === "string" ? obj.audio_format : "m4a", 16) || "m4a";
  return {
    id,
    title,
    artist_id: artistId,
    artist_name: artistName,
    album_id: albumId,
    album_title: albumTitle,
    duration_ms: durationMs,
    cover_url: coverUrl,
    audio_format: audioFormat,
    has_video: Boolean(obj.has_video),
    downloadable: Boolean(obj.downloadable),
  };
}

/**
 * The invite code is a capability: whoever holds it can join and edit. The public playlist
 * link (`/p/<handle>/<id>`) is meant to be shared widely, so the code is only ever returned to
 * the authenticated owner (`includeInvite`) and never to anonymous readers.
 */
function serializePlaylist(
  row: PlaylistRow,
  members: MemberRow[],
  tracks: TrackRow[],
  extra?: Record<string, unknown>,
  includeInvite = false,
) {
  return {
    playlist: {
      id: row.id,
      title: row.title,
      owner_handle: row.owner_handle,
      owner_name: row.owner_name,
      cover_url: row.cover_url,
      slug: row.slug ?? null,
      public: Boolean(row.public),
      invite_code: includeInvite ? row.invite_code : null,
      created_at: row.created_at,
      updated_at: row.updated_at,
    },
    contributors: members
      .filter((m) => m.revoked_at === null)
      .map((m) => ({
        handle: m.handle,
        display_name: m.display_name,
        role: m.role,
        joined_at: m.joined_at,
      })),
    tracks: tracks.map((t) => ({
      id: t.track_id,
      title: t.title,
      artist_id: t.artist_id,
      artist_name: t.artist_name,
      album_id: t.album_id,
      album_title: t.album_title,
      duration_ms: t.duration_ms,
      cover_url: t.cover_url,
      audio_format: t.audio_format,
      has_video: Boolean(t.has_video),
      downloadable: Boolean(t.downloadable),
      added_by_handle: t.added_by_handle,
      added_at: t.added_at,
    })),
    ...extra,
  };
}

async function loadBundle(db: D1DatabaseLike, playlistId: string) {
  const playlist = await db
    .prepare("SELECT * FROM collab_playlists WHERE id = ?")
    .bind(playlistId)
    .first<PlaylistRow>();
  if (!playlist) return null;
  const membersRes = await db
    .prepare("SELECT * FROM collab_members WHERE playlist_id = ? AND revoked_at IS NULL ORDER BY joined_at ASC")
    .bind(playlistId)
    .all<MemberRow>();
  const tracksRes = await db
    .prepare("SELECT * FROM collab_tracks WHERE playlist_id = ? ORDER BY position ASC, id ASC")
    .bind(playlistId)
    .all<TrackRow>();
  return { playlist, members: membersRes.results, tracks: tracksRes.results };
}

async function findPlaylistBySlug(db: D1DatabaseLike, handle: string, slug: string): Promise<PlaylistRow | null> {
  return db
    .prepare("SELECT * FROM collab_playlists WHERE lower(owner_handle) = lower(?) AND slug = ?")
    .bind(handle, slug)
    .first<PlaylistRow>();
}

/**
 * The playlist a link points at: the slug first (the current links), then the UUID (the links
 * published before slugs, which must keep working). `null` when nothing matches.
 */
async function findPlaylistByRef(db: D1DatabaseLike, handle: string, ref: string): Promise<PlaylistRow | null> {
  const bySlug = await findPlaylistBySlug(db, handle, ref.toLowerCase());
  if (bySlug) return bySlug;
  if (!isValidUuid(ref)) return null;
  return db
    .prepare("SELECT * FROM collab_playlists WHERE id = ?")
    .bind(ref.toLowerCase())
    .first<PlaylistRow>();
}

const TRACK_COLUMNS =
  "(playlist_id, track_id, position, title, artist_id, artist_name, album_id, album_title, duration_ms, cover_url, audio_format, has_video, downloadable, added_by_handle, added_at)";
const TRACK_ROW_PLACEHOLDERS = "(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

interface TrackToInsert {
  position: number;
  track: CollabTrackInput;
  addedBy: string;
  addedAt: number;
}

/** Multi-row inserts, at most `TRACKS_PER_INSERT` rows each so D1's 100-parameter cap holds. */
function insertTrackStatements(
  db: D1DatabaseLike,
  playlistId: string,
  rows: TrackToInsert[],
): D1PreparedStatementLike[] {
  const statements: D1PreparedStatementLike[] = [];
  for (let i = 0; i < rows.length; i += TRACKS_PER_INSERT) {
    const chunk = rows.slice(i, i + TRACKS_PER_INSERT);
    const sql = `INSERT OR IGNORE INTO collab_tracks ${TRACK_COLUMNS} VALUES ${chunk.map(() => TRACK_ROW_PLACEHOLDERS).join(", ")}`;
    const values = chunk.flatMap(({ position, track: t, addedBy, addedAt }) => [
      playlistId,
      t.id,
      position,
      t.title,
      t.artist_id,
      t.artist_name,
      t.album_id ?? null,
      t.album_title ?? null,
      t.duration_ms,
      t.cover_url ?? null,
      t.audio_format ?? "m4a",
      t.has_video ? 1 : 0,
      t.downloadable ? 1 : 0,
      addedBy,
      addedAt,
    ]);
    statements.push(db.prepare(sql).bind(...values));
  }
  return statements;
}

/**
 * Runs statements through `batch()` (one implicit transaction per call), at most
 * `MAX_BATCH_STATEMENTS` per call; one by one when the binding has no `batch()`. A publish of
 * `MAX_TRACKS` tracks needs ~85 statements, so it stays a single all-or-nothing batch. Returns
 * the per-statement results (`meta.changes`).
 */
async function runAll(
  db: D1DatabaseLike,
  statements: D1PreparedStatementLike[],
): Promise<Array<{ meta?: { changes?: number } }>> {
  const results: Array<{ meta?: { changes?: number } }> = [];
  if (statements.length === 0) return results;
  if (!db.batch) {
    for (const stmt of statements) results.push(await stmt.run());
    return results;
  }
  for (let i = 0; i < statements.length; i += MAX_BATCH_STATEMENTS) {
    const out = await db.batch(statements.slice(i, i + MAX_BATCH_STATEMENTS));
    results.push(...(out as Array<{ meta?: { changes?: number } }>));
  }
  return results;
}

/** Error code of a token that no active member holds (revoked or never valid). */
export const ACCESS_REVOKED = "access_revoked";

async function authorizeMember(
  db: D1DatabaseLike,
  playlistId: string,
  token: string | null,
): Promise<{ playlist: PlaylistRow; handle: string; isOwner: boolean } | { status: number; error: string; code?: string }> {
  if (!token) return { status: 401, error: "Token di autorizzazione mancante." };
  const playlist = await db
    .prepare("SELECT * FROM collab_playlists WHERE id = ?")
    .bind(playlistId)
    .first<PlaylistRow>();
  if (!playlist) return { status: 404, error: "Playlist collaborativa non trovata." };
  const tokenHash = await sha256Hex(token);
  if (constantTimeEqualHex(tokenHash, playlist.owner_token_hash)) {
    return { playlist, handle: playlist.owner_handle, isOwner: true };
  }
  const membersRes = await db
    .prepare("SELECT * FROM collab_members WHERE playlist_id = ? AND revoked_at IS NULL")
    .bind(playlistId)
    .all<MemberRow>();
  for (const member of membersRes.results) {
    if (member.token_hash && constantTimeEqualHex(tokenHash, member.token_hash)) {
      return { playlist, handle: member.handle, isOwner: false };
    }
  }
  // `access_revoked`: the token belongs to no active member (revoked, or never valid). The app drops a
  // collaborator binding only on this code.
  return { status: 403, error: "Accesso non autorizzato o collaborazione revocata.", code: ACCESS_REVOKED };
}

/** Normalises the configured fingerprints; falls back to the release certificate. */
export function androidCertFingerprints(raw: string | undefined): string[] {
  const parsed = (raw ?? "")
    .split(",")
    .map((f) => f.trim().toUpperCase())
    .filter((f) => SHA256_FINGERPRINT_RE.test(f));
  return parsed.length > 0 ? [...new Set(parsed)] : [DEFAULT_ANDROID_CERT_SHA256];
}

/** Digital Asset Links: lets Android open https share links straight in the app. */
function assetLinksResponse(env: Env): Response {
  const body = [
    {
      relation: ["delegate_permission/common.handle_all_urls"],
      target: {
        namespace: "android_app",
        package_name: ANDROID_PACKAGE,
        sha256_cert_fingerprints: androidCertFingerprints(env.ANDROID_CERT_SHA256),
      },
    },
  ];
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: {
      "Content-Type": "application/json",
      "X-Content-Type-Options": "nosniff",
      "Cache-Control": "public, max-age=3600",
    },
  });
}

function handleListenPage(url: URL, downloadUrl: string): Response {
  const jamParam = url.searchParams.get("jam");
  if (jamParam && !url.searchParams.get("track")) {
    if (!isValidCode(jamParam)) {
      return htmlResponse(
        400,
        renderPage({
          pageTitle: "Codice Jam non valido — Psytify",
          ogTitle: "Psytify Jam",
          ogDescription: "Codice sessione non valido.",
          ogType: "website",
          ogUrl: url.toString(),
          kicker: "Errore",
          heading: "Codice Jam non valido",
          subtitle: "Controlla il link condiviso e riprova.",
          downloadUrl,
        }),
      );
    }
    return renderJamPage(jamParam.trim(), url.toString(), downloadUrl);
  }

  const trackId = url.searchParams.get("track")?.trim() ?? "";
  if (!isValidUuid(trackId)) {
    return htmlResponse(
      400,
      renderPage({
        pageTitle: "Link brano non valido — Psytify",
        ogTitle: "Psytify",
        ogDescription: "Link di ascolto non valido.",
        ogType: "website",
        ogUrl: url.toString(),
        kicker: "Errore",
        heading: "Brano non trovato",
        subtitle: "Questo link non contiene un identificativo valido.",
        downloadUrl,
      }),
    );
  }

  // The track lives only in the sender's library, so the page cannot look it up: title and artist
  // come from the link (needed for Discord/Telegram previews). They are escaped, stripped of
  // control/bidi characters and capped, and the page never presents them as verified.
  const title = cleanText(url.searchParams.get("title"), MAX_LISTEN_TEXT_LEN) || "Brano su Psytify";
  const artist = cleanText(url.searchParams.get("artist"), MAX_LISTEN_TEXT_LEN);
  const cover = sanitizeHttpsUrl(url.searchParams.get("cover"));
  const epochMs = parseEpochMs(url.searchParams.get("t"));
  const deepLink =
    epochMs !== null ? `psytify://listen?track=${trackId}&t=${epochMs}` : `psytify://listen?track=${trackId}`;
  const ogTitle = artist ? `${title} · ${artist} — Psytify` : `${title} — Psytify`;

  return htmlResponse(
    200,
    renderPage({
      pageTitle: ogTitle,
      ogTitle,
      ogDescription: "Ascolta dallo stesso punto su Psytify.",
      ogType: "music.song",
      ogUrl: url.toString(),
      ogImage: cover,
      kicker: "In ascolto ora",
      heading: title,
      subtitle: artist || undefined,
      coverUrl: cover,
      primaryLabel: "Apri in Psytify",
      primaryHref: deepLink,
      autoOpen: true,
      downloadUrl,
    }),
  );
}

function renderJamPage(code: string, pageUrl: string, downloadUrl: string): Response {
  const deepLink = `psytify://jam?code=${encodeURIComponent(code)}`;
  return htmlResponse(
    200,
    renderPage({
      pageTitle: `Jam ${code} — Psytify`,
      ogTitle: `Jam ${code} — Psytify`,
      ogDescription: "Unisciti alla Jam e ascolta in sincronia su Psytify.",
      ogType: "website",
      ogUrl: pageUrl,
      kicker: "Psytify Jam",
      heading: `Sessione ${code}`,
      subtitle: "Ascolta in sincronia con chi ha condiviso la stanza.",
      primaryLabel: "Apri in Psytify",
      primaryHref: deepLink,
      autoOpen: true,
      downloadUrl,
    }),
  );
}

async function handlePlaylistPage(
  handle: string,
  ref: string,
  pageUrl: string,
  env: Env,
  downloadUrl: string,
): Promise<Response> {
  if (
    handle !== handle.trim() ||
    ref !== ref.trim() ||
    !isValidHandle(handle) ||
    !(isValidUuid(ref) || isValidSlug(ref))
  ) {
    return htmlResponse(
      400,
      renderPage({
        pageTitle: "Playlist non valida — Psytify",
        ogTitle: "Psytify",
        ogDescription: "Link playlist non valido.",
        ogType: "website",
        ogUrl: pageUrl,
        kicker: "Errore",
        heading: "Playlist non valida",
        subtitle: "Il link della playlist non è valido.",
        downloadUrl,
      }),
    );
  }

  // The handle in the URL is never shown as the owner: it is attacker-controlled. Only the
  // stored owner is displayed, and a URL that names someone else is a 404.
  let heading = "Playlist condivisa";
  let subtitle = "Apri questa playlist condivisa in Psytify.";
  let ogTitle = "Playlist condivisa — Psytify";
  let deepHandle = handle;
  // The app link names the playlist by UUID once the store has told us which one it is; until then
  // (no database) it carries the slug and the app resolves it.
  let deepRef = ref;
  let meta: string | undefined;
  let cover: string | null = null;
  let extraHtml = "";

  if (env.DB) {
    const row = await findPlaylistByRef(env.DB, handle, ref);
    const bundle = row ? await loadBundle(env.DB, row.id) : null;
    if (bundle) {
      deepRef = bundle.playlist.id;
      if (bundle.playlist.owner_handle.toLowerCase() !== handle.toLowerCase()) {
        return htmlResponse(
          404,
          renderPage({
            pageTitle: "Playlist non trovata — Psytify",
            ogTitle: "Playlist non trovata — Psytify",
            ogDescription: "Questa playlist non esiste a questo indirizzo.",
            ogType: "website",
            ogUrl: pageUrl,
            kicker: "404",
            heading: "Playlist non trovata",
            subtitle: "Il link non corrisponde a nessuna playlist condivisa.",
            downloadUrl,
          }),
        );
      }
      deepHandle = bundle.playlist.owner_handle;
      heading = bundle.playlist.title;
      subtitle = `di ${bundle.playlist.owner_name} (@${bundle.playlist.owner_handle})`;
      ogTitle = `${heading} · @${bundle.playlist.owner_handle} — Psytify`;
      // Only the owner-set cover: a collaborator's track art must not become the page image.
      cover = bundle.playlist.cover_url;
      const totalMs = bundle.tracks.reduce((sum, t) => sum + t.duration_ms, 0);
      const mins = Math.round(totalMs / 60_000);
      meta = `${bundle.tracks.length} brani${mins > 0 ? ` · ${mins} min` : ""}`;
      if (bundle.members.length > 1) {
        const chips = bundle.members
          .map((m) => `<span class="chip">@${escapeHtml(m.handle)}</span>`)
          .join("");
        extraHtml += `<div class="section"><p class="section-label">Collaboratori (${bundle.members.length})</p><div class="chips">${chips}</div></div>`;
      }
      if (bundle.tracks.length > 0) {
        const items = bundle.tracks
          .slice(0, 12)
          .map(
            (t) =>
              `<li class="track-row"><span class="track-name">${escapeHtml(t.title)} — ${escapeHtml(t.artist_name)}</span><span class="track-dur">${escapeHtml(formatDurationMs(t.duration_ms))}</span></li>`,
          )
          .join("");
        extraHtml += `<div class="section"><p class="section-label">Brani</p><ul class="tracks">${items}</ul></div>`;
      }
    }
  }

  const deepLink = `psytify://playlist/${encodeURIComponent(deepHandle)}/${encodeURIComponent(deepRef)}`;
  return htmlResponse(
    200,
    renderPage({
      pageTitle: `${heading} — Psytify`,
      ogTitle,
      ogDescription: "Apri questa playlist direttamente in Psytify.",
      ogType: "music.playlist",
      ogUrl: pageUrl,
      ogImage: cover,
      kicker: "Playlist",
      heading,
      subtitle,
      meta,
      coverUrl: cover,
      primaryLabel: "Apri in Psytify",
      primaryHref: deepLink,
      autoOpen: true,
      downloadUrl,
      extraHtml,
    }),
  );
}

interface PublicPlaylistRow {
  id: string;
  slug: string | null;
  title: string;
  owner_handle: string;
  owner_name: string;
  cover_url: string | null;
  updated_at: number;
  track_count: number;
}

/** The playlists `handle` chose to show on their profile, most recently changed first. */
async function listPublicPlaylists(db: D1DatabaseLike, handle: string): Promise<PublicPlaylistRow[]> {
  const res = await db
    .prepare(
      "SELECT p.id, p.slug, p.title, p.owner_handle, p.owner_name, p.cover_url, p.updated_at, " +
        "(SELECT COUNT(*) FROM collab_tracks t WHERE t.playlist_id = p.id) AS track_count " +
        "FROM collab_playlists p WHERE lower(p.owner_handle) = lower(?) AND p.public = 1 " +
        "ORDER BY p.updated_at DESC LIMIT ?",
    )
    .bind(handle, MAX_PUBLIC_PLAYLISTS)
    .all<PublicPlaylistRow>();
  return res.results;
}

/** `/p/<handle>` read by the app: the public playlists with the path of each link. */
async function handleProfileJson(handle: string, env: Env): Promise<Response> {
  if (handle !== handle.trim() || !isValidHandle(handle)) {
    return jsonResponse(400, { error: "Handle non valido." });
  }
  const rows = env.DB ? await listPublicPlaylists(env.DB, handle) : [];
  return jsonResponse(200, {
    handle,
    playlists: rows.map((row) => ({
      id: row.id,
      slug: row.slug,
      title: row.title,
      owner_handle: row.owner_handle,
      owner_name: row.owner_name,
      cover_url: row.cover_url,
      track_count: row.track_count,
      updated_at: row.updated_at,
      path: `/p/${encodeURIComponent(row.owner_handle)}/${encodeURIComponent(row.slug ?? row.id)}`,
    })),
  });
}

/** `/p/<handle>` in a browser: the same list as links. */
async function handleProfilePage(handle: string, pageUrl: string, env: Env, downloadUrl: string): Promise<Response> {
  if (handle !== handle.trim() || !isValidHandle(handle)) {
    return htmlResponse(
      400,
      renderPage({
        pageTitle: "Profilo non valido — Psytify",
        ogTitle: "Psytify",
        ogDescription: "Link profilo non valido.",
        ogType: "website",
        ogUrl: pageUrl,
        kicker: "Errore",
        heading: "Profilo non valido",
        subtitle: "Il link del profilo non è valido.",
        downloadUrl,
      }),
    );
  }
  const rows = env.DB ? await listPublicPlaylists(env.DB, handle) : [];
  let extraHtml = "";
  if (rows.length > 0) {
    const items = rows
      .map((row) => {
        const href = `/p/${encodeURIComponent(row.owner_handle)}/${encodeURIComponent(row.slug ?? row.id)}`;
        return `<li class="track-row"><a class="track-name" href="${escapeHtml(href)}">${escapeHtml(row.title)}</a><span class="track-dur">${row.track_count} brani</span></li>`;
      })
      .join("");
    extraHtml = `<div class="section"><p class="section-label">Playlist pubbliche</p><ul class="tracks">${items}</ul></div>`;
  }
  return htmlResponse(
    200,
    renderPage({
      pageTitle: `@${handle} — Psytify`,
      ogTitle: `@${handle} — Psytify`,
      ogDescription: "Le playlist pubbliche su Psytify.",
      ogType: "profile",
      ogUrl: pageUrl,
      kicker: "Profilo",
      heading: `@${handle}`,
      subtitle: rows.length > 0 ? undefined : "Nessuna playlist pubblica.",
      downloadUrl,
      extraHtml,
    }),
  );
}

/**
 * `PATCH /p/<handle>/<slug>` with `{ "public": true | false }`: lists the playlist on the owner's
 * profile or takes it off. Owner token only; it does not touch `updated_at`, so a republish in
 * progress is not made stale by it.
 */
async function handlePlaylistVisibility(request: Request, handle: string, ref: string, env: Env): Promise<Response> {
  const db = env.DB;
  if (!db) return jsonResponse(503, { error: "Database D1 non configurato." });
  if (
    handle !== handle.trim() ||
    ref !== ref.trim() ||
    !isValidHandle(handle) ||
    !(isValidUuid(ref) || isValidSlug(ref))
  ) {
    return jsonResponse(400, { error: "Link playlist non valido." });
  }
  // Require a bearer token before looking up the playlist, so unauthenticated callers cannot
  // distinguish private existing slugs (401) from missing ones (404).
  const token = bearerToken(request);
  if (!token) return jsonResponse(401, { error: "Token di autorizzazione mancante." });
  const parsedBody = await readJsonBody<Record<string, unknown>>(request);
  if (!parsedBody.ok) return parsedBody.response;
  if (typeof parsedBody.value.public !== "boolean") {
    return jsonResponse(400, { error: "Serve public: true o false." });
  }
  const row = await findPlaylistByRef(db, handle, ref);
  if (!row || row.owner_handle.toLowerCase() !== handle.toLowerCase()) {
    return jsonResponse(404, { error: "Playlist non trovata." });
  }
  const auth = await authorizeMember(db, row.id, token);
  if ("error" in auth) return jsonResponse(auth.status, { error: auth.error, code: auth.code });
  if (!auth.isOwner) return jsonResponse(403, { error: "Solo il proprietario può cambiare la visibilità." });
  const isPublic = parsedBody.value.public ? 1 : 0;
  await db.prepare("UPDATE collab_playlists SET public = ? WHERE id = ?").bind(isPublic, row.id).run();
  return jsonResponse(200, { id: row.id, slug: row.slug, public: Boolean(isPublic) });
}

async function handleCollabPage(
  inviteCode: string,
  pageUrl: string,
  env: Env,
  downloadUrl: string,
): Promise<Response> {
  if (!isValidCode(inviteCode)) {
    return htmlResponse(
      400,
      renderPage({
        pageTitle: "Invito non valido — Psytify",
        ogTitle: "Psytify Collaborazione",
        ogDescription: "Codice invito non valido.",
        ogType: "website",
        ogUrl: pageUrl,
        kicker: "Errore",
        heading: "Invito non valido",
        subtitle: "Controlla il link di invito collaborativo.",
        downloadUrl,
      }),
    );
  }

  const code = inviteCode.trim();
  let heading = "Invito a collaborare";
  let subtitle = "Apri l'invito in Psytify: l'accettazione avviene nell'app, dopo la tua conferma.";
  let meta: string | undefined;
  let cover: string | null = null;
  let extraHtml = "";

  if (env.DB) {
    const row = await env.DB.prepare("SELECT * FROM collab_playlists WHERE invite_code = ?")
      .bind(code)
      .first<PlaylistRow>();
    if (!row) {
      return htmlResponse(
        404,
        renderPage({
          pageTitle: "Invito scaduto o revocato — Psytify",
          ogTitle: "Invito non trovato — Psytify",
          ogDescription: "Questo invito collaborativo non è più attivo.",
          ogType: "website",
          ogUrl: pageUrl,
          kicker: "Collaborazione",
          heading: "Invito non trovato",
          subtitle: "L'invito potrebbe essere stato revocato o rigenerato dal proprietario.",
          downloadUrl,
        }),
      );
    }
    const bundle = await loadBundle(env.DB, row.id);
    if (bundle) {
      heading = bundle.playlist.title;
      subtitle = `Invito collaborativo di ${bundle.playlist.owner_name} (@${bundle.playlist.owner_handle}). Si accetta nell'app, dopo la tua conferma.`;
      cover = bundle.playlist.cover_url;
      meta = `${bundle.tracks.length} brani · ${bundle.members.length} collaboratori`;
      if (bundle.members.length > 0) {
        const chips = bundle.members
          .map((m) => `<span class="chip">@${escapeHtml(m.handle)}</span>`)
          .join("");
        extraHtml = `<div class="section"><p class="section-label">Partecipanti</p><div class="chips">${chips}</div></div>`;
      }
    }
  }

  const deepLink = `psytify://collab/${encodeURIComponent(code)}`;
  return htmlResponse(
    200,
    renderPage({
      pageTitle: `${heading} — Invito Psytify`,
      ogTitle: `${heading} — Invito collaborativo Psytify`,
      ogDescription: "Apri l'invito in Psytify: l'accettazione avviene nell'app, dopo la tua conferma.",
      ogType: "music.playlist",
      ogUrl: pageUrl,
      ogImage: cover,
      kicker: "Playlist collaborativa",
      heading,
      subtitle,
      meta,
      coverUrl: cover,
      primaryLabel: "Apri in Psytify",
      primaryHref: deepLink,
      autoOpen: true,
      downloadUrl,
      extraHtml,
    }),
  );
}

async function handleCollabApi(request: Request, url: URL, env: Env): Promise<Response> {
  const db = env.DB;
  if (!db) {
    return jsonResponse(503, { error: "Database D1 non configurato." });
  }
  const sub = url.pathname.replace(/^\/api\/v1\/collab/, "");

  if (request.method === "POST" && sub === "/playlists") {
    const parsedBody = await readJsonBody<Record<string, unknown>>(request);
    if (!parsedBody.ok) return parsedBody.response;
    const body = parsedBody.value;
    const title = cleanText(typeof body.title === "string" ? body.title : "", MAX_TITLE_LEN);
    const ownerHandle = typeof body.owner_handle === "string" ? body.owner_handle.trim() : "";
    const ownerName =
      cleanText(typeof body.owner_name === "string" ? body.owner_name : ownerHandle, 80) || ownerHandle;
    const coverUrl = sanitizeHttpsUrl(typeof body.cover_url === "string" ? body.cover_url : null);
    if (!title || !isValidHandle(ownerHandle)) {
      return jsonResponse(400, { error: "Titolo o handle proprietario non validi." });
    }
    if (body.public !== undefined && body.public !== null && typeof body.public !== "boolean") {
      return jsonResponse(400, { error: "Serve public: true o false." });
    }
    const requestedId = typeof body.id === "string" ? body.id.trim().toLowerCase() : "";
    const playlistId = requestedId ? (isValidUuid(requestedId) ? requestedId : "") : crypto.randomUUID();
    if (!playlistId) return jsonResponse(400, { error: "ID playlist non valido." });

    const rawTracks = Array.isArray(body.tracks) ? body.tracks : [];
    const tracks: CollabTrackInput[] = [];
    const seenIds = new Set<string>();
    for (const item of rawTracks.slice(0, MAX_TRACKS)) {
      const clean = sanitizeTrack(item);
      if (clean && !seenIds.has(clean.id)) {
        seenIds.add(clean.id);
        tracks.push(clean);
      }
    }

    const now = Date.now();
    const existing = await db
      .prepare("SELECT * FROM collab_playlists WHERE id = ?")
      .bind(playlistId)
      .first<PlaylistRow>();

    if (existing) {
      const auth = await authorizeMember(db, playlistId, bearerToken(request));
      if ("error" in auth) return jsonResponse(auth.status, { error: auth.error, code: auth.code });
      if (!auth.isOwner) return jsonResponse(403, { error: "Solo il proprietario può aggiornare i metadati." });

      const inviteCode = existing.invite_code ?? randomCode(8);
      // A playlist published before slugs existed gets one now; an assigned slug never changes, so
      // links already handed out keep working when the title does.
      const slug = existing.slug ?? (await allocateSlug(db, existing.owner_handle, title));
      const isPublic = typeof body.public === "boolean" ? (body.public ? 1 : 0) : existing.public;
      // Preserve the existing cover when the caller omits cover_url (e.g. title-only updates or
      // clients that do not send covers); an explicit null/empty value clears it.
      const nextCoverUrl = "cover_url" in body ? coverUrl : existing.cover_url;
      if (!Array.isArray(body.tracks)) {
        // Metadata only: nothing destructive, so no precondition.
        await db
          .prepare(
            "UPDATE collab_playlists SET title = ?, cover_url = ?, invite_code = ?, slug = ?, public = ?, updated_at = ? WHERE id = ?",
          )
          .bind(title, nextCoverUrl, inviteCode, slug, isPublic, Math.max(now, existing.updated_at + 1), playlistId)
          .run();
      } else {
        // Republishing the track list replaces it, so the owner must prove they saw the latest
        // version: `if_updated_at` is the `playlist.updated_at` they last received.
        if (body.if_updated_at === undefined || body.if_updated_at === null) {
          return jsonResponse(428, {
            error: "Serve if_updated_at: aggiorna la playlist prima di ripubblicarla.",
            code: "precondition_required",
            current_updated_at: existing.updated_at,
          });
        }
        const expected = body.if_updated_at;
        if (typeof expected !== "number" || !Number.isSafeInteger(expected) || expected < 0) {
          return jsonResponse(400, { error: "if_updated_at non valido." });
        }
        const stale = (current: number) =>
          jsonResponse(409, {
            error: "La playlist è cambiata dall'ultima sincronizzazione: aggiornala prima di ripubblicare.",
            code: "playlist_changed",
            current_updated_at: current,
          });
        if (existing.updated_at !== expected) return stale(existing.updated_at);

        // Compare-and-swap on updated_at: closes the window between the check above and the
        // writes below (a collaborator editing in between makes this 0 changes).
        const nextUpdatedAt = Math.max(now, expected + 1);
        const claimed = await db
          .prepare("UPDATE collab_playlists SET updated_at = ? WHERE id = ? AND updated_at = ?")
          .bind(nextUpdatedAt, playlistId, expected)
          .run();
        if ((claimed.meta?.changes ?? 0) === 0) {
          const fresh = await db
            .prepare("SELECT updated_at FROM collab_playlists WHERE id = ?")
            .bind(playlistId)
            .first<{ updated_at: number }>();
          return stale(fresh?.updated_at ?? existing.updated_at);
        }

        // Keep who added each track: the owner re-publishing must not take credit for
        // tracks the collaborators contributed.
        const prior = await db
          .prepare("SELECT track_id, added_by_handle, added_at FROM collab_tracks WHERE playlist_id = ?")
          .bind(playlistId)
          .all<Pick<TrackRow, "track_id" | "added_by_handle" | "added_at">>();
        const priorById = new Map(prior.results.map((r) => [r.track_id, r]));
        const statements: D1PreparedStatementLike[] = [
          db
            .prepare(
              "UPDATE collab_playlists SET title = ?, cover_url = ?, invite_code = ?, slug = ?, public = ? WHERE id = ?",
            )
            .bind(title, nextCoverUrl, inviteCode, slug, isPublic, playlistId),
          // Only tracks the owner could have seen: one a collaborator added after the check
          // above (added_at > expected) survives.
          db
            .prepare("DELETE FROM collab_tracks WHERE playlist_id = ? AND added_at <= ?")
            .bind(playlistId, expected),
          ...insertTrackStatements(
            db,
            playlistId,
            tracks.map((t, i) => {
              const was = priorById.get(t.id);
              return {
                position: i,
                track: t,
                addedBy: was?.added_by_handle ?? existing.owner_handle,
                addedAt: was?.added_at ?? now,
              };
            }),
          ),
        ];
        try {
          await runAll(db, statements);
        } catch {
          // The batch is atomic: nothing was written. Release the claim so the client can retry.
          await db
            .prepare("UPDATE collab_playlists SET updated_at = ? WHERE id = ? AND updated_at = ?")
            .bind(expected, playlistId, nextUpdatedAt)
            .run();
          return jsonResponse(500, { error: "Errore interno." });
        }
      }
      const bundle = await loadBundle(db, playlistId);
      if (!bundle) return jsonResponse(500, { error: "Errore interno." });
      return jsonResponse(
        200,
        serializePlaylist(bundle.playlist, bundle.members, bundle.tracks, { role: "owner" }, true),
      );
    }

    const ownerToken = randomToken();
    const ownerTokenHash = await sha256Hex(ownerToken);
    const inviteCode = randomCode(8);
    const slug = await allocateSlug(db, ownerHandle, title);
    const isPublic = body.public === true ? 1 : 0;

    const createStatements: D1PreparedStatementLike[] = [
      db
        .prepare(
          "INSERT INTO collab_playlists (id, owner_handle, owner_name, title, cover_url, invite_code, owner_token_hash, created_at, updated_at, slug, public) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(playlistId, ownerHandle, ownerName, title, coverUrl, inviteCode, ownerTokenHash, now, now, slug, isPublic),
      db
        .prepare(
          "INSERT INTO collab_members (playlist_id, handle, display_name, role, token_hash, joined_at, revoked_at) VALUES (?, ?, ?, 'owner', ?, ?, NULL)",
        )
        .bind(playlistId, ownerHandle, ownerName, ownerTokenHash, now),
      ...insertTrackStatements(
        db,
        playlistId,
        tracks.map((t, i) => ({ position: i, track: t, addedBy: ownerHandle, addedAt: now })),
      ),
    ];
    try {
      await runAll(db, createStatements);
    } catch {
      // Lost a race on the same id (PRIMARY KEY) or the invite code: nothing was written.
      return jsonResponse(409, { error: "Playlist già pubblicata, riprova." });
    }

    const bundle = await loadBundle(db, playlistId);
    if (!bundle) return jsonResponse(500, { error: "Errore interno." });
    return jsonResponse(
      201,
      serializePlaylist(
        bundle.playlist,
        bundle.members,
        bundle.tracks,
        { role: "owner", auth_token: ownerToken },
        true,
      ),
    );
  }

  if (request.method === "POST" && sub === "/accept") {
    const parsedBody = await readJsonBody<Record<string, unknown>>(request);
    if (!parsedBody.ok) return parsedBody.response;
    const body = parsedBody.value;
    const inviteCode = typeof body.invite_code === "string" ? body.invite_code.trim() : "";
    const handle = typeof body.handle === "string" ? body.handle.trim() : "";
    const displayName = cleanText(typeof body.display_name === "string" ? body.display_name : handle, 80) || handle;
    if (!isValidCode(inviteCode) || !isValidHandle(handle)) {
      return jsonResponse(400, { error: "Codice invito o handle non validi." });
    }

    const playlist = await db
      .prepare("SELECT * FROM collab_playlists WHERE invite_code = ?")
      .bind(inviteCode)
      .first<PlaylistRow>();
    if (!playlist) return jsonResponse(404, { error: "Invito non trovato o revocato." });
    if (playlist.owner_handle.toLowerCase() === handle.toLowerCase()) {
      return jsonResponse(400, { error: "Sei già il proprietario di questa playlist." });
    }

    const existingMember = await db
      .prepare("SELECT * FROM collab_members WHERE playlist_id = ? AND lower(handle) = lower(?)")
      .bind(playlist.id, handle)
      .first<MemberRow>();
    // A handle is claimed once per playlist: an invite holder must not be able to replace the
    // token of an active collaborator, and a revoked collaborator must not slip back in under the
    // same handle with the still-valid code.
    if (existingMember && existingMember.revoked_at === null) {
      return jsonResponse(409, { error: "Questo handle collabora già a questa playlist." });
    }
    if (existingMember) {
      return jsonResponse(403, { error: "Accesso revocato dal proprietario di questa playlist.", code: ACCESS_REVOKED });
    }

    const memberToken = randomToken();
    const memberTokenHash = await sha256Hex(memberToken);
    const now = Date.now();
    // Cap and handle uniqueness are enforced inside the INSERT so concurrent accepts cannot
    // slip past the check above.
    const inserted = await db
      .prepare(
        "INSERT INTO collab_members (playlist_id, handle, display_name, role, token_hash, joined_at, revoked_at) " +
          "SELECT ?, ?, ?, 'collaborator', ?, ?, NULL " +
          "WHERE (SELECT COUNT(*) FROM collab_members WHERE playlist_id = ? AND revoked_at IS NULL) < ? " +
          "AND NOT EXISTS (SELECT 1 FROM collab_members WHERE playlist_id = ? AND lower(handle) = lower(?))",
      )
      .bind(playlist.id, handle, displayName, memberTokenHash, now, playlist.id, MAX_ACTIVE_MEMBERS, playlist.id, handle)
      .run();
    if ((inserted.meta?.changes ?? 0) === 0) {
      const active = await db
        .prepare("SELECT COUNT(*) AS n FROM collab_members WHERE playlist_id = ? AND revoked_at IS NULL")
        .bind(playlist.id)
        .first<{ n: number }>();
      if ((active?.n ?? 0) >= MAX_ACTIVE_MEMBERS) {
        return jsonResponse(409, { error: "Troppi collaboratori", code: "too_many_collaborators" });
      }
      return jsonResponse(409, { error: "Questo handle collabora già a questa playlist." });
    }

    const bundle = await loadBundle(db, playlist.id);
    if (!bundle) return jsonResponse(500, { error: "Errore interno." });
    return jsonResponse(
      200,
      serializePlaylist(bundle.playlist, bundle.members, bundle.tracks, {
        role: "collaborator",
        auth_token: memberToken,
      }),
    );
  }

  const inviteGetMatch = /^\/invites\/([^/]+)$/.exec(sub);
  if (request.method === "GET" && inviteGetMatch) {
    const code = decodeURIComponent(inviteGetMatch[1]).trim();
    if (!isValidCode(code)) return jsonResponse(400, { error: "Codice invito non valido." });
    const playlist = await db
      .prepare("SELECT * FROM collab_playlists WHERE invite_code = ?")
      .bind(code)
      .first<PlaylistRow>();
    if (!playlist) return jsonResponse(404, { error: "Invito non trovato." });
    const bundle = await loadBundle(db, playlist.id);
    if (!bundle) return jsonResponse(404, { error: "Playlist non trovata." });
    return jsonResponse(200, serializePlaylist(bundle.playlist, bundle.members, bundle.tracks));
  }

  const playlistGetMatch = /^\/playlists\/([^/]+)$/.exec(sub);
  if (request.method === "GET" && playlistGetMatch) {
    const id = playlistGetMatch[1].trim().toLowerCase();
    if (!isValidUuid(id)) return jsonResponse(400, { error: "ID playlist non valido." });
    const bundle = await loadBundle(db, id);
    if (!bundle) return jsonResponse(404, { error: "Playlist non trovata." });
    // Anonymous readers get the playlist without the invite code; the owner's token unlocks it.
    const token = bearerToken(request);
    const isOwner =
      token !== null && constantTimeEqualHex(await sha256Hex(token), bundle.playlist.owner_token_hash);
    return jsonResponse(200, serializePlaylist(bundle.playlist, bundle.members, bundle.tracks, undefined, isOwner));
  }

  // The same playlist the public link shows, found by the readable part of that link. Anonymous
  // readers never get the invite code; the owner's token unlocks it.
  const slugGetMatch = /^\/by-slug\/([^/]+)\/([^/]+)$/.exec(sub);
  if (request.method === "GET" && slugGetMatch) {
    const handle = decodeURIComponent(slugGetMatch[1]).trim();
    const ref = decodeURIComponent(slugGetMatch[2]).trim().toLowerCase();
    if (!isValidHandle(handle) || !isValidSlug(ref)) {
      return jsonResponse(400, { error: "Link playlist non valido." });
    }
    const row = await findPlaylistBySlug(db, handle, ref);
    const bundle = row ? await loadBundle(db, row.id) : null;
    if (!bundle) return jsonResponse(404, { error: "Playlist non trovata." });
    const token = bearerToken(request);
    const isOwner =
      token !== null && constantTimeEqualHex(await sha256Hex(token), bundle.playlist.owner_token_hash);
    return jsonResponse(200, serializePlaylist(bundle.playlist, bundle.members, bundle.tracks, undefined, isOwner));
  }

  const tracksPostMatch = /^\/playlists\/([^/]+)\/tracks$/.exec(sub);
  if (request.method === "POST" && tracksPostMatch) {
    const playlistId = tracksPostMatch[1].trim().toLowerCase();
    if (!isValidUuid(playlistId)) return jsonResponse(400, { error: "ID playlist non valido." });
    const auth = await authorizeMember(db, playlistId, bearerToken(request));
    if ("error" in auth) return jsonResponse(auth.status, { error: auth.error, code: auth.code });

    const parsedBody = await readJsonBody<Record<string, unknown>>(request);
    if (!parsedBody.ok) return parsedBody.response;
    const track = sanitizeTrack(parsedBody.value.track ?? parsedBody.value);
    if (!track) return jsonResponse(400, { error: "Brano non valido." });

    const existingTracks = await db
      .prepare("SELECT * FROM collab_tracks WHERE playlist_id = ? ORDER BY position ASC, id ASC")
      .bind(playlistId)
      .all<TrackRow>();
    const already = existingTracks.results.some((t) => t.track_id === track.id);
    if (!already) {
      if (existingTracks.results.length >= MAX_TRACKS) {
        return jsonResponse(400, { error: "La playlist ha raggiunto il limite massimo di brani." });
      }
      const nextPos = existingTracks.results.reduce((max, t) => Math.max(max, t.position), -1) + 1;
      const now = Date.now();
      const addedAt = Math.max(now, auth.playlist.updated_at + 1);
      await runAll(db, [
        ...insertTrackStatements(db, playlistId, [
          { position: nextPos, track, addedBy: auth.handle, addedAt },
        ]),
        db
          .prepare("UPDATE collab_playlists SET updated_at = MAX(?, updated_at + 1) WHERE id = ?")
          .bind(now, playlistId),
      ]);
    }

    const bundle = await loadBundle(db, playlistId);
    if (!bundle) return jsonResponse(500, { error: "Errore interno." });
    return jsonResponse(200, serializePlaylist(bundle.playlist, bundle.members, bundle.tracks));
  }

  const trackDeleteMatch = /^\/playlists\/([^/]+)\/tracks\/([^/]+)$/.exec(sub);
  if (request.method === "DELETE" && trackDeleteMatch) {
    const playlistId = trackDeleteMatch[1].trim().toLowerCase();
    const trackId = trackDeleteMatch[2].trim().toLowerCase();
    if (!isValidUuid(playlistId) || !isValidUuid(trackId)) {
      return jsonResponse(400, { error: "ID non valido." });
    }
    const auth = await authorizeMember(db, playlistId, bearerToken(request));
    if ("error" in auth) return jsonResponse(auth.status, { error: auth.error, code: auth.code });

    const now = Date.now();
    const deleted = await db
      .prepare("DELETE FROM collab_tracks WHERE playlist_id = ? AND track_id = ?")
      .bind(playlistId, trackId)
      .run();
    if ((deleted.meta?.changes ?? 0) > 0) {
      await db
        .prepare("UPDATE collab_playlists SET updated_at = MAX(?, updated_at + 1) WHERE id = ?")
        .bind(now, playlistId)
        .run();
    }

    const bundle = await loadBundle(db, playlistId);
    if (!bundle) return jsonResponse(500, { error: "Errore interno." });
    return jsonResponse(200, serializePlaylist(bundle.playlist, bundle.members, bundle.tracks));
  }

  const revokeDeleteMatch = /^\/playlists\/([^/]+)\/collaborators\/([^/]+)$/.exec(sub);
  const revokePostMatch = /^\/playlists\/([^/]+)\/revoke$/.exec(sub);
  if (
    (request.method === "DELETE" && revokeDeleteMatch) ||
    (request.method === "POST" && revokePostMatch)
  ) {
    const playlistId = (revokeDeleteMatch?.[1] ?? revokePostMatch?.[1] ?? "").trim().toLowerCase();
    if (!isValidUuid(playlistId)) return jsonResponse(400, { error: "ID playlist non valido." });
    const auth = await authorizeMember(db, playlistId, bearerToken(request));
    if ("error" in auth) return jsonResponse(auth.status, { error: auth.error, code: auth.code });
    if (!auth.isOwner) {
      return jsonResponse(403, { error: "Solo il proprietario può revocare un collaboratore." });
    }

    let handle = "";
    if (revokeDeleteMatch) {
      handle = decodeURIComponent(revokeDeleteMatch[2]).trim();
    } else {
      const parsedBody = await readJsonBody<Record<string, unknown>>(request);
      if (!parsedBody.ok) return parsedBody.response;
      handle = typeof parsedBody.value.handle === "string" ? parsedBody.value.handle.trim() : "";
    }
    if (!isValidHandle(handle)) return jsonResponse(400, { error: "Handle non valido." });
    if (handle.toLowerCase() === auth.playlist.owner_handle.toLowerCase()) {
      return jsonResponse(400, { error: "Non puoi revocare il proprietario." });
    }

    // Revoke and rotate the invite code in one batch: whoever was revoked still knows the old
    // code and must not be able to rejoin under another handle. The rotation only happens if a
    // member was actually revoked by this very request (revoked_at = now).
    const now = Date.now();
    const newCode = randomCode(8);
    const [revoked] = await runAll(db, [
      db
        .prepare(
          "UPDATE collab_members SET revoked_at = ?, token_hash = '' WHERE playlist_id = ? AND lower(handle) = lower(?) AND role = 'collaborator' AND revoked_at IS NULL",
        )
        .bind(now, playlistId, handle),
      db
        .prepare(
          "UPDATE collab_playlists SET invite_code = ? WHERE id = ? AND EXISTS (SELECT 1 FROM collab_members WHERE playlist_id = ? AND lower(handle) = lower(?) AND role = 'collaborator' AND revoked_at = ?)",
        )
        .bind(newCode, playlistId, playlistId, handle, now),
    ]);
    if ((revoked?.meta?.changes ?? 0) === 0) {
      return jsonResponse(404, { error: "Collaboratore non trovato." });
    }

    const bundle = await loadBundle(db, playlistId);
    if (!bundle) return jsonResponse(500, { error: "Errore interno." });
    // The owner gets the new code both inside `playlist.invite_code` and at the top level.
    return jsonResponse(
      200,
      serializePlaylist(bundle.playlist, bundle.members, bundle.tracks, { invite_code: bundle.playlist.invite_code }, true),
    );
  }

  const inviteRotateMatch = /^\/playlists\/([^/]+)\/invite$/.exec(sub);
  if (request.method === "POST" && inviteRotateMatch) {
    const playlistId = inviteRotateMatch[1].trim().toLowerCase();
    if (!isValidUuid(playlistId)) return jsonResponse(400, { error: "ID playlist non valido." });
    const auth = await authorizeMember(db, playlistId, bearerToken(request));
    if ("error" in auth) return jsonResponse(auth.status, { error: auth.error, code: auth.code });
    if (!auth.isOwner) {
      return jsonResponse(403, { error: "Solo il proprietario può rigenerare il codice invito." });
    }
    // Not a content change: updated_at (the republish precondition) stays as it is.
    const inviteCode = randomCode(8);
    await db
      .prepare("UPDATE collab_playlists SET invite_code = ? WHERE id = ?")
      .bind(inviteCode, playlistId)
      .run();
    return jsonResponse(200, { invite_code: inviteCode });
  }

  return jsonResponse(404, { error: "Endpoint non trovato." });
}

export async function handleRequest(request: Request, env: Env): Promise<Response> {
  const url = new URL(request.url);
  const path = url.pathname;
  const downloadUrl = sanitizeHttpsUrl(env.DOWNLOAD_URL) ?? DEFAULT_DOWNLOAD_URL;

  if (path.startsWith("/api/v1/collab/")) {
    return handleCollabApi(request, url, env);
  }

  const visibilityMatch = /^\/p\/([^/]+)\/([^/]+)\/?$/.exec(path);
  if (request.method === "PATCH" && visibilityMatch) {
    return handlePlaylistVisibility(
      request,
      decodeURIComponent(visibilityMatch[1]),
      decodeURIComponent(visibilityMatch[2]),
      env,
    );
  }

  if (request.method !== "GET" && request.method !== "HEAD") {
    return htmlResponse(
      405,
      renderPage({
        pageTitle: "Metodo non consentito — Psytify",
        ogTitle: "Psytify",
        ogDescription: "Metodo HTTP non consentito.",
        ogType: "website",
        ogUrl: url.toString(),
        kicker: "405",
        heading: "Metodo non consentito",
        downloadUrl,
      }),
    );
  }

  if (path === "/" || path === "") {
    return htmlResponse(
      200,
      renderPage({
        pageTitle: "Psytify — Condivisione & Playlist Collaborative",
        ogTitle: "Psytify",
        ogDescription: "Ascolta insieme, condividi brani e collabora alle playlist su Psytify.",
        ogType: "website",
        ogUrl: url.toString(),
        kicker: "Psytify Share",
        heading: "Ascolta insieme su Psytify",
        subtitle: "Apri link di ascolto, sessioni Jam, playlist condivise e inviti collaborativi.",
        downloadUrl,
      }),
    );
  }

  if (path === "/.well-known/assetlinks.json") {
    return assetLinksResponse(env);
  }

  if (path === "/listen") {
    return handleListenPage(url, downloadUrl);
  }

  if (path === "/jam" || path.startsWith("/jam/")) {
    const pathCode = path.startsWith("/jam/") ? decodeURIComponent(path.slice(5)).split("/")[0] : "";
    const code = (url.searchParams.get("code") ?? url.searchParams.get("jam") ?? pathCode).trim();
    if (!isValidCode(code)) {
      return htmlResponse(
        400,
        renderPage({
          pageTitle: "Codice Jam non valido — Psytify",
          ogTitle: "Psytify Jam",
          ogDescription: "Codice Jam non valido.",
          ogType: "website",
          ogUrl: url.toString(),
          kicker: "Errore",
          heading: "Codice Jam non valido",
          subtitle: "Controlla il codice della sessione e riprova.",
          downloadUrl,
        }),
      );
    }
    return renderJamPage(code, url.toString(), downloadUrl);
  }

  const profileMatch = /^\/p\/([^/]+)\/?$/.exec(path);
  if (profileMatch) {
    const handle = decodeURIComponent(profileMatch[1]);
    const wantsJson =
      url.searchParams.get("format") === "json" || (request.headers.get("Accept") ?? "").includes("application/json");
    return wantsJson ? handleProfileJson(handle, env) : handleProfilePage(handle, url.toString(), env, downloadUrl);
  }

  const playlistMatch = /^\/p\/([^/]+)\/([^/]+)\/?$/.exec(path);
  if (playlistMatch) {
    return handlePlaylistPage(
      decodeURIComponent(playlistMatch[1]),
      decodeURIComponent(playlistMatch[2]),
      url.toString(),
      env,
      downloadUrl,
    );
  }

  const collabMatch = /^\/collab\/([^/]+)\/?$/.exec(path);
  if (collabMatch) {
    return handleCollabPage(decodeURIComponent(collabMatch[1]), url.toString(), env, downloadUrl);
  }

  return htmlResponse(
    404,
    renderPage({
      pageTitle: "Pagina non trovata — Psytify",
      ogTitle: "Psytify",
      ogDescription: "Contenuto non trovato.",
      ogType: "website",
      ogUrl: url.toString(),
      kicker: "404",
      heading: "Link non trovato",
      subtitle: "Questo indirizzo di condivisione non esiste.",
      downloadUrl,
    }),
  );
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    try {
      return await handleRequest(request, env);
    } catch (err) {
      // Malformed percent-encoding in a path, a D1 outage, ...: never leak internals.
      if (err instanceof URIError) return jsonResponse(400, { error: "Indirizzo non valido." });
      return jsonResponse(500, { error: "Errore interno." });
    }
  },
};
