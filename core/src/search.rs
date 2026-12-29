//! Search query normalization, `"Artist - Title"` splitting, typo-tolerant local matching over
//! library/liked/recent/playlists, and shared "Top Result" ranking across Artist / Track / Album.
//!
//! Pure and UI-agnostic so desktop (`desktop/src/app/search_page.rs`) and mobile (`mobile/src/pages/search.rs`)
//! share one exact set of rules without duplicating logic.

mod answers;

use std::collections::HashSet;

use uuid::Uuid;

pub use answers::{Answers, Best, FoundAlbum, FoundArtist, Official, Song};

use crate::api::{AlbumSummary, ArtistSummary, MetaArtist, SourceItem, SourcePlaylist, Track};
use crate::config::{FollowedArtist, Playlist, SavedAlbum};
use crate::state::library::LibraryView;

/// Maximum candidates inspected per category when ranking «Risultato migliore».
const MAX_RANK_CANDIDATES: usize = 16;
/// Maximum local tracks returned by [`local_search`].
const MAX_LOCAL_TRACKS: usize = 12;
/// Maximum local playlists returned by [`local_search`].
const MAX_LOCAL_PLAYLISTS: usize = 6;

/// Splits `"Artist - Title"` (or en-dash / em-dash with spaces) into `(artist, title)`.
/// Hyphenated terms without surrounding whitespace (such as `"Hip-Hop"`, `"Lo-Fi"`, `"J-Pop"`, `"Jay-Z"`)
/// are deliberately NOT split. Pure.
pub fn split_artist_title(query: &str) -> Option<(String, String)> {
    let trimmed = query.trim();
    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = trimmed.split_once(sep) {
            let artist = left.trim();
            let title = right.trim();
            if !normalize_text(artist).is_empty() && !normalize_text(title).is_empty() {
                return Some((artist.to_owned(), title.to_owned()));
            }
        }
    }
    None
}

/// Folds Latin accents/diacritics to ASCII equivalents and strips combining diacritical marks,
/// lowercasing the result. Pure.
pub fn fold_diacritics(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_combining_mark(ch) {
            continue;
        }
        match ch {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā'
            | 'ă' | 'ą' => out.push('a'),
            'Æ' | 'æ' => out.push_str("ae"),
            'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' | 'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'Ď' | 'Đ' | 'ď' | 'đ' => out.push('d'),
            'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' | 'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė'
            | 'ę' | 'ě' => out.push('e'),
            'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' | 'ĝ' | 'ğ' | 'ġ' | 'ģ' => out.push('g'),
            'Ĥ' | 'Ħ' | 'ĥ' | 'ħ' => out.push('h'),
            'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ'
            | 'į' | 'ı' => out.push('i'),
            'Ĵ' | 'ĵ' => out.push('j'),
            'Ķ' | 'ķ' => out.push('k'),
            'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' | 'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => out.push('l'),
            'Ñ' | 'Ń' | 'Ņ' | 'Ň' | 'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō'
            | 'ŏ' | 'ő' => out.push('o'),
            'Œ' | 'œ' => out.push_str("oe"),
            'Ŕ' | 'Ŗ' | 'Ř' | 'ŕ' | 'ŗ' | 'ř' => out.push('r'),
            'Ś' | 'Ŝ' | 'Ş' | 'Š' | 'ś' | 'ŝ' | 'ş' | 'š' => out.push('s'),
            'ß' => out.push_str("ss"),
            'Ţ' | 'Ť' | 'Ŧ' | 'ţ' | 'ť' | 'ŧ' => out.push('t'),
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū'
            | 'ŭ' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'Ŵ' | 'ŵ' => out.push('w'),
            'Ý' | 'Ÿ' | 'Ŷ' | 'ý' | 'ÿ' | 'ŷ' => out.push('y'),
            'Ź' | 'Ż' | 'Ž' | 'ź' | 'ż' | 'ž' => out.push('z'),
            other => {
                for lower in other.to_lowercase() {
                    out.push(lower);
                }
            }
        }
    }
    out
}

fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

/// Removes `(feat. ...)`, `[ft. ...]`, `(featuring ...)`, and trailing ` feat. ...` / ` ft. ...`
/// guest-artist clauses without touching unrelated words. Pure.
pub fn strip_feat(text: &str) -> String {
    let mut current = strip_bracketed_feat(text);
    let lower = current.to_ascii_lowercase();
    for marker in [" feat. ", " feat ", " ft. ", " ft ", " featuring "] {
        if let Some(idx) = lower.find(marker) {
            let after = &current[idx + marker.len()..];
            if !after.trim().is_empty() {
                current.truncate(idx);
                break;
            }
        }
    }
    current.trim().to_owned()
}

fn strip_bracketed_feat(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let next = rest.find(['(', '[']);
        let Some(open_idx) = next else {
            out.push_str(rest);
            break;
        };
        let open_ch = rest[open_idx..].chars().next();
        let close_ch = match open_ch {
            Some('(') => ')',
            Some('[') => ']',
            _ => {
                out.push_str(rest);
                break;
            }
        };
        out.push_str(&rest[..open_idx]);
        let after_open = &rest[open_idx + 1..];
        if let Some(close_rel) = after_open.find(close_ch) {
            let inside = after_open[..close_rel].trim();
            if is_feat_clause(inside) {
                rest = &after_open[close_rel + 1..];
                continue;
            }
            out.push(open_ch.unwrap_or('('));
            out.push_str(&after_open[..close_rel + 1]);
            rest = &after_open[close_rel + 1..];
        } else {
            out.push_str(&rest[open_idx..]);
            break;
        }
    }
    out
}

fn is_feat_clause(inside: &str) -> bool {
    let lower = inside.to_ascii_lowercase();
    lower.starts_with("feat.")
        || lower.starts_with("feat ")
        || lower.starts_with("ft.")
        || lower.starts_with("ft ")
        || lower.starts_with("featuring ")
}

/// Normalizes text for matching: strips `feat.`/`ft.`, folds diacritics, lowercases, replaces
/// punctuation with spaces, and collapses extra whitespace. Pure.
pub fn normalize_text(text: &str) -> String {
    let stripped = strip_feat(text);
    let folded = fold_diacritics(&stripped);
    let mut out = String::with_capacity(folded.len());
    let mut prev_space = true;
    for ch in folded.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Normalizes a query before sending it to the backend / external search APIs:
/// collapses extra whitespace, strips `feat.`/`ft.` clauses, and turns `"Artist - Title"`
/// into `"Artist Title"` while preserving original characters/script for remote matching. Pure.
pub fn normalize_for_backend(query: &str) -> String {
    let collapsed = if let Some((artist, title)) = split_artist_title(query) {
        format!("{} {}", strip_feat(&artist), strip_feat(&title))
    } else {
        strip_feat(query)
    };
    let mut out = String::with_capacity(collapsed.len());
    for word in collapsed.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() { query.split_whitespace().collect::<Vec<_>>().join(" ") } else { out }
}

/// Optimal string alignment (restricted Damerau-Levenshtein) edit distance over Unicode scalar values.
/// Treats adjacent transpositions (e.g. `"lantenre"` -> `"lanterne"`) as cost 1. Pure.
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let cols = n + 1;
    let mut d = vec![0usize; (m + 1) * cols];
    for i in 0..=m {
        d[i * cols] = i;
    }
    for (j, slot) in d.iter_mut().enumerate().take(n + 1) {
        *slot = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let del = d[(i - 1) * cols + j] + 1;
            let ins = d[i * cols + (j - 1)] + 1;
            let sub = d[(i - 1) * cols + (j - 1)] + cost;
            let mut best = del.min(ins).min(sub);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[(i - 2) * cols + (j - 2)] + 1);
            }
            d[i * cols + j] = best;
        }
    }
    d[m * cols + n]
}

/// Scores a single normalized query token against a normalized candidate token, returning `None`
/// if they do not match within allowed edit distance. Pure.
fn score_token(query_tok: &str, cand_tok: &str) -> Option<u32> {
    if query_tok.is_empty() || cand_tok.is_empty() {
        return None;
    }
    if query_tok == cand_tok {
        return Some(100);
    }
    let q_len = query_tok.chars().count();
    let c_len = cand_tok.chars().count();
    if q_len >= 2 && cand_tok.starts_with(query_tok) {
        return Some(85);
    }
    if q_len >= 3 && cand_tok.contains(query_tok) {
        return Some(70);
    }
    // A short word is a different word after one slip ("rock" and "lock", "pop" and "top"): the
    // typo tolerance starts at five characters.
    let max_edits = match q_len {
        0..=4 => 0,
        5 => 1,
        _ => 2,
    };
    if max_edits == 0 || q_len.abs_diff(c_len) > max_edits {
        return None;
    }
    let dist = damerau_levenshtein(query_tok, cand_tok);
    if dist <= max_edits {
        Some(match dist {
            1 => 58,
            _ => 42,
        })
    } else {
        None
    }
}

/// Scores how well `candidate` matches `query` (0 = no match, up to 1000 = exact normalized match).
/// Supports diacritic folding, `feat.` stripping, punctuation normalization, multi-token matching,
/// and typo-tolerant fuzzy token distance. Pure.
pub fn text_match_score(query: &str, candidate: &str) -> u32 {
    match_normalized(&normalize_text(query), candidate)
}

/// [`text_match_score`] for a query that is already [`normalize_text`]ed: a search scores many
/// candidates against one query, which is normalised once.
fn match_normalized(q_norm: &str, candidate: &str) -> u32 {
    text_match_score_norm(q_norm, &normalize_text(candidate))
}

/// A search query prepared once for scoring many candidates.
struct Prepared {
    /// [`normalize_text`] of the query.
    norm: String,
    /// The `"Artist - Title"` halves, each normalised.
    split: Option<(String, String)>,
}

impl Prepared {
    fn new(query: &str) -> Self {
        let split = split_artist_title(query)
            .map(|(artist, title)| (normalize_text(&artist), normalize_text(&title)));
        Self { norm: normalize_text(query), split }
    }

    fn score(&self, candidate: &str) -> u32 {
        match_normalized(&self.norm, candidate)
    }
}

fn text_match_score_norm(q_norm: &str, c_norm: &str) -> u32 {
    if q_norm.is_empty() || c_norm.is_empty() {
        return 0;
    }
    if c_norm == q_norm {
        return 1000;
    }
    if c_norm.starts_with(q_norm) {
        return 820;
    }
    if q_norm.chars().count() >= 2 && c_norm.contains(q_norm) {
        return 660;
    }
    // Space-collapsed check (e.g. "lofibeats" vs "lo fi beats").
    let q_compact: String = q_norm.chars().filter(|c| !c.is_whitespace()).collect();
    let c_compact: String = c_norm.chars().filter(|c| !c.is_whitespace()).collect();
    if q_compact == c_compact {
        return 920;
    }
    if q_compact.chars().count() >= 4 && c_compact.contains(&q_compact) {
        return 640;
    }

    let q_tokens: Vec<&str> = q_norm.split_whitespace().collect();
    let c_tokens: Vec<&str> = c_norm.split_whitespace().collect();
    if q_tokens.is_empty() || c_tokens.is_empty() {
        return 0;
    }

    let mut total = 0u32;
    let mut min_token = u32::MAX;
    for q_tok in &q_tokens {
        let best = c_tokens.iter().filter_map(|c_tok| score_token(q_tok, c_tok)).max();
        match best {
            Some(s) => {
                total += s;
                min_token = min_token.min(s);
            }
            None => return 0,
        }
    }
    let avg = total / u32::try_from(q_tokens.len()).unwrap_or(1);
    // Scale token score (42..=100) into 220..=620 so exact/prefix phrase matches stay higher.
    200 + (avg * 3 + min_token)
}

/// Converts a raw [`text_match_score`] into a coarse ranking tier so ties across item kinds
/// follow editorial priority while stronger matches always win.
fn match_tier(score: u32) -> u8 {
    match score {
        900..=u32::MAX => 5, // Exact normalized
        750..=899 => 4,      // Prefix
        520..=749 => 3,      // All tokens exact/prefix or multi-char substring
        360..=519 => 2,      // Mixed exact + 1-typo fuzzy
        1..=359 => 1,        // Fuzzy edit-distance match
        0 => 0,
    }
}

/// Where a locally matched track was found in the listener's library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LocalSource {
    Liked,
    Recent,
    Playlist,
    Library,
}

impl LocalSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Liked => "Brani che ti piacciono",
            Self::Recent => "Ascoltato di recente",
            Self::Playlist => "Nelle tue playlist",
            Self::Library => "Nella libreria",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LocalTrack {
    pub track: Track,
    pub source: LocalSource,
    pub score: u32,
}

#[derive(Clone, Debug)]
pub struct LocalPlaylist {
    pub playlist: Playlist,
    pub score: u32,
}

#[derive(Clone, Debug, Default)]
pub struct LocalSearchResults {
    pub tracks: Vec<LocalTrack>,
    pub playlists: Vec<LocalPlaylist>,
    pub albums: Vec<SavedAlbum>,
    pub artists: Vec<FollowedArtist>,
}

impl LocalSearchResults {
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
            && self.playlists.is_empty()
            && self.albums.is_empty()
            && self.artists.is_empty()
    }
}

fn score_track_fields(query: &Prepared, track: &Track) -> u32 {
    if let Some((q_artist, q_title)) = &query.split {
        let a_score = match_normalized(q_artist, &track.artist.name);
        let t_score = match_normalized(q_title, &track.title);
        if a_score > 0 && t_score > 0 {
            return (t_score * 3 + a_score * 2) / 5 + 120;
        }
    }
    let title = query.score(&track.title);
    let artist = query.score(&track.artist.name);
    let album = track.album.as_ref().map_or(0, |a| query.score(&a.title));
    let combined = query.score(&format!("{} {}", track.artist.name, track.title));
    title.max(artist.saturating_sub(40)).max(album.saturating_sub(60)).max(combined)
}

/// Runs typo-tolerant local fuzzy matching across liked songs, recent listens, local playlists,
/// saved albums, followed artists, and optional loaded library tracks. Pure.
pub fn local_search(query: &str, library: &LibraryView, extra_tracks: &[Track]) -> LocalSearchResults {
    let query = Prepared::new(query);
    if query.norm.is_empty() {
        return LocalSearchResults::default();
    }

    // Collect tracks in priority order so personal collections keep precedence on equal scores.
    let mut candidates: Vec<(Track, LocalSource, u32)> = Vec::new();
    for track in library.liked.iter() {
        let score = score_track_fields(&query, track);
        if score > 0 {
            candidates.push((track.clone(), LocalSource::Liked, score));
        }
    }
    for track in library.recent.iter() {
        let score = score_track_fields(&query, track);
        if score > 0 {
            candidates.push((track.clone(), LocalSource::Recent, score));
        }
    }
    for playlist in library.playlists.iter() {
        for track in &playlist.tracks {
            let score = score_track_fields(&query, track);
            if score > 0 {
                candidates.push((track.clone(), LocalSource::Playlist, score));
            }
        }
    }
    for track in extra_tracks {
        let score = score_track_fields(&query, track);
        if score > 0 {
            candidates.push((track.clone(), LocalSource::Library, score));
        }
    }

    // Deduplicate by track ID, keeping best score (and higher-priority source on tie).
    candidates.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    let mut seen_ids: HashSet<Uuid> = HashSet::new();
    let mut tracks: Vec<LocalTrack> = Vec::new();
    for (track, source, score) in candidates {
        if seen_ids.insert(track.id) {
            tracks.push(LocalTrack { track, source, score });
            if tracks.len() >= MAX_LOCAL_TRACKS {
                break;
            }
        }
    }

    let mut playlists: Vec<LocalPlaylist> = library
        .playlists
        .iter()
        .filter_map(|playlist| {
            let name_score = query.score(&playlist.name);
            let track_score =
                playlist.tracks.iter().map(|t| score_track_fields(&query, t)).max().unwrap_or(0);
            let best = name_score.max(track_score.saturating_sub(150));
            (best > 0).then(|| LocalPlaylist { playlist: playlist.clone(), score: best })
        })
        .collect();
    playlists.sort_by_key(|p| std::cmp::Reverse(p.score));
    playlists.truncate(MAX_LOCAL_PLAYLISTS);

    let mut albums: Vec<(u32, SavedAlbum)> = library
        .saved_albums
        .iter()
        .filter_map(|album| {
            let score = if let Some((q_artist, q_title)) = &query.split {
                let a = match_normalized(q_artist, &album.artist.name);
                let t = match_normalized(q_title, &album.title);
                if a > 0 && t > 0 { (t * 3 + a * 2) / 5 } else { 0 }
            } else {
                query.score(&album.title).max(query.score(&album.artist.name).saturating_sub(50))
            };
            (score > 0).then(|| (score, album.clone()))
        })
        .collect();
    albums.sort_by_key(|a| std::cmp::Reverse(a.0));
    let albums = albums.into_iter().map(|(_, a)| a).collect();

    let mut artists: Vec<(u32, FollowedArtist)> = library
        .followed
        .iter()
        .filter_map(|artist| {
            let score = query.score(&artist.name);
            (score > 0).then(|| (score, artist.clone()))
        })
        .collect();
    artists.sort_by_key(|a| std::cmp::Reverse(a.0));
    let artists = artists.into_iter().map(|(_, a)| a).collect();

    LocalSearchResults { tracks, playlists, albums, artists }
}

/// Which item in `Kind::All` is featured as «Risultato migliore».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BestMatch {
    OfficialArtist(usize),
    ServerArtist(usize),
    Track(usize),
    Source(usize),
    ServerAlbum(usize),
    OfficialAlbum(usize),
    OfficialPlaylist(usize),
}

/// Candidate slices evaluated for «Risultato migliore».
pub struct BestCandidates<'a> {
    pub official_artists: &'a [MetaArtist],
    pub server_artists: &'a [ArtistSummary],
    pub tracks: &'a [Track],
    pub sources: &'a [SourceItem],
    pub official_albums: &'a [&'a SourcePlaylist],
    pub server_albums: &'a [AlbumSummary],
    pub official_playlists: &'a [&'a SourcePlaylist],
}

/// Picks the best single result for «Risultato migliore» across all candidates (not just the first
/// element of each slice), using query normalization, `"Artist - Title"` splitting, and fuzzy matching.
/// Pure.
pub fn pick_best_match(query: &str, candidates: &BestCandidates<'_>) -> Option<BestMatch> {
    let query = Prepared::new(query);
    let q_norm = query.norm.as_str();
    // (tier, kind_priority, sub_score, reverse_index)
    let mut best: Option<((u8, u8, u32, usize), BestMatch)> = None;
    let mut consider = |score: u32, priority: u8, ix: usize, candidate: BestMatch| {
        let tier = match_tier(score);
        let key = (tier, priority, score, usize::MAX - ix);
        if best.is_none_or(|(current, _)| key > current) {
            best = Some((key, candidate));
        }
    };

    let split_mode = query.split.is_some();

    for (ix, artist) in candidates.official_artists.iter().take(MAX_RANK_CANDIDATES).enumerate() {
        let rich = u8::from(artist.fans > 0 || artist.image_url.is_some());
        let prio = if split_mode { 55 + rich } else { 70 + rich };
        let score = if q_norm.is_empty() { 0 } else { query.score(&artist.name) };
        consider(score, prio, ix, BestMatch::OfficialArtist(ix));
    }

    for (ix, artist) in candidates.server_artists.iter().take(MAX_RANK_CANDIDATES).enumerate() {
        let prio = if split_mode { 54 } else { 69 };
        let score = if q_norm.is_empty() { 0 } else { query.score(&artist.name) };
        consider(score, prio, ix, BestMatch::ServerArtist(ix));
    }

    for (ix, track) in candidates.tracks.iter().take(MAX_RANK_CANDIDATES).enumerate() {
        let prio = if split_mode { 85 } else { 62 };
        let score = if q_norm.is_empty() { 0 } else { score_pair(&query, &track.artist.name, &track.title) };
        consider(score, prio, ix, BestMatch::Track(ix));
    }

    for (ix, source) in candidates.sources.iter().take(MAX_RANK_CANDIDATES).enumerate() {
        let prio = if split_mode { 83 } else { 60 };
        let score = if q_norm.is_empty() { 0 } else { score_pair(&query, &source.artist, &source.title) };
        consider(score, prio, ix, BestMatch::Source(ix));
    }

    for (ix, album) in candidates.server_albums.iter().take(MAX_RANK_CANDIDATES).enumerate() {
        let prio = if split_mode { 72 } else { 52 };
        let score = if q_norm.is_empty() { 0 } else { score_pair(&query, &album.artist.name, &album.title) };
        consider(score, prio, ix, BestMatch::ServerAlbum(ix));
    }

    for (ix, album) in candidates.official_albums.iter().take(MAX_RANK_CANDIDATES).enumerate() {
        let prio = if split_mode { 70 } else { 50 };
        let score = if q_norm.is_empty() { 0 } else { score_pair(&query, &album.owner, &album.title) };
        consider(score, prio, ix, BestMatch::OfficialAlbum(ix));
    }

    for (ix, playlist) in candidates.official_playlists.iter().take(MAX_RANK_CANDIDATES).enumerate() {
        let prio = 40;
        let score = if q_norm.is_empty() { 0 } else { query.score(&playlist.title) };
        consider(score, prio, ix, BestMatch::OfficialPlaylist(ix));
    }

    best.map(|(_, item)| item)
}

fn score_pair(query: &Prepared, artist: &str, title: &str) -> u32 {
    if let Some((q_artist, q_title)) = &query.split {
        let a_score = match_normalized(q_artist, artist);
        let t_score = match_normalized(q_title, title);
        if a_score > 0 && t_score > 0 {
            // Exact artist + exact title gives full 1000 tier.
            if a_score >= 900 && t_score >= 900 {
                return 1000;
            }
            return (t_score * 3 + a_score * 2) / 5;
        }
        return t_score.min(600);
    }
    let title_score = query.score(title);
    let combined = query.score(&format!("{artist} {title}"));
    // Keep pure title exact match above combined-only matches, while allowing "Artist Title" queries
    // to surface the right track cleanly.
    title_score.max(combined.min(860))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::SourceKind;
    use crate::api::models::fixtures;
    use crate::api::models::{AlbumRef, ArtistRef};
    use crate::shared::Shared;

    fn meta_artist(id: u64, name: &str, fans: u64) -> MetaArtist {
        MetaArtist { id, name: name.into(), image_url: Some("https://img/a.jpg".into()), fans }
    }

    fn source_item(id: &str, title: &str, artist: &str) -> SourceItem {
        SourceItem {
            source: SourceKind::Deezer,
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            duration_ms: Some(180_000),
            cover_url: None,
        }
    }

    #[test]
    fn query_normalization_folds_accents_strips_feat_and_punctuation() {
        assert_eq!(fold_diacritics("Måneskin — Caffè & Tè"), "maneskin — caffe & te");
        assert_eq!(fold_diacritics("Café\u{0301} Beyonce\u{0301}"), "cafe beyonce");
        assert_eq!(strip_feat("Halo (feat. Jay-Z)"), "Halo");
        assert_eq!(strip_feat("Titolo [ft. Ospite]"), "Titolo");
        assert_eq!(strip_feat("Brano feat. Artista Due"), "Brano");
        assert_eq!(strip_feat("Left Behind"), "Left Behind");
        assert_eq!(normalize_text("  Beyoncé — Halo! (feat. Jay-Z) "), "beyonce halo");
        assert_eq!(normalize_text("Ocha   e   caffè..."), "ocha e caffe");
        assert_eq!(normalize_for_backend("  Linkin Park - Numb (feat. Jay-Z)  "), "Linkin Park Numb");
    }

    #[test]
    fn artist_title_splitting_requires_spaced_dash_and_ignores_hyphenated_names() {
        assert_eq!(
            split_artist_title("Linkin Park - Numb"),
            Some(("Linkin Park".to_owned(), "Numb".to_owned()))
        );
        assert_eq!(
            split_artist_title("Daft Punk — Get Lucky"),
            Some(("Daft Punk".to_owned(), "Get Lucky".to_owned()))
        );
        assert_eq!(
            split_artist_title("Marea Kuroi – Luci sull'acqua"),
            Some(("Marea Kuroi".to_owned(), "Luci sull'acqua".to_owned()))
        );
        assert_eq!(split_artist_title("Hip-Hop"), None);
        assert_eq!(split_artist_title("Lo-Fi"), None);
        assert_eq!(split_artist_title("J-Pop"), None);
        assert_eq!(split_artist_title("Jay-Z"), None);
        assert_eq!(split_artist_title("  - Numb"), None);
    }

    #[test]
    fn damerau_levenshtein_handles_transpositions_and_typos() {
        assert_eq!(damerau_levenshtein("lanterne", "lanterne"), 0);
        assert_eq!(damerau_levenshtein("lantenre", "lanterne"), 1);
        assert_eq!(damerau_levenshtein("marea", "marra"), 1);
        assert_eq!(damerau_levenshtein("naviglio", "naviglo"), 1);
        assert!(text_match_score("lantenre", "Piccole Lanterne") > 0);
        assert!(text_match_score("cafffe", "Ocha e caffè") > 0);
        assert_eq!(text_match_score("xy", "Piccole Lanterne"), 0);
    }

    #[test]
    fn a_short_word_is_not_a_typo_of_another_short_word() {
        assert_eq!(text_match_score("rock", "Lock"), 0);
        assert_eq!(text_match_score("pop", "Top"), 0);
        assert_eq!(text_match_score("jazz", "Jaws"), 0);
        // From five characters one slip is forgiven.
        assert!(text_match_score("lanterne", "Lanterna") > 0);
        assert!(text_match_score("mares", "Marea") > 0);
        // The prefix and substring matches of short words stay.
        assert!(text_match_score("roc", "Rock") > 0);
        assert!(text_match_score("ock", "Rock") > 0);
    }

    /// `score_pair` as it was when every call normalised the query again.
    fn reference_pair(query: &str, split: Option<&(String, String)>, artist: &str, title: &str) -> u32 {
        if let Some((q_artist, q_title)) = split {
            let a_score = text_match_score(q_artist, artist);
            let t_score = text_match_score(q_title, title);
            if a_score > 0 && t_score > 0 {
                if a_score >= 900 && t_score >= 900 {
                    return 1000;
                }
                return (t_score * 3 + a_score * 2) / 5;
            }
            return t_score.min(600);
        }
        let title_score = text_match_score(query, title);
        let combined = text_match_score(query, &format!("{artist} {title}"));
        title_score.max(combined.min(860))
    }

    #[test]
    fn a_prepared_query_scores_like_the_text_it_came_from() {
        let mut track = fixtures::track(5);
        track.title = "Ocha e caffè (feat. Ospite)".into();
        track.artist.name = "Marea Kuroi".into();
        for text in ["caffe", "Marea Kuroi - Ocha e caffe", "mareq kuroi", "  OCHA!  ", "zzz"] {
            let prepared = Prepared::new(text);
            assert_eq!(prepared.norm, normalize_text(text));
            assert_eq!(prepared.score(&track.title), text_match_score(text, &track.title), "{text}");
            assert_eq!(
                score_pair(&prepared, &track.artist.name, &track.title),
                {
                    let split = split_artist_title(text);
                    reference_pair(text, split.as_ref(), &track.artist.name, &track.title)
                },
                "{text}"
            );
        }
    }

    #[test]
    fn local_search_finds_fuzzy_matches_across_liked_recent_playlists_and_library() {
        let mut liked_t = fixtures::track(1);
        liked_t.title = "Ocha e caffè".into();
        liked_t.artist.name = "Marea Kuroi".into();

        let mut recent_t = fixtures::track(2);
        recent_t.title = "Tram di mezzanotte".into();
        recent_t.artist.name = "Marea Kuroi".into();

        let mut playlist_t = fixtures::track(3);
        playlist_t.title = "Lanterna uno (feat. Ospite)".into();
        playlist_t.artist.name = "Aoi Ferrante".into();

        let mut lib_t = fixtures::track(4);
        lib_t.title = "Tramonto a Shinjuku".into();
        lib_t.artist.name = "Orchestra Shiro".into();
        lib_t.album = Some(AlbumRef { id: Uuid::from_u128(90), title: "Shinjuku".into() });

        let library = LibraryView {
            liked: Shared::from(vec![liked_t.clone()]),
            recent: Shared::from(vec![recent_t.clone()]),
            playlists: Shared::from(vec![Playlist {
                id: Uuid::from_u128(10),
                name: "Sera ai Navigli".into(),
                tracks: vec![playlist_t.clone()],
                pending: Vec::new(),
                public: false,
                cover: None,
            }]),
            saved_albums: Shared::from(vec![SavedAlbum {
                id: Uuid::from_u128(20),
                title: "Yoru no Naviglio".into(),
                artist: ArtistRef::new(Uuid::from_u128(21), "Marea Kuroi"),
                cover_url: None,
            }]),
            followed: Shared::from(vec![FollowedArtist {
                id: Uuid::from_u128(21),
                name: "Marea Kuroi".into(),
                cover_url: None,
            }]),
            ..LibraryView::default()
        };

        // Diacritics folding on liked track
        let res = local_search("caffe", &library, &[lib_t.clone()]);
        assert_eq!(res.tracks.first().map(|t| t.track.id), Some(liked_t.id));
        assert_eq!(res.tracks.first().map(|t| t.source), Some(LocalSource::Liked));

        // Transposition typo on recent track
        let res = local_search("mezzanote", &library, &[lib_t.clone()]);
        assert!(res.tracks.iter().any(|t| t.track.id == recent_t.id));

        // Typo + feat stripping on playlist track
        let res = local_search("lantenra", &library, &[lib_t.clone()]);
        assert!(res.tracks.iter().any(|t| t.track.id == playlist_t.id));

        // Fuzzy playlist name match
        let res = local_search("navigl", &library, &[lib_t.clone()]);
        assert_eq!(res.playlists.first().map(|p| p.playlist.name.as_str()), Some("Sera ai Navigli"));
        assert!(!res.albums.is_empty());

        // Typo on library track
        let res = local_search("shinjku", &library, &[lib_t.clone()]);
        assert!(res.tracks.iter().any(|t| t.track.id == lib_t.id));

        // Artist - Title splitting locally
        let res = local_search("Marea Kuroi - Ocha e caffe", &library, &[lib_t]);
        assert_eq!(res.tracks.first().map(|t| t.track.id), Some(liked_t.id));
    }

    #[test]
    fn pick_best_match_ranks_exact_normalized_and_artist_title_across_all_candidates() {
        let artists =
            vec![meta_artist(1, "Linkin Park Tribute", 100), meta_artist(2, "Linkin Park", 500_000)];
        let mut t0 = fixtures::track(1);
        t0.title = "Numb Remix".into();
        t0.artist.name = "Other".into();
        let mut t1 = fixtures::track(2);
        t1.title = "Numb (feat. Jay-Z)".into();
        t1.artist.name = "Linkin Park".into();
        let tracks = vec![t0, t1];
        let sources = vec![source_item("1", "In the End", "Linkin Park")];

        // Index 1 artist is exact match, beating index 0 prefix match.
        assert_eq!(
            pick_best_match(
                "linkin park",
                &BestCandidates {
                    official_artists: &artists,
                    server_artists: &[],
                    tracks: &tracks,
                    sources: &sources,
                    official_albums: &[],
                    server_albums: &[],
                    official_playlists: &[],
                }
            ),
            Some(BestMatch::OfficialArtist(1))
        );

        // Index 1 track matches normalized "numb" (after stripping feat.), beating "Numb Remix".
        assert_eq!(
            pick_best_match(
                "numb",
                &BestCandidates {
                    official_artists: &artists,
                    server_artists: &[],
                    tracks: &tracks,
                    sources: &sources,
                    official_albums: &[],
                    server_albums: &[],
                    official_playlists: &[],
                }
            ),
            Some(BestMatch::Track(1))
        );

        // "Artist - Title" prefers the exact artist+title track over the artist card.
        assert_eq!(
            pick_best_match(
                "Linkin Park - In the End",
                &BestCandidates {
                    official_artists: &artists,
                    server_artists: &[],
                    tracks: &tracks,
                    sources: &sources,
                    official_albums: &[],
                    server_albums: &[],
                    official_playlists: &[],
                }
            ),
            Some(BestMatch::Source(0))
        );
    }
}
