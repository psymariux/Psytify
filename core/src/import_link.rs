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

/// A single YouTube video named by a pasted link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoLink {
    /// The 11-character video id.
    pub id: String,
    /// The link also names a playlist (`list=`, not an automatic mix): the frontends offer to import it too.
    pub playlist: bool,
}

/// Whether `id` has the shape of a YouTube video id.
pub fn is_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// The video of a YouTube / YouTube Music link (`watch?v=`, `youtu.be/`, `shorts/`, `embed/`, `live/`,
/// `music.youtube.com/watch`), with or without `https://`. A playlist-only link is not a video. Pure.
pub fn video_link(text: &str) -> Option<VideoLink> {
    let text = text.trim();
    if text.is_empty() || text.len() > 2048 || text.contains(char::is_whitespace) {
        return None;
    }
    let with_scheme = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
    let url = Url::parse(&with_scheme).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let full = url.host_str()?.to_ascii_lowercase();
    let host = full.strip_prefix("www.").or_else(|| full.strip_prefix("m.")).unwrap_or(&full);
    let mut segments = url.path_segments()?;
    let first = segments.next().unwrap_or_default();
    let candidate = match host {
        "youtu.be" => first.to_owned(),
        "youtube.com" | "music.youtube.com" | "youtube-nocookie.com" => match first {
            "watch" => url.query_pairs().find(|(key, _)| key == "v").map(|(_, v)| v.into_owned())?,
            "shorts" | "embed" | "live" | "v" => segments.next().unwrap_or_default().to_owned(),
            _ => return None,
        },
        _ => return None,
    };
    if !is_video_id(&candidate) {
        return None;
    }
    let playlist =
        url.query_pairs().any(|(key, value)| key == "list" && !value.is_empty() && !value.starts_with("RD"));
    Some(VideoLink { id: candidate, playlist })
}

/// Strips surrounding wrapper brackets/quotes and trailing sentence punctuation from a whitespace
/// token so embedded URLs inside pasted text are cleanly extracted.
fn clean_embedded_token(token: &str) -> &str {
    token
        .trim_start_matches(['(', '<', '[', '{', '"', '\''])
        .trim_end_matches([')', '>', ']', '}', '"', '\'', ',', ';', '.', '!', '?'])
}

/// Finds a supported playlist link anywhere inside `text` (for example pasted with surrounding words,
/// parentheses, or trailing punctuation) and returns `(url, service_name)`. Pure.
pub fn extract_playlist_link(text: &str) -> Option<(String, &'static str)> {
    let trimmed = text.trim();
    if let PlaylistLink::Supported(service) = playlist_link(trimmed) {
        return Some((trimmed.to_owned(), service));
    }
    for raw in trimmed.split_whitespace() {
        let candidate = clean_embedded_token(raw);
        if candidate.len() < 8 {
            continue;
        }
        if let PlaylistLink::Supported(service) = playlist_link(candidate) {
            return Some((candidate.to_owned(), service));
        }
    }
    None
}

/// Finds a YouTube / YouTube Music video link anywhere inside `text` (for example shared with a
/// title or surrounding words) and returns `(url, VideoLink)`. Pure.
pub fn extract_video_link(text: &str) -> Option<(String, VideoLink)> {
    let trimmed = text.trim();
    if let Some(link) = video_link(trimmed) {
        return Some((trimmed.to_owned(), link));
    }
    for raw in trimmed.split_whitespace() {
        let candidate = clean_embedded_token(raw);
        if candidate.len() < 8 {
            continue;
        }
        if let Some(link) = video_link(candidate) {
            return Some((candidate.to_owned(), link));
        }
    }
    None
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

    #[test]
    fn video_links_in_every_form_give_the_id() {
        for text in [
            "https://www.youtube.com/watch?v=oWfGOVWrueo",
            "youtube.com/watch?feature=share&v=oWfGOVWrueo&t=10",
            "https://m.youtube.com/watch?v=oWfGOVWrueo",
            "https://music.youtube.com/watch?v=oWfGOVWrueo&si=abc",
            "https://youtu.be/oWfGOVWrueo?si=abc",
            "https://www.youtube.com/shorts/oWfGOVWrueo",
            "https://www.youtube.com/embed/oWfGOVWrueo",
            "https://www.youtube.com/live/oWfGOVWrueo?feature=share",
            "  https://youtu.be/oWfGOVWrueo  ",
        ] {
            let link = video_link(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((link.id.as_str(), link.playlist), ("oWfGOVWrueo", false), "{text}");
        }
    }

    #[test]
    fn a_watch_link_with_a_list_is_a_video_and_a_playlist() {
        let link = video_link("https://www.youtube.com/watch?v=oWfGOVWrueo&list=PLlqZM4covn1EbvC").unwrap();
        assert!(link.playlist);
        assert_eq!(video_link("https://youtu.be/oWfGOVWrueo?list=PLabc").map(|l| l.playlist), Some(true));
        // An automatic mix is not a playlist to import.
        assert_eq!(
            video_link("https://youtu.be/oWfGOVWrueo?list=RDoWfGOVWrueo").map(|l| l.playlist),
            Some(false)
        );
    }

    #[test]
    fn not_a_video_link() {
        for text in [
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=oWfGOVWrueo!!",
            "https://www.youtube.com/watch",
            "https://music.youtube.com/playlist?list=PLlqZM4covn1EbvC",
            "https://www.youtube.com/@canale",
            "https://youtu.be/",
            "https://example.org/watch?v=oWfGOVWrueo",
            "ftp://youtu.be/oWfGOVWrueo",
            "oWfGOVWrueo",
            "numb linkin park",
            "",
        ] {
            assert_eq!(video_link(text), None, "{text}");
        }
    }

    #[test]
    fn embedded_spotify_and_youtube_links_are_detected_anywhere_in_text() {
        assert_eq!(
            extract_playlist_link(
                "la mia playlist (https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1)!"
            ),
            Some(("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1".to_owned(), "Spotify"))
        );
        assert_eq!(
            extract_playlist_link(
                "ascolta music.youtube.com/playlist?list=PLlqZM4covn1EbvC_6cuERQ59QaMbPkUyE,"
            ),
            Some((
                "music.youtube.com/playlist?list=PLlqZM4covn1EbvC_6cuERQ59QaMbPkUyE".to_owned(),
                "YouTube Music"
            ))
        );
        assert_eq!(
            extract_playlist_link("ciao https://youtube.com/playlist?list=PLlqZM4covn1EbvC"),
            Some(("https://youtube.com/playlist?list=PLlqZM4covn1EbvC".to_owned(), "YouTube"))
        );
        assert_eq!(extract_playlist_link("ciao linkin park"), None);

        let (url, link) =
            extract_video_link("Guarda questo video: https://youtu.be/oWfGOVWrueo?si=abc.").unwrap();
        assert_eq!(url, "https://youtu.be/oWfGOVWrueo?si=abc");
        assert_eq!(link.id, "oWfGOVWrueo");

        let (url, link) =
            extract_video_link("Brano live <https://music.youtube.com/watch?v=oWfGOVWrueo&list=PLabc>")
                .unwrap();
        assert_eq!(url, "https://music.youtube.com/watch?v=oWfGOVWrueo&list=PLabc");
        assert!(link.playlist);

        assert_eq!(extract_video_link("youtube senza link"), None);
    }
}
