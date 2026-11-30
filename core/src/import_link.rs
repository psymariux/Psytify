//! Recognises a pasted playlist link of a streaming service, for the frontends: the search field
//! offers «Importa questa playlist» and the import dialog checks the text before sending it. The server
//! (`POST /v1/import/playlist`) decides for good; this only looks at the host and the shape.

use reqwest::Url;

/// Services whose playlists the import reads, as the frontends list them.
pub const SUPPORTED: &str = "Spotify, YouTube, YouTube Music, Deezer e SoundCloud";

/// What a text is, as a playlist link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistLink {
    /// A playlist of a supported service, by name.
    Supported(&'static str),
    /// A link of a streaming service that the import does not read yet, by name.
    Unsupported(&'static str),
    /// Not a playlist link.
    Other,
}

/// Classifies `text` (with or without `https://`, or a `spotify:playlist:` URI). Pure.
pub fn playlist_link(text: &str) -> PlaylistLink {
    let text = text.trim();
    if text.is_empty() || text.len() > 2048 || text.contains(char::is_whitespace) {
        return PlaylistLink::Other;
    }
    if let Some(rest) = text.strip_prefix("spotify:") {
        let parts: Vec<&str> = rest.split(':').collect();
        return match parts.as_slice() {
            ["playlist", _] | ["user", _, "playlist", _] => PlaylistLink::Supported("Spotify"),
            _ => PlaylistLink::Other,
        };
    }
    let with_scheme = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
    let Ok(url) = Url::parse(&with_scheme) else { return PlaylistLink::Other };
    if !matches!(url.scheme(), "https" | "http") {
        return PlaylistLink::Other;
    }
    let full = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let host = full.strip_prefix("www.").or_else(|| full.strip_prefix("m.")).unwrap_or(&full);
    let path = url.path();
    let has_list = url.query_pairs().any(|(key, value)| key == "list" && !value.is_empty());
    match host {
        "open.spotify.com" | "play.spotify.com" if path.contains("/playlist/") => {
            PlaylistLink::Supported("Spotify")
        }
        "spotify.link" if path.len() > 1 => PlaylistLink::Supported("Spotify"),
        "music.youtube.com" if has_list => PlaylistLink::Supported("YouTube Music"),
        "youtube.com" | "youtu.be" if has_list => PlaylistLink::Supported("YouTube"),
        "deezer.com" if path.contains("/playlist/") => PlaylistLink::Supported("Deezer"),
        "link.deezer.com" if path.len() > 1 => PlaylistLink::Supported("Deezer"),
        "soundcloud.com" if path.contains("/sets/") => PlaylistLink::Supported("SoundCloud"),
        "on.soundcloud.com" if path.len() > 1 => PlaylistLink::Supported("SoundCloud"),
        "music.apple.com" | "itunes.apple.com" => PlaylistLink::Unsupported("Apple Music"),
        "tidal.com" | "listen.tidal.com" => PlaylistLink::Unsupported("Tidal"),
        _ if host.starts_with("music.amazon.") => PlaylistLink::Unsupported("Amazon Music"),
        _ => PlaylistLink::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_links_of_the_supported_services_are_recognised() {
        for (text, service) in [
            ("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1", "Spotify"),
            ("open.spotify.com/intl-it/playlist/37i9dQZF1DXcBWIGoYBM5M", "Spotify"),
            ("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M", "Spotify"),
            ("https://spotify.link/AbC123", "Spotify"),
            ("https://music.youtube.com/playlist?list=PLlqZM4covn1EbvC_6cuERQ59QaMbPkUyE", "YouTube Music"),
            ("https://www.youtube.com/watch?v=oWfGOVWrueo&list=PLlqZM4covn1EbvC", "YouTube"),
            ("https://www.deezer.com/it/playlist/908622995", "Deezer"),
            ("https://link.deezer.com/s/30dkV6RNTyNxlIw6a2lim", "Deezer"),
            ("https://soundcloud.com/forss/sets/soulhack", "SoundCloud"),
        ] {
            assert_eq!(playlist_link(text), PlaylistLink::Supported(service), "{text}");
        }
    }

    #[test]
    fn other_texts_are_not_playlists() {
        assert_eq!(
            playlist_link("https://music.apple.com/it/playlist/x/pl.u-1"),
            PlaylistLink::Unsupported("Apple Music")
        );
        assert_eq!(playlist_link("https://tidal.com/browse/playlist/1"), PlaylistLink::Unsupported("Tidal"));
        for text in [
            "linkin park",
            "numb linkin park",
            "https://open.spotify.com/track/1o9mAOmNm3wT2NdyGV1Ard",
            "https://www.youtube.com/watch?v=oWfGOVWrueo",
            "https://example.org/playlist/1",
            "",
        ] {
            assert_eq!(playlist_link(text), PlaylistLink::Other, "{text}");
        }
    }
}
