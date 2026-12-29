//! What a frontend reads from the core: an immutable snapshot with one `Arc` per domain. A domain
//! that does not change keeps the same `Arc` from one snapshot to the next, so a frontend skips its
//! work with `Arc::ptr_eq` (or by comparing the versions, for those across an FFI).

use std::sync::Arc;

pub use crate::collab::{CollabBundle, CollabContributor, CollabPlaylistMeta, CollabRole, CollabTrack};
pub use crate::connect::DeviceKind;
pub use crate::dj::{DjAsk, DjAskState, DjPhase, DjVibe, DjView, DjVoice};
pub use crate::mixes::{MixKind, PersonalMix};
pub use crate::offline::{LocalFile, Lost, LostReason, SavedTrack};
pub use crate::spotify::{SpotifyAccount, SpotifyLibrary, SpotifySet};
#[cfg(feature = "video")]
pub use crate::state::video::{Clip, ClipState, VideoView};
pub use crate::state::{
    catalog::{
        CatalogEvent, CatalogRaised, CatalogView, ChartsView, HomeView, LibraryListing, OpenLibrary,
        SearchView,
    },
    collab::{CollabEvent, CollabInfo, CollabRaised, CollabView},
    connect::{ConnectDevice, ConnectEvent, ConnectRaised, ConnectView, PinPrompt, RemoteTarget, ThisDevice},
    downloads::{
        Batch, DownloadsEvent, DownloadsRaised, DownloadsView, Item, ItemState, Refusal, UpdateState,
        UpdateStatus, UpdateView,
    },
    external::{
        ArtistExtras, ExternalEvent, ExternalRaised, ExternalView, ImportLinks, ImportTarget, Importing,
        ImportsView, OpenPlaylist,
    },
    jam::{JamEvent, JamPhase, JamRaised, JamView},
    library::LibraryView,
    playback::{LyricsState, LyricsView, PlaybackEvent, PlaybackView, Raised, SleepTimer},
    settings::SettingsView,
    social::{
        Account, AuthView, CodeHint, CoverPhase, CoverWork, MAX_FOUND, OpenProfile, SocialEvent,
        SocialRaised, SocialView,
    },
    spotify::{SpotifyEvent, SpotifyRaised, SpotifyStatus, SpotifyView},
};
pub use crate::wrapped::{ListeningAura, TimeOfDayProfile, WrappedArtist, WrappedReport, WrappedTrack};

/// The state of the core seen from outside, at a given instant.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// Grows by one at each publish.
    pub version: u64,
    pub versions: DomainVersions,
    pub settings: Arc<SettingsView>,
    pub library: Arc<LibraryView>,
    pub playback: Arc<PlaybackView>,
    pub catalog: Arc<CatalogView>,
    pub external: Arc<ExternalView>,
    pub downloads: Arc<DownloadsView>,
    pub social: Arc<SocialView>,
    pub jam: Arc<JamView>,
    pub dj: Arc<DjView>,
    pub collab: Arc<CollabView>,
    pub spotify: Arc<SpotifyView>,
    pub wrapped: Arc<WrappedReport>,
    pub mixes: Arc<[PersonalMix]>,
    pub connect: Arc<ConnectView>,
    #[cfg(feature = "video")]
    pub video: Arc<VideoView>,
}

/// One version per domain: it grows when its view changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DomainVersions {
    pub settings: u64,
    pub library: u64,
    pub playback: u64,
    pub catalog: u64,
    pub external: u64,
    pub downloads: u64,
    pub social: u64,
    pub jam: u64,
    pub dj: u64,
    pub collab: u64,
    pub spotify: u64,
    pub wrapped: u64,
    pub mixes: u64,
    pub connect: u64,
    #[cfg(feature = "video")]
    pub video: u64,
}
