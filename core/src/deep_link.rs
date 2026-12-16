//! Parsing and formatting of `psytify://` and `https://<share_host>/...` deep links.
//!
//! Supported links:
//! - `psytify://listen?track=<uuid>&t=<start_epoch_ms>` (or `at=<pos_ms>`)
//! - `psytify://jam?code=<code>` and `psytify://jam/<code>` and `psytify://listen?jam=<code>`
//! - `psytify://playlist/<handle>/<uuid>` and `psytify://playlist/<handle>/<slug>` (the playlist's name)
//! - `psytify://collab/<invite_code>`
//! - Matching `https://` links from the share Worker (`/listen`, `/jam`, `/p/<handle>/<id or slug>`, `/collab/<code>`).

use std::time::Duration;

use uuid::Uuid;

use crate::config;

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
    Listen {
        track_id: Uuid,
        seek: DeepLinkSeek,
    },
    Jam {
        code: String,
    },
    Playlist {
        handle: String,
        id: Uuid,
    },
    /// A playlist named in the link (`/p/<handle>/<slug>`): which one it is only the share site knows
    /// ([`crate::command::CollabCmd::ResolveSlug`]).
    PlaylistSlug {
        handle: String,
        slug: String,
    },
    Collab {
        invite_code: String,
    },
}

impl DeepLink {
    /// The collaborative command a link calls for. A collab invite is only **looked up**: joining needs the
    /// person's own confirmation of the preview, so no link, from any source, can send `AcceptInvite`.
    pub fn collab_command(&self) -> Option<crate::command::CollabCmd> {
        match self {
            Self::Collab { invite_code } => {
                Some(crate::command::CollabCmd::PreviewInvite { code: invite_code.clone() })
            }
            Self::PlaylistSlug { handle, slug } => {
                Some(crate::command::CollabCmd::ResolveSlug { handle: handle.clone(), slug: slug.clone() })
            }
            Self::Listen { .. } | Self::Jam { .. } | Self::Playlist { .. } => None,
        }
    }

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
            Self::PlaylistSlug { handle, slug } => format!("psytify://playlist/{handle}/{slug}"),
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

/// Longest link taken at all: anything longer is not parsed.
pub const MAX_LINK_LEN: usize = 2048;

fn valid_handle(raw: &str) -> bool {
    crate::collab::is_valid_handle(raw)
}

/// Whether `raw` has the shape of an invite or jam code.
pub fn valid_code(raw: &str) -> bool {
    let len = raw.len();
    (4..=32).contains(&len) && raw.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn hex_value(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).and_then(|d| u8::try_from(d).ok())
}

/// `%XX` with two ASCII hex digits is decoded; anything else (`%`, `%4`, `%+1`, `%zz`) stays as typed.
fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) =
                (bytes.get(i + 1).copied().and_then(hex_value), bytes.get(i + 2).copied().and_then(hex_value))
        {
            out.push(hi * 16 + lo);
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

/// Whether `url` is on `base`: same scheme, host and port, and no credentials.
fn same_origin(url: &reqwest::Url, base: &reqwest::Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && url.scheme() == base.scheme()
        && url.host_str().zip(base.host_str()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
        && url.port_or_known_default() == base.port_or_known_default()
}

/// Parses a `psytify://...` URI or an `https://<share-host>/...` URL into a [`DeepLink`], for the
/// default share site (or the `PSYTIFY_SHARE_BASE_URL` override). See [`parse_deep_link_with`].
pub fn parse_deep_link(raw: &str) -> Option<DeepLink> {
    parse_deep_link_with(raw, "")
}

/// Parses a link. A `psytify://` URI always counts. A web link counts only if it is on the share
/// site: the host (and port) of the effective share base (`share_base_url` as configured, see
/// [`config::share_base_url`]) or the default one, over `https` (`http` only when the base itself is a
/// loopback development Worker), without credentials. Anything over [`MAX_LINK_LEN`] is refused unread.
pub fn parse_deep_link_with(raw: &str, share_base_url: &str) -> Option<DeepLink> {
    if raw.len() > MAX_LINK_LEN {
        return None;
    }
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
        let effective = reqwest::Url::parse(&config::share_base_url(share_base_url)).ok()?;
        let default = reqwest::Url::parse(config::DEFAULT_SHARE_BASE_URL).ok()?;
        if !same_origin(&parsed, &effective) && !same_origin(&parsed, &default) {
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
        let reference = percent_decode(parts.next()?.trim());
        if parts.next().is_some() || !valid_handle(&handle) {
            return None;
        }
        if let Ok(id) = Uuid::parse_str(&reference) {
            return Some(DeepLink::Playlist { handle, id });
        }
        // The playlist's name in the link: the Worker only ever gives lowercase slugs.
        let slug = reference.to_ascii_lowercase();
        return crate::collab::is_valid_slug(&slug).then_some(DeepLink::PlaylistSlug { handle, slug });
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
    fn a_link_with_the_playlist_name_is_a_slug_link_that_asks_the_share_site_which_one_it_is() {
        let link = DeepLink::PlaylistSlug { handle: "mario".into(), slug: "notti-d-estate-k7qxm3".into() };
        assert_eq!(
            parse_deep_link("https://sharemusic.psymariux.dev/p/mario/notti-d-estate-k7qxm3"),
            Some(link.clone())
        );
        assert_eq!(
            parse_deep_link("https://sharemusic.psymariux.dev/p/mario/Notti-D-Estate-K7QXM3/"),
            Some(link.clone())
        );
        assert_eq!(parse_deep_link(&link.to_uri()), Some(link.clone()));
        assert_eq!(
            link.collab_command().map(|c| format!("{c:?}")),
            Some(r#"ResolveSlug { handle: "mario", slug: "notti-d-estate-k7qxm3" }"#.to_owned())
        );
        // A profile link is not a playlist.
        assert_eq!(parse_deep_link("https://sharemusic.psymariux.dev/p/mario"), None);
    }

    #[test]
    fn rejects_malformed_links_and_round_trips_uris() {
        let id = Uuid::from_u128(7);
        assert_eq!(parse_deep_link("psytify://listen?track=not-a-uuid"), None);
        assert_eq!(parse_deep_link("psytify://playlist/x/not-a-uuid"), None);
        assert_eq!(parse_deep_link("psytify://playlist/mario/Bad_Slug"), None);
        assert_eq!(parse_deep_link("psytify://playlist/mario/-lead"), None);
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

    #[test]
    fn web_links_must_be_on_the_share_site() {
        let id = Uuid::from_u128(5);
        // Another host, a look-alike, credentials, a different port and plain http are all refused.
        for link in [
            format!("https://evil.example/p/mario/{id}"),
            "https://evil.example/collab/AB12CD34".to_owned(),
            "https://sharemusic.psymariux.dev.evil.example/collab/AB12CD34".to_owned(),
            "https://sharemusic.psymariux.dev@evil.example/collab/AB12CD34".to_owned(),
            "https://user:pw@sharemusic.psymariux.dev/collab/AB12CD34".to_owned(),
            "https://sharemusic.psymariux.dev:8443/collab/AB12CD34".to_owned(),
            "http://sharemusic.psymariux.dev/collab/AB12CD34".to_owned(),
        ] {
            assert_eq!(parse_deep_link(&link), None, "{link}");
        }
        assert_eq!(
            parse_deep_link("https://SHAREMUSIC.psymariux.dev/collab/AB12CD34"),
            Some(DeepLink::Collab { invite_code: "AB12CD34".into() })
        );
        // A custom share site is accepted next to the default one, over its own scheme and port only.
        let custom = "https://share.custom.test";
        assert_eq!(
            parse_deep_link_with("https://share.custom.test/jam?code=ABCD12", custom),
            Some(DeepLink::Jam { code: "ABCD12".into() })
        );
        assert_eq!(parse_deep_link_with("https://share.custom.test/jam?code=ABCD12", ""), None);
        assert_eq!(parse_deep_link_with("http://share.custom.test/jam?code=ABCD12", custom), None);
        assert!(parse_deep_link_with("https://sharemusic.psymariux.dev/jam?code=ABCD12", custom).is_some());
        // Plain http works only when the base itself is a loopback development Worker.
        let dev = "http://127.0.0.1:8787";
        assert_eq!(
            parse_deep_link_with("http://127.0.0.1:8787/collab/AB12CD34", dev),
            Some(DeepLink::Collab { invite_code: "AB12CD34".into() })
        );
        assert_eq!(parse_deep_link_with("http://127.0.0.1:9999/collab/AB12CD34", dev), None);
        assert_eq!(parse_deep_link_with("http://127.0.0.1:8787/collab/AB12CD34", ""), None);
        // A base that is http but not loopback is not a base: the default stays.
        assert_eq!(
            parse_deep_link_with("http://share.custom.test/collab/AB12CD34", "http://share.custom.test"),
            None
        );
    }

    #[test]
    fn deep_link_seek_computes_elapsed_and_clamps_to_duration() {
        assert_eq!(
            resolve_deep_seek(DeepLinkSeek::StartedAtEpochMs(10_000), 25_000, 120_000),
            Duration::from_secs(15)
        );
        assert_eq!(
            resolve_deep_seek(DeepLinkSeek::StartedAtEpochMs(10_000), 500_000, 120_000),
            Duration::from_secs(120)
        );
        assert_eq!(resolve_deep_seek(DeepLinkSeek::PositionMs(30_000), 0, 20_000), Duration::from_secs(20));
    }

    #[test]
    fn long_links_are_not_read() {
        let long = format!("psytify://jam?code=ABCD12&x={}", "a".repeat(MAX_LINK_LEN));
        assert_eq!(parse_deep_link(&long), None);
        let at_limit = format!("psytify://jam?code=ABCD12&x={}", "a".repeat(MAX_LINK_LEN - 30));
        assert!(at_limit.len() <= MAX_LINK_LEN);
        assert!(parse_deep_link(&at_limit).is_some());
    }

    #[test]
    fn percent_decoding_needs_two_hex_digits() {
        assert_eq!(percent_decode("a%41b"), "aAb");
        assert_eq!(percent_decode("%41"), "A");
        assert_eq!(percent_decode("%4"), "%4");
        assert_eq!(percent_decode("%"), "%");
        assert_eq!(percent_decode("%+1"), "%+1".replace('+', " "));
        assert_eq!(percent_decode("%-1%zz"), "%-1%zz");
        assert_eq!(percent_decode("a+b"), "a b");
        // The code of a link cannot be smuggled in through a sign that `from_str_radix` would take.
        assert_eq!(parse_deep_link("psytify://collab/AB%+1CD"), None);
    }

    #[test]
    fn a_link_never_joins_a_collab_playlist_by_itself() {
        use crate::command::CollabCmd;
        let id = Uuid::from_u128(3);
        for raw in [
            "psytify://collab/INVITE42".to_owned(),
            "https://sharemusic.psymariux.dev/collab/INVITE42".to_owned(),
            "psytify://jam?code=ABCD12".to_owned(),
            format!("psytify://playlist/mario/{id}"),
            format!("psytify://listen?track={id}&at=1"),
        ] {
            let link = parse_deep_link(&raw).unwrap();
            let command = link.collab_command();
            assert!(!matches!(command, Some(CollabCmd::AcceptInvite { .. })), "{raw}");
            assert_eq!(command.is_some(), matches!(link, DeepLink::Collab { .. }));
        }
        assert!(matches!(
            parse_deep_link("psytify://collab/INVITE42").unwrap().collab_command(),
            Some(CollabCmd::PreviewInvite { code }) if code == "INVITE42"
        ));
    }

    #[test]
    fn handles_follow_the_workers_rule() {
        let id = Uuid::from_u128(5);
        assert!(parse_deep_link(&format!("psytify://playlist/ab/{id}")).is_some());
        assert!(parse_deep_link(&format!("psytify://playlist/a.b-c_d/{id}")).is_some());
        for bad in ["a", "-ab", "ab-", ".ab", &"a".repeat(41)] {
            assert_eq!(parse_deep_link(&format!("psytify://playlist/{bad}/{id}")), None, "{bad}");
        }
    }
}
