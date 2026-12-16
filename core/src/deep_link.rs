//! Parsing and formatting of `psytify://` and `https://<share_host>/...` deep links.
//!
//! Supported links:
//! - `psytify://listen?track=<uuid>&t=<start_epoch_ms>` (or `at=<pos_ms>`)
//! - `psytify://jam?code=<code>` and `psytify://jam/<code>` and `psytify://listen?jam=<code>`
//! - `psytify://playlist/<handle>/<uuid>`
//! - `psytify://collab/<invite_code>`
//! - Matching `https://` links from the share Worker (`/listen`, `/jam`, `/p/<handle>/<id>`, `/collab/<code>`).

use std::time::Duration;

use uuid::Uuid;

/// Target seek position encoded in a `psytify://listen` Discord Listen-Along link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeepLinkSeek {
    /// Elapsed position since track start (`at=<pos_ms>`).
    PositionMs(u64),
    /// Wall-clock UTC epoch when playback started (`t=<start_epoch_ms>`).
    StartedAtEpochMs(u64),
}

/// Parsed deep link from Discord Rich Presence, system URL handler, or share pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeepLink {
    Listen { track_id: Uuid, seek: DeepLinkSeek },
    Jam { code: String },
    Playlist { handle: String, id: Uuid },
    Collab { invite_code: String },
}

impl DeepLink {
    /// Formats this deep link back into a canonical `psytify://` URI.
    pub fn to_uri(&self) -> String {
        match self {
            Self::Listen { track_id, seek: DeepLinkSeek::PositionMs(ms) } => {
                format!("psytify://listen?track={track_id}&at={ms}")
            }
            Self::Listen { track_id, seek: DeepLinkSeek::StartedAtEpochMs(epoch_ms) } => {
                format!("psytify://listen?track={track_id}&t={epoch_ms}")
            }
            Self::Jam { code } => format!("psytify://jam?code={code}"),
            Self::Playlist { handle, id } => format!("psytify://playlist/{handle}/{id}"),
            Self::Collab { invite_code } => format!("psytify://collab/{invite_code}"),
        }
    }
}

/// Resolves a deep link seek into a playback offset clamped to `duration_ms` (when non-zero).
pub fn resolve_deep_seek(seek: DeepLinkSeek, now_epoch_ms: u64, duration_ms: u64) -> Duration {
    let raw_ms = match seek {
        DeepLinkSeek::PositionMs(ms) => ms,
        DeepLinkSeek::StartedAtEpochMs(start_ms) => now_epoch_ms.saturating_sub(start_ms),
    };
    let clamped_ms = if duration_ms > 0 { raw_ms.min(duration_ms) } else { raw_ms };
    Duration::from_millis(clamped_ms)
}

/// Current wall-clock UTC time in milliseconds.
pub fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn valid_handle(raw: &str) -> bool {
    let len = raw.len();
    (2..=40).contains(&len)
        && raw.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn valid_code(raw: &str) -> bool {
    let len = raw.len();
    (4..=32).contains(&len) && raw.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses a `psytify://...` URI or an `https://<share-host>/...` URL into a [`DeepLink`].
pub fn parse_deep_link(raw: &str) -> Option<DeepLink> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("psytify://") {
        let (path, query) = match rest.split_once('?') {
            Some((p, q)) => (p.trim_matches('/'), q),
            None => (rest.trim_matches('/'), ""),
        };
        return parse_path_and_query(path, query, false);
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        let parsed = reqwest::Url::parse(trimmed).ok()?;
        let host = parsed.host_str()?;
        if host.is_empty() {
            return None;
        }
        let path = parsed.path().trim_matches('/');
        let query = parsed.query().unwrap_or("");
        return parse_path_and_query(path, query, true);
    }
    None
}

fn parse_path_and_query(path: &str, query: &str, https_share: bool) -> Option<DeepLink> {
    if let Some(code) = path.strip_prefix("jam/") {
        let code = percent_decode(code.split('/').next().unwrap_or("").trim());
        return valid_code(&code).then_some(DeepLink::Jam { code });
    }
    if path == "jam" {
        for pair in query.split('&').filter(|s| !s.is_empty()) {
            if let Some((key, val)) = pair.split_once('=')
                && matches!(key, "code" | "jam")
            {
                let code = percent_decode(val.trim());
                if valid_code(&code) {
                    return Some(DeepLink::Jam { code });
                }
            }
        }
        return None;
    }
    let playlist_rest = if https_share { path.strip_prefix("p/") } else { path.strip_prefix("playlist/") };
    if let Some(rest) = playlist_rest {
        let mut parts = rest.split('/').filter(|s| !s.is_empty());
        let handle = percent_decode(parts.next()?.trim());
        let id = Uuid::parse_str(parts.next()?.trim()).ok()?;
        if parts.next().is_some() || !valid_handle(&handle) {
            return None;
        }
        return Some(DeepLink::Playlist { handle, id });
    }
    if let Some(code) = path.strip_prefix("collab/") {
        let code = percent_decode(code.split('/').next().unwrap_or("").trim());
        return valid_code(&code).then_some(DeepLink::Collab { invite_code: code });
    }
    if path != "listen" && (https_share || !path.is_empty()) {
        return None;
    }
    let mut track_id = None;
    let mut at_ms = None;
    let mut start_epoch_ms = None;
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        let Some((key, val)) = pair.split_once('=') else { continue };
        let val = percent_decode(val.trim());
        match key {
            "jam" => {
                if valid_code(&val) {
                    return Some(DeepLink::Jam { code: val });
                }
            }
            "track" => track_id = Uuid::parse_str(&val).ok(),
            "at" => at_ms = val.parse::<u64>().ok(),
            "t" => start_epoch_ms = val.parse::<u64>().ok(),
            _ => {}
        }
    }
    let track_id = track_id?;
    let seek = match (at_ms, start_epoch_ms) {
        (Some(ms), _) => DeepLinkSeek::PositionMs(ms),
        (None, Some(epoch_ms)) => DeepLinkSeek::StartedAtEpochMs(epoch_ms),
        (None, None) => DeepLinkSeek::PositionMs(0),
    };
    Some(DeepLink::Listen { track_id, seek })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_listen_and_jam_and_playlist_and_collab_links() {
        let id = Uuid::from_u128(42);
        assert_eq!(
            parse_deep_link(&format!("psytify://listen?track={id}&t=1700000000000&title=By%20Myself")),
            Some(DeepLink::Listen { track_id: id, seek: DeepLinkSeek::StartedAtEpochMs(1_700_000_000_000) })
        );
        assert_eq!(
            parse_deep_link(&format!("psytify://listen?track={id}&at=45000")),
            Some(DeepLink::Listen { track_id: id, seek: DeepLinkSeek::PositionMs(45_000) })
        );
        assert_eq!(parse_deep_link("psytify://jam/ABCD12"), Some(DeepLink::Jam { code: "ABCD12".into() }));
        assert_eq!(
            parse_deep_link("psytify://jam?code=K7QXM3"),
            Some(DeepLink::Jam { code: "K7QXM3".into() })
        );
        assert_eq!(
            parse_deep_link("psytify://listen?jam=XYZ999"),
            Some(DeepLink::Jam { code: "XYZ999".into() })
        );
        assert_eq!(
            parse_deep_link(&format!("psytify://playlist/mario/{id}")),
            Some(DeepLink::Playlist { handle: "mario".into(), id })
        );
        assert_eq!(
            parse_deep_link("psytify://collab/INVITE42"),
            Some(DeepLink::Collab { invite_code: "INVITE42".into() })
        );
    }

    #[test]
    fn parses_https_share_urls() {
        let id = Uuid::from_u128(99);
        assert_eq!(
            parse_deep_link(&format!("https://sharemusic.psymariux.dev/listen?track={id}&t=123456")),
            Some(DeepLink::Listen { track_id: id, seek: DeepLinkSeek::StartedAtEpochMs(123_456) })
        );
        assert_eq!(
            parse_deep_link("https://sharemusic.psymariux.dev/jam?code=JAM123"),
            Some(DeepLink::Jam { code: "JAM123".into() })
        );
        assert_eq!(
            parse_deep_link(&format!("https://sharemusic.psymariux.dev/p/mario/{id}")),
            Some(DeepLink::Playlist { handle: "mario".into(), id })
        );
        assert_eq!(
            parse_deep_link("https://sharemusic.psymariux.dev/collab/AB12CD34"),
            Some(DeepLink::Collab { invite_code: "AB12CD34".into() })
        );
    }

    #[test]
    fn rejects_malformed_links_and_round_trips_uris() {
        let id = Uuid::from_u128(7);
        assert_eq!(parse_deep_link("psytify://listen?track=not-a-uuid"), None);
        assert_eq!(parse_deep_link("psytify://playlist/x/not-a-uuid"), None);
        assert_eq!(parse_deep_link("psytify://collab/a"), None);
        assert_eq!(parse_deep_link("https://sharemusic.psymariux.dev/unknown"), None);

        for link in [
            DeepLink::Listen { track_id: id, seek: DeepLinkSeek::StartedAtEpochMs(999) },
            DeepLink::Jam { code: "ABCD12".into() },
            DeepLink::Playlist { handle: "mario".into(), id },
            DeepLink::Collab { invite_code: "COLLAB88".into() },
        ] {
            assert_eq!(parse_deep_link(&link.to_uri()), Some(link));
        }
    }
}
