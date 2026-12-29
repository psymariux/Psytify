//! How a listener signs in to Spotify without their own developer app: the web player's own
//! credentials. The listener pastes the `sp_dc` cookie of a browser session, the web player's TOTP
//! secret and the current GraphQL hashes are read from `open.spotify.com`, and the token endpoint
//! exchanges the cookie and a one-time code for a short-lived access token.
//!
//! The cookie and the access token are never printed nor put in errors. The protocol is the one
//! used by the web player; when Spotify changes its bundle the scrapers fall back to the last
//! stored secret and the static hashes.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::Sha1;
use tokio::task::JoinSet;

use crate::error::AppError;

use super::{error, invalid_cookie, offline, rate_limited};

/// The browser every request presents to Spotify's web endpoints.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
     Chrome/140.0.0.0 Safari/537.36";
/// One ordinary request to Spotify.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Reading the web player's page, bundle or chunks, which are several megabytes.
const SCRAPE_TIMEOUT: Duration = Duration::from_secs(30);
/// A secret read from the bundle is good for a week.
pub(crate) const NUANCE_FRESH_MS: u64 = 7 * 86_400_000;
/// How many chunks of the web player are fetched at the same time.
const SCRIPTS_AT_ONCE: usize = 6;

/// Where Spotify is: injectable, so that the tests talk to a local server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Endpoints {
    /// The web page: token, server time, the web-player bundle.
    pub(crate) open: String,
    /// REST API, for the account and the most played tracks.
    pub(crate) api: String,
    /// GraphQL Pathfinder.
    pub(crate) gql: String,
    /// Fallback for the TOTP secret.
    pub(crate) gist: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            open: "https://open.spotify.com".into(),
            api: "https://api.spotify.com/v1".into(),
            gql: "https://api-partner.spotify.com/pathfinder/v2/query".into(),
            gist: "https://api.github.com/gists/22ed9c6ba463899e933427f7de1f0eef".into(),
        }
    }
}

impl Endpoints {
    fn open_base(&self) -> &str {
        self.open.trim_end_matches('/')
    }
}

pub(crate) fn http(endpoints: &Endpoints) -> Result<reqwest::Client, AppError> {
    let secure = [&endpoints.open, &endpoints.api, &endpoints.gql, &endpoints.gist]
        .iter()
        .all(|endpoint| endpoint.starts_with("https://"));
    reqwest::Client::builder()
        .https_only(secure)
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|_| offline())
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

/// The token Spotify gives the web player. No `Debug`.
#[derive(Deserialize)]
pub(crate) struct Credentials {
    #[serde(rename = "accessToken")]
    pub(crate) access_token: String,
    #[serde(rename = "accessTokenExpirationTimestampMs")]
    pub(crate) expiration_ms: u64,
    #[serde(rename = "isAnonymous", default)]
    pub(crate) is_anonymous: bool,
}

pub(crate) enum TokenError {
    /// Spotify turned the cookie down: the listener has to paste a new one.
    Rejected(AppError),
    Other(AppError),
}

/// The TOTP secret (base32) and its version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TotpNuance {
    pub(crate) v: u32,
    pub(crate) s: String,
}

/// The secret as last read from the bundle, with when it was read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StoredNuance {
    pub(crate) v: u32,
    pub(crate) s: String,
    pub(crate) fetched_at: u64,
}

/// The result of reading the web player's bundle.
pub(crate) struct ScrapedPack {
    pub(crate) hashes: HashMap<String, String>,
    pub(crate) nuance: Option<TotpNuance>,
    /// Every chunk was read: the hashes are complete for this bundle.
    pub(crate) whole: bool,
}

#[derive(Deserialize)]
struct ServerTime {
    #[serde(rename = "serverTime")]
    server_time: u64,
}

// ---------- TOTP and base32 ----------

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn base32_decode(input: &str) -> Option<Vec<u8>> {
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    let mut out = Vec::with_capacity(input.len() * 5 / 8);
    let mut saw_padding = false;
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            saw_padding = true;
            continue;
        }
        if saw_padding {
            return None;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a',
            b'2'..=b'7' => byte - b'2' + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | u32::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for &byte in bytes {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(BASE32_ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(BASE32_ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    while !out.len().is_multiple_of(8) {
        out.push('=');
    }
    out
}

/// RFC 6238: HMAC-SHA1, six digits, thirty-second steps.
pub(crate) fn generate_totp(secret_b32: &str, timestamp_seconds: u64) -> Result<String, AppError> {
    let key = base32_decode(secret_b32).ok_or(AppError::InvalidResponse)?;
    if key.is_empty() {
        return Err(AppError::InvalidResponse);
    }
    let counter = timestamp_seconds / 30;
    let mut mac = Hmac::<Sha1>::new_from_slice(&key).map_err(|_| AppError::InvalidResponse)?;
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    if offset + 4 > digest.len() {
        return Err(AppError::InvalidResponse);
    }
    let binary = (u32::from(digest[offset] & 0x7f) << 24)
        | (u32::from(digest[offset + 1]) << 16)
        | (u32::from(digest[offset + 2]) << 8)
        | u32::from(digest[offset + 3]);
    Ok(format!("{:06}", binary % 1_000_000))
}

/// The escapes a minified JS string literal can carry.
fn js_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('x') => {
                let hex: String = chars.by_ref().take(2).collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// Reads `[{secret:'…',version:N},…]` out of the bundle and derives the key the way the page does:
/// each character XOR `(index % 33 + 9)`, the numbers written out in decimal and concatenated, and
/// the UTF-8 bytes of that text are the HMAC key. Returned base32-encoded, as the gist gives it.
pub(crate) fn extract_totp_nuance(js: &str) -> Option<TotpNuance> {
    let mut best: Option<TotpNuance> = None;
    for pattern in
        [r#"\{secret:'((?:\\.|[^'\\])*)',version:(\d+)\}"#, r#"\{secret:"((?:\\.|[^"\\])*)",version:(\d+)\}"#]
    {
        let Ok(re) = Regex::new(pattern) else { continue };
        for cap in re.captures_iter(js) {
            let Some(version) = cap.get(2).and_then(|m| m.as_str().parse::<u32>().ok()) else { continue };
            if best.as_ref().is_some_and(|current| current.v >= version) {
                continue;
            }
            let raw = js_unescape(cap.get(1).map_or("", |m| m.as_str()));
            // Every character is XORed as a Unicode code point, as JavaScript's `charCodeAt` does.
            let digits: String = raw
                .chars()
                .enumerate()
                .map(|(i, c)| ((c as u32) ^ (i as u32 % 33 + 9)).to_string())
                .collect();
            best = Some(TotpNuance { v: version, s: base32_encode(digits.as_bytes()) });
        }
    }
    best
}

/// Reads a minified dictionary like `{1:"a",2:"b"}` with integer keys and quoted values.
pub(crate) fn parse_js_dict_raw(text: &str) -> Option<HashMap<i32, String>> {
    let content = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut map = HashMap::new();
    let mut current = content;
    while !current.is_empty() {
        let colon = current.find(':')?;
        let key: i32 = current[..colon].parse().ok()?;
        let rest = current[colon + 1..].strip_prefix('"')?;
        let end = rest.find('"')?;
        map.insert(key, rest[..end].to_owned());
        let after = &rest[end + 1..];
        if let Some(more) = after.strip_prefix(',') {
            current = more;
        } else {
            break;
        }
    }
    Some(map)
}

// ---------- Requests to open.spotify.com ----------

async fn fetch_text(http: &reqwest::Client, url: &str, timeout: Duration) -> Result<String, AppError> {
    let response = http.get(url).timeout(timeout).send().await.map_err(|_| offline())?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(error(status, "spotify", "Spotify non risponde. Riprova tra poco."));
    }
    response.text().await.map_err(|_| AppError::InvalidResponse)
}

fn resolve_open(endpoints: &Endpoints, link: &str) -> String {
    if link.starts_with('/') { format!("{}{}", endpoints.open_base(), link) } else { link.to_owned() }
}

pub(crate) async fn fetch_server_time(
    http: &reqwest::Client,
    endpoints: &Endpoints,
) -> Result<u64, AppError> {
    let url = format!("{}/api/server-time", endpoints.open_base());
    let response = http.get(url).send().await.map_err(|_| offline())?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(error(status, "spotify", "Spotify non risponde. Riprova tra poco."));
    }
    let time: ServerTime = response.json().await.map_err(|_| AppError::InvalidResponse)?;
    Ok(time.server_time)
}

/// `GET /api/token`: exchanges the cookie (or asks anonymously when `cookie` is `None`) and a
/// one-time code for the web player's access token.
pub(crate) async fn request_token(
    http: &reqwest::Client,
    endpoints: &Endpoints,
    cookie: Option<&str>,
    totp: &str,
    totp_version: u32,
) -> Result<Credentials, TokenError> {
    let reason = if cookie.is_some() { "transport" } else { "init" };
    let url = format!(
        "{}/api/token?reason={reason}&productType=web-player&totp={totp}&totpServer={totp}&totpVer={totp_version}",
        endpoints.open_base()
    );
    let mut request = http.get(url).header("App-Platform", "WebPlayer");
    if let Some(cookie) = cookie {
        let clean = cookie.trim_start_matches("sp_dc=").trim_end_matches(';');
        request = request.header("Cookie", format!("sp_dc={clean};"));
    }
    let response = request.send().await.map_err(|_| TokenError::Other(offline()))?;
    let status = response.status().as_u16();
    if status == 200 {
        let credentials: Credentials = response.json().await.map_err(|_| {
            if cookie.is_some() {
                TokenError::Rejected(AppError::InvalidResponse)
            } else {
                TokenError::Other(AppError::InvalidResponse)
            }
        })?;
        let bad = credentials.access_token.is_empty()
            || credentials.expiration_ms == 0
            || (cookie.is_some() && credentials.is_anonymous);
        if bad {
            return Err(if cookie.is_some() {
                TokenError::Rejected(invalid_cookie())
            } else {
                TokenError::Other(AppError::InvalidResponse)
            });
        }
        return Ok(credentials);
    }
    match status {
        400..=499 if status != 429 && cookie.is_some() => Err(TokenError::Rejected(invalid_cookie())),
        400..=499 if status != 429 => {
            Err(TokenError::Other(error(status, "spotify", "Spotify ha rifiutato la richiesta.")))
        }
        429 => Err(TokenError::Other(rate_limited())),
        _ => Err(TokenError::Other(error(status, "spotify", "Spotify non risponde. Riprova tra poco."))),
    }
}

// ---------- The web player's bundle ----------

pub(crate) async fn find_web_player_pack(
    http: &reqwest::Client,
    endpoints: &Endpoints,
) -> Result<String, AppError> {
    let html = fetch_text(http, &format!("{}/", endpoints.open_base()), SCRAPE_TIMEOUT).await?;
    let re = Regex::new(r#"src="([^"]+\.js)""#).map_err(|_| AppError::InvalidResponse)?;
    let link = re
        .captures_iter(&html)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_owned()))
        .find(|link| link.contains("web-player/web-player") && link.ends_with(".js"))
        .ok_or(AppError::InvalidResponse)?;
    Ok(resolve_open(endpoints, &link))
}

pub(crate) async fn web_player_nuance(
    http: &reqwest::Client,
    endpoints: &Endpoints,
) -> Result<TotpNuance, AppError> {
    let html = fetch_text(http, &format!("{}/", endpoints.open_base()), SCRAPE_TIMEOUT).await?;
    let re = Regex::new(r#"src="([^"]*web-player/web-player\.[^"]+\.js)""#)
        .map_err(|_| AppError::InvalidResponse)?;
    let link = re
        .captures(&html)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().to_owned())
        .ok_or(AppError::InvalidResponse)?;
    let bundle = fetch_text(http, &resolve_open(endpoints, &link), SCRAPE_TIMEOUT).await?;
    extract_totp_nuance(&bundle).ok_or(AppError::InvalidResponse)
}

pub(crate) async fn gist_nuance(
    http: &reqwest::Client,
    endpoints: &Endpoints,
) -> Result<TotpNuance, AppError> {
    let response = http
        .get(&endpoints.gist)
        .header("Accept", "application/vnd.github.v3+json")
        .send()
        .await
        .map_err(|_| offline())?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(error(status, "spotify", "Spotify non è raggiungibile. Controlla la connessione."));
    }
    let gist: Value = response.json().await.map_err(|_| AppError::InvalidResponse)?;
    let content = gist["files"]["nuances.json"]["content"].as_str().ok_or(AppError::InvalidResponse)?;
    let mut nuances: Vec<TotpNuance> =
        serde_json::from_str(content).map_err(|_| AppError::InvalidResponse)?;
    nuances.sort_by_key(|nuance| std::cmp::Reverse(nuance.v));
    nuances.into_iter().next().ok_or(AppError::InvalidResponse)
}

/// Reading them again takes the whole player: with this core, so a better reading is used once updated.
pub(crate) fn pack_mark(url: &str) -> String {
    format!("{} {url}", env!("CARGO_PKG_VERSION"))
}

/// Scrapes open.spotify.com's web player bundle and its chunks for the current GraphQL operation
/// hashes, and reads the TOTP secret from the main bundle as well.
pub(crate) async fn scrape_pack(http: &reqwest::Client, js_pack_url: &str) -> Result<ScrapedPack, AppError> {
    let cdn_base =
        js_pack_url.rsplit_once('/').map(|(base, _)| base.to_owned()).ok_or(AppError::InvalidResponse)?;
    let js_content = fetch_text(http, js_pack_url, SCRAPE_TIMEOUT).await?;
    let nuance = extract_totp_nuance(&js_content);

    let re_object =
        Regex::new(r#"\{(\d+:"[^"]+"(?:,\d+:"[^"]+")*)}"#).map_err(|_| AppError::InvalidResponse)?;
    let matches: Vec<_> = re_object.find_iter(&js_content).map(|m| m.as_str().to_owned()).collect();
    if matches.len() < 5 {
        return Err(AppError::InvalidResponse);
    }
    let hash_map = parse_js_dict_raw(&matches[3]).ok_or(AppError::InvalidResponse)?;
    let name_map = parse_js_dict_raw(&matches[4]).ok_or(AppError::InvalidResponse)?;
    let chunks: Vec<String> = name_map
        .iter()
        .filter_map(|(key, name)| hash_map.get(key).map(|hash| format!("{cdn_base}/{name}.{hash}.js")))
        .collect();

    let mut raw_hashes = js_content;
    let mut whole = true;
    let mut remaining = chunks.into_iter();
    let mut fetching: JoinSet<Option<String>> = JoinSet::new();
    for url in remaining.by_ref().take(SCRIPTS_AT_ONCE) {
        let http = http.clone();
        fetching.spawn(async move { fetch_text(&http, &url, SCRAPE_TIMEOUT).await.ok() });
    }
    while let Some(done) = fetching.join_next().await {
        match done {
            Ok(Some(text)) => raw_hashes.push_str(&text),
            _ => whole = false,
        }
        if let Some(url) = remaining.next() {
            let http = http.clone();
            fetching.spawn(async move { fetch_text(&http, &url, SCRAPE_TIMEOUT).await.ok() });
        }
    }

    let re_hash = Regex::new(r#""([^"]+)","(query|mutation)","([a-f0-9]{64})""#)
        .map_err(|_| AppError::InvalidResponse)?;
    let mut hashes = HashMap::new();
    for cap in re_hash.captures_iter(&raw_hashes) {
        if let (Some(name), Some(hash)) = (cap.get(1), cap.get(3)) {
            hashes.insert(name.as_str().to_owned(), hash.as_str().to_owned());
        }
    }
    Ok(ScrapedPack { hashes, nuance, whole })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_round_trips_and_reads_padded_or_lowercase_secrets() {
        let text = b"12345678901234567890";
        let encoded = base32_encode(text);
        assert_eq!(encoded.trim_end_matches('='), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(base32_decode(&encoded).unwrap(), text);
        assert_eq!(base32_decode(&encoded.to_ascii_lowercase()).unwrap(), text);
        assert!(base32_decode("not base32!").is_none());
    }

    #[test]
    fn totp_matches_the_rfc_6238_vectors() {
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(generate_totp(secret, 59).unwrap(), "287082");
        assert_eq!(generate_totp(secret, 1_111_111_109).unwrap(), "081804");
        assert_eq!(generate_totp(secret, 1_234_567_890).unwrap(), "005924");
    }

    #[test]
    fn the_totp_secret_is_read_from_the_bundle_like_the_page_reads_it() {
        let js = r#"x=1;ej=[{secret:'Ab9_x"z',version:7},{secret:"old!",version:3}].map(e=>e)"#;
        let nuance = extract_totp_nuance(js).unwrap();
        assert_eq!(nuance.v, 7);
        assert_eq!(nuance.s.trim_end_matches('='), "G4ZDCMBUGUYDQMZRGE3TINBRGE3Q");
        assert!(extract_totp_nuance("no secret here").is_none());
    }

    #[test]
    fn escapes_and_numeric_dictionaries_are_read() {
        assert_eq!(js_unescape(r#"a\nb\tc\x41\u0042\q"#), "a\nb\tcABq");
        let map = parse_js_dict_raw(r#"{7:"album",8:"track"}"#).unwrap();
        assert_eq!(map.get(&7).map(String::as_str), Some("album"));
        assert_eq!(map.get(&8).map(String::as_str), Some("track"));
        assert!(parse_js_dict_raw("not a map").is_none());
    }
}
