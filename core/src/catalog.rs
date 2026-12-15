//! Catalog helpers needed by both the logic and the views: they live here because the core
//! does not depend on the interface.

use crate::api::ArtistPage;
use crate::error::AppError;

/// State of a piece of data loaded from the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Load<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(AppError),
}

// By hand: `derive(Default)` would require `T: Default`, and `Arc<Album>` & co. are not.
#[allow(clippy::derivable_impls)]
impl<T> Default for Load<T> {
    fn default() -> Self {
        Self::Idle
    }
}

impl<T> Load<T> {
    /// Nothing to show and nothing on the way: to ask for, or to retry after an error.
    pub fn needs_load(&self) -> bool {
        matches!(self, Self::Idle | Self::Failed(_))
    }

    pub fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// The outcome of a request as a state.
    pub fn of(result: Result<T, AppError>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(err) => Self::Failed(err),
        }
    }
}

/// The search text as the backend expects it: no control characters, from 1 to 100 characters.
pub fn clean_query(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed: String = cleaned.trim().chars().take(MAX_QUERY_CHARS).collect();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Maximum characters of a search.
pub const MAX_QUERY_CHARS: usize = 100;

/// Metadata for each «Esplora generi e mood» tile shown on the idle Search screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExploreGenre {
    pub num: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub search_query: &'static str,
}

/// The 10 canonical genre/mood explore tiles shared by desktop and mobile Search screens.
pub const EXPLORE_GENRES: [ExploreGenre; 10] = [
    ExploreGenre { num: "01", title: "Hip-Hop", subtitle: "Beat, flow e classici", search_query: "hip hop" },
    ExploreGenre { num: "02", title: "Rock", subtitle: "Chitarre, riff e live", search_query: "rock" },
    ExploreGenre { num: "03", title: "Pop", subtitle: "Melodie e produzioni", search_query: "pop" },
    ExploreGenre {
        num: "04",
        title: "Elettronica",
        subtitle: "Synth, club e ambient",
        search_query: "electronic",
    },
    ExploreGenre { num: "05", title: "Indie", subtitle: "Scene indipendenti", search_query: "indie" },
    ExploreGenre { num: "06", title: "Jazz", subtitle: "Improvvisazione e note blu", search_query: "jazz" },
    ExploreGenre {
        num: "07",
        title: "Classica",
        subtitle: "Orchestra e pianoforte",
        search_query: "classical",
    },
    ExploreGenre {
        num: "08",
        title: "Italiano",
        subtitle: "Cantautori e nuova onda",
        search_query: "musica italiana",
    },
    ExploreGenre { num: "09", title: "Lo-Fi", subtitle: "Calma, studio e vinile", search_query: "lo-fi" },
    ExploreGenre { num: "10", title: "J-Pop", subtitle: "Tokyo e suoni moderni", search_query: "j-pop" },
];

/// The artist image is their official photo; without it, the cover of their first album with
/// an image, or of one of their tracks.
pub fn portrait_url(page: &ArtistPage) -> Option<&str> {
    page.image_url
        .as_deref()
        .or_else(|| page.albums.iter().find_map(|a| a.cover_url.as_deref()))
        .or_else(|| page.tracks.iter().find_map(|t| t.cover_url.as_deref()))
}
