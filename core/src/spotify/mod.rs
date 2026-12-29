//! The listener's own Spotify library as a source, through the web player's own session and
//! GraphQL Pathfinder (the mechanism of [Rustify](https://github.com/PabloSoage/Rustify)): the
//! listener pastes the `sp_dc` cookie of a browser session, Psytify reads the web player's TOTP
//! secret and GraphQL hashes, and asks Spotify for the library and its sets. The audio never comes
//! from Spotify: each track is matched to the backend's catalogue ([`matching`]) and played from
//! there.
//!
//! [`auth`] is the web-player sign-in (token, TOTP, hashes, scrapers), [`api`] the account once
//! signed in (`spotify.json`, tokens, what is read). The reducer side is `state::spotify`; reading a
//! set and importing a track go through the external sources (`state::external`), like any other
//! playlist.

pub(crate) mod api;
pub(crate) mod auth;
pub mod login;
pub mod matching;

use crate::api::{SourceKind, SourcePlaylist};
use crate::error::AppError;

pub(crate) use api::{Client, FileLock};
pub(crate) use auth::Endpoints;

/// The set of the liked songs, as the `id` of a [`SourcePlaylist`].
pub const LIKED: &str = "liked";
/// The set of the most played tracks. The others are `playlist/<id>` and `album/<id>`.
pub const TOP: &str = "top";

/// The account the listener connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyAccount {
    pub id: String,
    pub name: String,
}

/// What the listener has on Spotify. The most played tracks have no count: see [`top_sheet`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpotifyLibrary {
    /// How many liked songs.
    pub liked: usize,
    pub playlists: Vec<SpotifySet>,
    pub albums: Vec<SpotifySet>,
}

/// A playlist or saved album of the listener's library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifySet {
    /// What `ExternalCmd::OpenPlaylist` takes.
    pub sheet: SourcePlaylist,
    pub count: Option<usize>,
    /// Whether Psytify can read its tracks (library playlists are read through Pathfinder, so true).
    pub open: bool,
}

/// The sheet of the liked songs.
pub fn liked_sheet() -> SourcePlaylist {
    own_sheet(LIKED, "Brani che ti piacciono")
}

/// The sheet of the most played tracks.
pub fn top_sheet() -> SourcePlaylist {
    own_sheet(TOP, "I più ascoltati")
}

fn own_sheet(id: &str, title: &str) -> SourcePlaylist {
    SourcePlaylist {
        source: SourceKind::Spotify,
        id: id.to_owned(),
        title: title.to_owned(),
        owner: "Spotify".to_owned(),
        cover_url: None,
        kind: "playlist".to_owned(),
        released_on: None,
    }
}

/// The `sp_dc` cookie, cleaned of the surrounding whitespace, the `sp_dc=` prefix and the trailing
/// semicolon, if it can be one: printable ASCII without spaces or separators, 8 to 1024 characters.
pub fn clean_cookie(text: &str) -> Option<String> {
    let mut value = text.trim();
    if let Some(rest) = value.strip_prefix("sp_dc=") {
        value = rest.trim();
    }
    let value = value.strip_suffix(';').unwrap_or(value).trim();
    if !(8..=1024).contains(&value.len()) {
        return None;
    }
    if !value.bytes().all(|b| (0x21..=0x7e).contains(&b) && b != b';') {
        return None;
    }
    Some(value.to_owned())
}

/// A failure of Spotify, with the words to show.
pub(crate) fn error(status: u16, code: &str, message: &str) -> AppError {
    AppError::Api { status, code: code.to_owned(), message: message.to_owned() }
}

/// Spotify no longer accepts the saved session: the listener has to connect again.
pub(crate) fn signed_out() -> AppError {
    error(401, "spotify_signed_out", "L'accesso a Spotify è scaduto: collega di nuovo l'account.")
}

pub(crate) fn not_connected() -> AppError {
    error(401, "spotify_off", "Collega il tuo account Spotify.")
}

/// Spotify cannot be reached: not the backend's words ([`AppError::Network`]).
pub(crate) fn offline() -> AppError {
    error(503, "spotify_offline", "Spotify non è raggiungibile. Controlla la connessione.")
}

/// The pasted cookie is not one, or Spotify has turned it down.
pub(crate) fn invalid_cookie() -> AppError {
    error(
        401,
        "spotify_invalid_cookie",
        "La cookie sp_dc non è valida: copiala dal browser dopo aver effettuato l'accesso a Spotify.",
    )
}

pub(crate) fn rate_limited() -> AppError {
    error(429, "spotify_rate_limited", "Troppe richieste a Spotify. Riprova tra poco.")
}

/// A fake Spotify for the tests: it answers by route and keeps the requests.
#[cfg(test)]
pub(crate) mod fake {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::Endpoints;

    pub(crate) struct Spotify {
        pub(crate) endpoints: Endpoints,
        seen: Arc<Mutex<Vec<String>>>,
    }

    impl Spotify {
        /// The requests received, head and body, in arrival order.
        pub(crate) fn requests(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }

        /// The first line of each request, without the protocol.
        pub(crate) fn lines(&self) -> Vec<String> {
            self.requests()
                .iter()
                .filter_map(|request| request.lines().next())
                .map(|line| line.trim_end_matches(" HTTP/1.1").to_owned())
                .collect()
        }
    }

    pub(crate) fn reply(status: u16, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
             connection: close\r\n{headers}\r\n{body}",
            body.len()
        )
    }

    pub(crate) fn ok(body: &str) -> String {
        reply(200, "", body)
    }

    /// The head of a request and its body.
    pub(crate) fn head(request: &str) -> &str {
        request.split("\r\n\r\n").next().unwrap_or(request)
    }

    /// The request target, query included.
    pub(crate) fn target(request: &str) -> &str {
        head(request).lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("")
    }

    /// The request path, without the query.
    pub(crate) fn path(request: &str) -> &str {
        target(request).split('?').next().unwrap_or("")
    }

    pub(crate) fn body(request: &str) -> &str {
        request.split_once("\r\n\r\n").map_or("", |(_, body)| body)
    }

    /// A fake server answering through `handler`; one connection at a time per request, so
    /// concurrent requests from the client are all served.
    pub(crate) async fn start_handler<F>(handler: F) -> Spotify
    where
        F: Fn(&str) -> String + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { return };
                let kept = Arc::clone(&kept);
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let n = socket.read(&mut chunk).await.unwrap_or(0);
                        request.extend_from_slice(&chunk[..n]);
                        let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
                            if n == 0 {
                                break;
                            }
                            continue;
                        };
                        let head = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                        let wanted = head
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: ")?.trim().parse().ok())
                            .unwrap_or(0usize);
                        if n == 0 || request.len() >= end + 4 + wanted {
                            break;
                        }
                    }
                    let request = String::from_utf8_lossy(&request).into_owned();
                    kept.lock().unwrap().push(request.clone());
                    let response = handler(&request);
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        let endpoints = Endpoints {
            open: base.clone(),
            api: format!("{base}/v1"),
            gql: format!("{base}/gql"),
            gist: format!("{base}/gist"),
        };
        Spotify { endpoints, seen }
    }

    /// Answers the scripted replies in order.
    pub(crate) async fn start(replies: Vec<String>) -> Spotify {
        let queue = Arc::new(Mutex::new(VecDeque::from(replies)));
        start_handler(move |_| {
            queue.lock().unwrap().pop_front().unwrap_or_else(|| reply(500, "", r#"{"error":"script"}"#))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cookie_is_cleaned_and_checked_before_use() {
        assert_eq!(
            clean_cookie("  sp_dc=AQtest-cookie_1234567890; \n").as_deref(),
            Some("AQtest-cookie_1234567890")
        );
        assert!(clean_cookie("short").is_none());
        assert_eq!(clean_cookie("abcdefgh").as_deref(), Some("abcdefgh"));
        assert!(clean_cookie("").is_none());
        assert!(clean_cookie("a b c d e f g h").is_none());
        assert!(clean_cookie("abcdefgh;other=1").is_none());
        assert!(clean_cookie("abcdefg\u{7f}").is_none());
        assert!(clean_cookie(&"a".repeat(1025)).is_none());
    }
}
