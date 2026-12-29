//! The desktop app on GPUI: the window with a client-side title bar, sidebar, page,
//! side panel (In riproduzione, Testo, Coda) and the «in riproduzione» bar, or the stage in their place
//! (`stage_view`). Each piece is a view (entity) that subscribes to the
//! `CoreModel` and redraws only when its domain changes; the root keeps the current page,
//! the open panel, the notices (one system for the events of all domains, see `notices`) and the
//! shutdown.
//!
//! Pages (`nav::Page`, with the back/forward history of `nav::History`): Cerca, Libreria, «Brani che
//! ti piacciono» and a playlist (`collection_page`), Scaricati, an album (`album_page`), an artist
//! (`artist_page`), an album or a playlist from the official catalogue or another source (`source_page`),
//! the Home (`home_page`, the start page), sign-in and Amici with the profiles, and
//! Jam (`jam_page`, listening together). Above everything, `Shell` holds the playlist dialog
//! (`playlist_dialog`, also the confirmation to remove a friend) and the «Altro» menu of a track
//! (`track_menu`), which the pages request with a `PageEvent`. Everything that can be done goes through a
//! command to the core: the window keeps no copies of the state, only the `Arc`s of the views and the
//! texts already ready.

mod album_page;
mod artist_page;
mod chrome;
mod collection_page;
mod connect_panel;
mod cover_dialog;
mod dj_page;
mod downloads_page;
mod field;
mod friends_page;
#[cfg(feature = "video")]
mod full_clip;
mod home_page;
mod intro;
mod jam_page;
mod library_page;
mod lyrics_view;
mod media;
mod mixes_page;
mod nav;
mod news_page;
mod now_panel;
mod page_frame;
mod page_list;
mod people;
mod player_bar;
mod playlist_dialog;
mod profile_page;
mod queue_panel;
mod release_tile;
mod search_page;
pub mod settings_page;
pub mod sidebar;
mod sign_in_page;
mod source_page;
pub mod stage_face;
mod stage_view;
mod track_list;
mod track_menu;
mod update_banner;
pub mod window_mode;
mod wrapped_page;

use crate::components::press::Press as _;
pub use nav::{Page, PageArg};

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, NavigationDirection, ParentElement, Render, SharedString, StatefulInteractiveElement,
    StyleRefinement, Styled, Subscription, Window, deferred, div,
};
use psytify_core::api::{SourcePlaylist, Track};
use psytify_core::command::{CatalogCmd, DownloadsCmd, ExternalCmd, JamCmd, LibraryCmd, PlaybackCmd};
use psytify_core::config::{FollowedArtist, SavedAlbum};
use psytify_core::player::PlaybackState;
use psytify_core::snapshot::{Account, PlaybackView, Snapshot, SocialView};
use psytify_design::identity::lacquer::{GAP, SLAB};
use psytify_design::sprite;
use psytify_design::tokens::motion::{MOTION_BASE, MOTION_FAST, MOTION_PANEL, MOTION_TRACK, TOAST_HOLD_MS};
use psytify_design::tokens::size::BP_RAIL;

use crate::actions::{
    CycleRepeat, FocusNext, FocusPrev, FocusSearch, GoBack, GoForward, NextTrack, OpenSettings, PasteLink,
    PreviousTrack, Quit, SHELL_CONTEXT, ToggleFocus as ToggleFocusAction, ToggleFullscreen,
    ToggleLyrics as ToggleLyricsAction, TogglePlay, ToggleQueue as ToggleQueueAction, ToggleShuffle,
    ToggleSidebar, ZoomIn, ZoomOut, ZoomReset,
};
use crate::components::indicators::PlayState;
use crate::components::menu::{MenuItem, MenuPanel, popup};
use crate::components::navigation::Tabs;
use crate::components::overlay::{Toast, scrim};
use crate::components::playing_spot::{PlayingSpot, overlay as spot_overlay};
use crate::components::search_field::SearchField;
use crate::core_model::{Changed, CoreModel};
use crate::md::lacquer::Lacquer as _;
use crate::motion::{Appear, Tween};
use crate::notices::{Notice, Pushed, Seen, Toasts};
use crate::theme::{Ap, dp, to_dp};
use crate::titlebar::{
    AccountChip, HistoryButtons, OnClose, StageKeys, TitleBarState, TitleUtility, title_row, window_frame,
};
use crate::zoom::ZoomPref;
use album_page::AlbumPage;
use artist_page::ArtistPage;
use chrome::{Chrome, Key as ChromeKey, Part};
use collection_page::{Collection, CollectionPage};
use connect_panel::{ConnectEvent, ConnectPanel};
use dj_page::DjPage;
use downloads_page::DownloadsPage;
use friends_page::FriendsPage;
use home_page::HomePage;
use jam_page::JamPage;
use library_page::LibraryPage;
use lyrics_view::{Look, LyricsView};
use mixes_page::MixesPage;
use nav::{History, PersonKey, SourceKey};
use news_page::NewsPage;
use now_panel::{NowEvent, NowPanel};
use player_bar::{BarEvent, PlayerBar};
use playlist_dialog::{DialogEvent, DialogRequest, PlaylistDialog};
use profile_page::ProfilePage;
use queue_panel::{QueueEvent, QueuePanel};
use search_page::SearchPage;
use settings_page::SettingsPage;
use sidebar::{Layout as SidebarLayout, Mode as SidebarMode, Prefs as SidebarPrefs, Sidebar};
use sign_in_page::SignInPage;
use source_page::SourcePage;
use stage_face::Face;
use stage_view::{StageView, StageViewEvent};
use track_menu::{
    DownloadItems, MenuChoice, MenuLevel, SIDE_GAP, TrackMenu, choice_notice, copy_text, download_label,
    exclude_taste_item, follow_item, like_item, playlist_items, quality_items, side_panel_offset,
};
use update_banner::{BANNER_H, Place, UpdateBanner, update_line};
use wrapped_page::WrappedPage;

#[cfg(feature = "video")]
use crate::actions::ToggleVideoFocus;
#[cfg(feature = "video")]
use crate::video::stage::{StageEvent, Surface, VideoStage};

/// The side panel's tabs (desktop v2 §5): the record, the words, the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePanel {
    Now,
    Lyrics,
    Queue,
    Connect,
}

impl SidePanel {
    pub const ALL: [SidePanel; 3] = [SidePanel::Now, SidePanel::Lyrics, SidePanel::Queue];

    pub fn label(self) -> &'static str {
        match self {
            SidePanel::Now => "In riproduzione",
            SidePanel::Lyrics => "Testo",
            SidePanel::Queue => "Coda",
            SidePanel::Connect => "Connect",
        }
    }

    fn ix(self) -> usize {
        Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }
}

/// Where the clip shows: on the stage when it is open and its picture is the clip (`stage`, `None` while it is shut), else
/// in the side panel's slot on *In riproduzione*, when it is on there (`deck`). Pure.
#[cfg(feature = "video")]
pub fn video_surface(panel: Option<SidePanel>, stage: Option<bool>, deck: bool) -> Option<Surface> {
    match stage {
        Some(clip) => clip.then_some(Surface::Stage),
        None => (deck && panel == Some(SidePanel::Now)).then_some(Surface::Panel),
    }
}

/// The panel after the button of `kind`: it opens on that tab, or closes if it was that one.
pub fn toggled(open: Option<SidePanel>, kind: SidePanel) -> Option<SidePanel> {
    if open == Some(kind) { None } else { Some(kind) }
}

/// How to show the playing track in lists: lime and animated only while it plays.
pub fn play_state(view: &PlaybackView) -> Option<PlayState> {
    match view.state {
        PlaybackState::Playing => Some(PlayState::Playing),
        PlaybackState::Paused => Some(PlayState::Paused),
        PlaybackState::Loading { .. } => Some(PlayState::Buffering),
        PlaybackState::Stopped | PlaybackState::Error(_) => None,
    }
}

/// Right-click quick actions menu for an artist, album, or playlist.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextMenu {
    pub kind: ContextMenuKind,
    pub at: gpui::Point<gpui::Pixels>,
}

/// Target of an artist, album, or playlist context menu.
#[derive(Clone, Debug, PartialEq)]
pub enum ContextMenuKind {
    ServerArtist {
        id: uuid::Uuid,
        name: String,
        cover_url: Option<String>,
    },
    OfficialArtist {
        meta_id: u64,
        name: String,
    },
    ServerAlbum {
        album: SavedAlbum,
    },
    OfficialRelease {
        playlist: SourcePlaylist,
    },
    LibraryPlaylist {
        id: uuid::Uuid,
        name: String,
    },
    LikedPlaylist,
    /// A personal mix of the Home's *Creati per te* (`ix` into `Snapshot::mixes`).
    PersonalMix {
        ix: usize,
    },
}

/// What a page asks of `Shell`: open another page or a dialog (which sits above the whole
/// window, not inside the page), and the gestures that give a notice (only `Shell` shows notices).
#[derive(Clone, Debug, PartialEq)]
pub enum PageEvent {
    Open(Page),
    Dialog(DialogRequest),
    /// The «Altro» menu of a track.
    TrackMenu(Box<TrackMenu>),
    /// The quick-actions menu of an artist, album, or playlist.
    ContextMenu(Box<ContextMenu>),
    /// Opens the page of an album or a playlist from an external source.
    OpenSource(Box<SourcePlaylist>),
    /// Saves the open external playlist to the library (it is opened when the core publishes it).
    SaveSource,
    /// Saves an album to the library or removes it.
    ToggleSaveAlbum(Box<SavedAlbum>),
    /// Follows an artist or stops.
    ToggleFollow(Box<FollowedArtist>),
    /// Opens the settings on the Account category (the profile form).
    OpenAccountSettings,
    /// The «back» of a sub-page: goes back to `Page` if it is the page behind, otherwise opens it.
    Up(Page),
    /// The full-canvas story (`Page::Wrapped`) closes: back to the page behind it, or the Home.
    Close,
    /// Opens the profile of a person (their username).
    OpenProfile(String),
    /// Opens the public playlist `id` of a person.
    OpenFriendPlaylist {
        handle: String,
        id: uuid::Uuid,
    },
    /// Searches for this text (puts it in the field and opens Cerca).
    Search(gpui::SharedString),
    /// A notice (only `Shell` shows notices).
    Notice(Notice),
    /// Imports the playlist of this streaming service link as a new playlist (it opens when the core
    /// publishes it).
    ImportLink(String),
    /// Plays the YouTube video of a pasted link.
    PlayVideoLink(String),
    /// The sign-in confirmation is over («Continua» or its timer): leave the page.
    SignInDone,
}

/// The equaliser spots of each view that shows it (see `components::playing_spot`).
struct Spots {
    home: PlayingSpot,
    search: PlayingSpot,
    downloads: PlayingSpot,
    collection: PlayingSpot,
    album: PlayingSpot,
    artist: PlayingSpot,
    source: PlayingSpot,
    profile: PlayingSpot,
    dj: PlayingSpot,
    mixes: PlayingSpot,
    wrapped: PlayingSpot,
    queue: PlayingSpot,
}

/// The external pages' tabs that the history can still reopen: beyond that, the ones that
/// no page in the history names are dropped.
const SOURCE_PAGES: usize = 64;

/// The open «Altro» or context menu.
enum OpenMenuKind {
    Track {
        menu: Box<TrackMenu>,
        level: MenuLevel,
        playlists: Vec<(uuid::Uuid, gpui::SharedString)>,
        /// Already in liked songs (when the menu opens).
        liked: bool,
        /// Already follows the track's artist (when the menu opens).
        following: bool,
        /// Already excluded from taste profile (when the menu opens).
        excluded_taste: bool,
        /// The download entries (when the menu opens).
        downloads: DownloadItems,
    },
    Context {
        menu: Box<ContextMenu>,
        /// Already saved in the library (for server albums).
        saved: bool,
        /// Already followed (for server artists).
        following: bool,
        /// Already excluded from taste profile (for library playlists).
        excluded_taste: bool,
    },
}

/// What the «Altro» menu of a track shows besides the track.
struct TrackMenuState<'a> {
    level: MenuLevel,
    playlists: &'a [(uuid::Uuid, gpui::SharedString)],
    liked: bool,
    following: bool,
    excluded_taste: bool,
    downloads: DownloadItems,
}

struct OpenMenu {
    at: gpui::Point<gpui::Pixels>,
    kind: OpenMenuKind,
}

/// The playlist list in the menu scrolls beyond ten entries.
const MENU_LIST_MAX_H: f32 = 10.0 * psytify_design::tokens::size::MENU_ITEM_H;

pub use psytify_core::deep_link::{DeepLink, DeepLinkSeek, parse_deep_link, parse_deep_link_with};

fn find_track_in_snapshot(snapshot: &Snapshot, id: uuid::Uuid) -> Option<Track> {
    if let Some((_, track)) = snapshot.playback.queue.entries().find(|(_, t)| t.id == id) {
        return Some(track.clone());
    }
    if let Some(track) = snapshot.library.liked.iter().find(|t| t.id == id) {
        return Some(track.clone());
    }
    if let Some(track) = snapshot.library.recent.iter().find(|t| t.id == id) {
        return Some(track.clone());
    }
    for playlist in snapshot.library.playlists.iter() {
        if let Some(track) = playlist.tracks.iter().find(|t| t.id == id) {
            return Some(track.clone());
        }
    }
    if let Some(tracks) = snapshot.catalog.home.recent.ready()
        && let Some(track) = tracks.iter().find(|t| t.id == id)
    {
        return Some(track.clone());
    }
    if let Some(tracks) = snapshot.catalog.home.alphabetical.ready()
        && let Some(track) = tracks.iter().find(|t| t.id == id)
    {
        return Some(track.clone());
    }
    for mix in snapshot.mixes.iter() {
        if let Some(track) = mix.tracks.iter().find(|t| t.id == id) {
            return Some(track.clone());
        }
    }
    snapshot.dj.set_tracks.iter().find(|t| t.id == id).cloned()
}

/// How to open the app (from the command line): a search already launched and the queue panel open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub search: Option<String>,
    pub queue: bool,
    /// The side panel open on the lyrics (`--lyrics`).
    pub lyrics: bool,
    /// The stage open (`--focus`), if a track is queued.
    pub focus: bool,
    /// The side panel open on *In riproduzione* (`--now`).
    pub now: bool,
    /// Plays the first result of the official catalogue as soon as it arrives (to test the import without
    /// touching anything: the row shows «Apro…» while the server works).
    pub play_first_official: bool,
    /// The page to open (`--page`): for screenshots and measurements, where nothing is touched.
    pub page: Option<PageArg>,
    /// A `psytify://` deep link passed on launch (Discord Listen-Along / Jam).
    pub deep_link: Option<DeepLink>,
    /// The social test data (`--fixture`, only with the `fixtures` feature).
    #[cfg(feature = "fixtures")]
    pub fixture: Option<String>,
    /// The clip on in the media slot (`--video`): the panel's, or with `--focus` the stage's.
    #[cfg(feature = "video")]
    pub video: bool,
    /// No opening animation (`--no-intro`).
    pub no_intro: bool,
}

impl Launch {
    /// The opening animation plays only for a plain start: no page, search or panel asked for on the command
    /// line and no test data (those are for screenshots and measurements, which want the shell at once).
    pub fn wants_intro(&self) -> bool {
        !self.no_intro && Self { no_intro: false, ..self.clone() } == Self::default()
    }
}

pub struct Shell {
    core: Entity<CoreModel>,
    focus: FocusHandle,
    search: Entity<SearchField>,
    bar: Entity<PlayerBar>,
    /// The update banner under the title bar, and whether there is one (only then it enters the window).
    banner: Entity<UpdateBanner>,
    banner_shown: bool,
    queue: Entity<QueuePanel>,
    /// *Testo* and *In riproduzione* in the side panel.
    lyrics: Entity<LyricsView>,
    now_panel: Entity<NowPanel>,
    connect_panel: Entity<ConnectPanel>,
    /// The stage: in place of page, panel and bar when open; over them while it moves.
    stage_view: Entity<StageView>,
    stage_open: bool,
    /// The reveal (0 bar, 1 stage) eased in `MOTION_PANEL` and shared with the stage view.
    stage_t: Tween,
    stage_reveal: stage_view::Reveal,
    /// The stage was moving at the last draw (its end notifies the cached view once).
    stage_moving: bool,
    /// The queue or the devices beside the turntable. The page's own panel waits as it was.
    stage_panel: Option<SidePanel>,
    stage_panel_last: SidePanel,
    /// The window's single clip stage.
    #[cfg(feature = "video")]
    video: Entity<VideoStage>,
    /// The clip is on in the side panel's slot.
    video_on: bool,
    /// What the listener wants as the picture of the full screen, and whether the song has a clip to show there.
    stage_face: Face,
    clip_offered: bool,
    /// The picture chosen is still on its way: the clip's first frame, or the scene's first table.
    face_waiting: bool,
    /// How much of the window the clip had at the last draw (0: none, 1: all of it), and whether it was alone in it.
    clip_share: f32,
    clip_alone: bool,
    /// The pointer is on the clip's controls.
    clip_touched: bool,
    /// Who put the window in full screen (`window_mode`): the clip leaves only what it entered.
    fullscreen: window_mode::Fullscreen,
    /// The clip has had the screen since the listener chose it: the window's own full screen follows.
    clip_covers: bool,
    /// (stage open, clip alone, its controls up) at the last draw: the keyboard comes back to `Shell` when it changes.
    layers_seen: (bool, bool, bool),
    /// The window's own state at the last bounds change: (maximized, full screen). The title bar shows it.
    mode: (bool, bool),
    /// The core knows that someone shows the lyrics (`PlaybackCmd::Lyrics`).
    lyrics_wanted: bool,
    search_page: Entity<SearchPage>,
    home_page: Entity<HomePage>,
    news_page: Entity<NewsPage>,
    downloads_page: Entity<DownloadsPage>,
    settings_page: Entity<SettingsPage>,
    sign_in_page: Entity<SignInPage>,
    friends_page: Entity<FriendsPage>,
    profile_page: Entity<ProfilePage>,
    jam_page: Entity<JamPage>,
    dj_page: Entity<DjPage>,
    mixes_page: Entity<MixesPage>,
    wrapped_page: Entity<WrappedPage>,
    library_page: Entity<LibraryPage>,
    /// «Brani che ti piacciono» and the playlists: one view that changes the collection.
    collection_page: Entity<CollectionPage>,
    /// One view per kind of object page: changes the album, the artist or the tab it shows.
    album_page: Entity<AlbumPage>,
    artist_page: Entity<ArtistPage>,
    source_page: Entity<SourcePage>,
    /// The external pages' tabs of the history (`Page::Source` keeps only their fingerprint).
    sources: HashMap<SourceKey, SourcePlaylist>,
    /// The usernames of the people's pages in the history (`Page::Profile` keeps only the fingerprint).
    people: HashMap<PersonKey, String>,
    /// The account in the title bar, and one's own username (to open one's own profile).
    account: AccountChip,
    own_handle: Option<String>,
    /// Incoming friend requests: the number on the «Amici» entry.
    incoming: usize,
    /// Incoming jam invitations: the number on the «Jam» entry.
    invites: usize,
    /// The equaliser spots of the views with track rows: `Shell` paints it over the view
    /// (BACKLOG 23), so the sprite's frame does not redo the cached page.
    spots: Spots,
    /// The title bar and the sidebar in cache (`chrome.rs`), with what they showed at the last
    /// comparison: they redraw only when it changes.
    title_view: Entity<Chrome>,
    sidebar_view: Entity<Chrome>,
    chrome_keys: Option<(ChromeKey, ChromeKey)>,
    /// The playlist dialog, above everything, if it is open; with whoever had the focus before.
    dialog: Option<(Entity<PlaylistDialog>, Option<FocusHandle>, Subscription)>,
    /// The surfaces that just closed, kept for their exit.
    dialog_exit: crate::motion::Exit<Entity<PlaylistDialog>>,
    menu_exit: crate::motion::Exit<OpenMenu>,
    toast_exit: crate::motion::Exit<(u64, Notice)>,
    /// The notice on the display at the last draw (it becomes `toast_exit` when it goes).
    toast_last: Option<(u64, Notice)>,
    /// The playlist just created: it opens when the core publishes it.
    pending_playlist: Option<uuid::Uuid>,
    /// Pending Discord Listen-Along seek applied once the target track begins playing (`started > min_started`).
    /// The open «Altro» menu: the track, the panel and the playlists (id and name) taken on opening.
    menu: Option<OpenMenu>,
    /// Downloads queued or in progress: the number on the «Scaricati» entry of the sidebar.
    busy_downloads: usize,
    /// Releases from your artists not yet seen: the number on the «Novità» entry.
    unread_news: usize,
    /// The last page shown: leaving «Novità» counts what was there as seen.
    shown: Page,
    /// The current page and the ones behind and in front of it (Indietro and Avanti).
    history: History,
    /// The side panel open, and the tab it showed last (drawn while it slides shut).
    panel: Option<SidePanel>,
    /// The open panel floats over the page (no room beside it): Esc closes it.
    panel_floats: bool,
    /// The Now deck was opened by the shell (at start or with the first track), not by a click: it steps away
    /// when the window is too narrow to dock it, and the capsule takes over.
    deck_auto: bool,
    /// The auto deck stepped away for a narrow window: it comes back when the window docks it again.
    deck_away: bool,
    panel_last: SidePanel,
    /// User-chosen width of the right panel in dp (`None` = automatic default).
    now_panel_width: Option<f32>,
    /// Active drag of the right panel's left edge: `(start_pointer_x_dp, start_width_dp)`.
    panel_drag: Option<(f32, f32)>,
    /// The right panel's width limits `(min, max)` in dp at the last draw: the one place the drag, the arrow
    /// keys and the shown width all clamp to.
    panel_limits: (f32, f32),
    /// The width last sent to the core to store, and when: the settings snapshots that arrive before the core
    /// reflects it must not put the old width back.
    panel_store: Option<(Option<f32>, std::time::Instant)>,
    /// The resize handle, a tab stop: the arrow keys resize the panel.
    panel_handle: FocusHandle,
    /// Eased width of the right panel (snaps immediately while dragging).
    panel_tween: Option<crate::motion::Tween>,
    /// Last width sent to `now_panel` in dp so artwork/text reflow only when needed.
    last_now_panel_w: f32,
    /// The mark in the title bar is lime only while it plays.
    playing: bool,
    /// The notice on the display and the ones waiting; the timer runs only while a notice is shown.
    toasts: Toasts,
    /// The last event of each domain already shown (by sequence number).
    seen: Seen,
    /// Last downloads event seq checked for `UpdateRestarting`.
    update_restart_seq: u64,
    /// The UI zoom preference (`Auto` or pinned); the zoom in effect lives in `theme::zoom`.
    zoom_pref: ZoomPref,
    /// The sidebar: mode, width, library tabs and filter, the jam card.
    sidebar: Sidebar,
    /// The sidebar showed the rail at the last draw (for `ChromeKey::Sidebar`).
    sidebar_rail: bool,
    /// Where the page's left edge is, in dp: the search in the title bar starts there.
    title_lead: f32,
    /// A track is queued: the capsule player shows.
    has_track: bool,
    /// The colour under everything, and the new one flooding it (D-057).
    field: field::Field,
    /// The opening animation, while it runs (`intro.rs`), and how far it holds the sidebar out of place.
    intro: Option<intro::Intro>,
    intro_nudge: gpui::Pixels,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(core: Entity<CoreModel>, launch: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let this = cx.entity().downgrade();
        let initial = launch.search.clone().unwrap_or_default();
        let search = cx.new(|cx| {
            SearchField::new("title-search", "Cerca brani, album, artisti", cx)
                .on_table()
                .with_text(initial)
                .on_press({
                    let shell = this.clone();
                    move |_, cx| {
                        shell.update(cx, |shell, cx| shell.show(Page::Search, cx)).ok();
                    }
                })
                .on_change({
                    let core = core.clone();
                    let shell = this.clone();
                    move |text, _, cx| {
                        // A Psytify link pasted into the field opens inside the app (never the browser): the
                        // text is the clipboard's, so typing never opens one by accident.
                        if shell
                            .update(cx, |shell, cx| shell.open_pasted_share_link(text, cx))
                            .unwrap_or(false)
                        {
                            core.read(cx).catalog(CatalogCmd::SearchInput(String::new()));
                            return;
                        }
                        // Every key goes to the core, which waits 300 ms after the last one before searching.
                        // A playlist link is not searched: Cerca offers to import it.
                        let link = search_page::pasted_link(text).is_some()
                            || search_page::pasted_video(text).is_some();
                        let query = if link { String::new() } else { text.to_owned() };
                        core.read(cx).catalog(CatalogCmd::SearchInput(query));
                        shell
                            .update(cx, |shell, cx| {
                                shell.search_page.update(cx, |page, cx| page.set_text(text, cx));
                                shell.show(Page::Search, cx);
                            })
                            .ok();
                    }
                })
                .on_submit({
                    let core = core.clone();
                    let shell = this.clone();
                    move |text, _, cx| match (search_page::pasted_video(text), search_page::pasted_link(text))
                    {
                        // Enter on a Psytify share link (sharemusic.psymariux.dev or psytify://) opens it here.
                        _ if shell
                            .update(cx, |shell, cx| shell.open_share_link(text, cx))
                            .unwrap_or(false) => {}
                        // Enter on a video link plays it, on a playlist link imports it: as the rows of Cerca.
                        (Some(url), _) => {
                            shell.update(cx, |shell, cx| shell.play_video_link(url, cx)).ok();
                        }
                        (None, Some((url, _))) => {
                            shell.update(cx, |shell, cx| shell.import_link(url, cx)).ok();
                        }
                        (None, None) => core.read(cx).catalog(CatalogCmd::Search(text.trim().to_owned())),
                    }
                })
        });
        let filter = cx.new(|cx| {
            SearchField::new("sidebar-filter", "Filtra", cx).without_hint().on_change({
                let shell = this.clone();
                move |text, _, cx| {
                    shell
                        .update(cx, |shell, cx| {
                            if shell.sidebar.set_filter(text) {
                                cx.notify();
                            }
                        })
                        .ok();
                }
            })
        });
        let bar = cx.new(|cx| PlayerBar::new(core.clone(), cx));
        let banner_line = update_line(core.read(cx).update_view(), Place::Banner);
        let banner = cx.new(|_| UpdateBanner::new(core.clone()));
        let banner_shown = banner.update(cx, |banner, cx| banner.set(banner_line, cx));
        let queue = cx.new(|cx| QueuePanel::new(core.clone(), cx));
        let lyrics = cx.new(|cx| LyricsView::new(core.clone(), Look::Panel, cx));
        let connect_panel = cx.new(|cx| ConnectPanel::new(core.clone(), cx));
        #[cfg(feature = "video")]
        let video = cx.new(|cx| VideoStage::new(core.clone(), cx));
        let now_panel = cx.new(|cx| {
            NowPanel::new(
                core.clone(),
                #[cfg(feature = "video")]
                video.clone(),
                cx,
            )
        });
        let stage_reveal: stage_view::Reveal = Rc::new(Cell::new(0.0));
        let stage_view = cx.new(|cx| {
            StageView::new(
                core.clone(),
                Rc::clone(&stage_reveal),
                bar.read(cx).sleeve_spot(),
                #[cfg(feature = "video")]
                video.clone(),
                cx,
            )
        });
        let play_first_official = launch.play_first_official;
        let search_page = cx.new(|cx| SearchPage::new(core.clone(), play_first_official, cx));
        let home_page = cx.new(|cx| HomePage::new(core.clone(), cx));
        let news_page = cx.new(|cx| NewsPage::new(core.clone(), cx));
        let downloads_page = cx.new(|cx| DownloadsPage::new(core.clone(), cx));
        let settings_page = cx.new(|cx| SettingsPage::new(core.clone(), cx));
        let sign_in_page = cx.new(|cx| SignInPage::new(core.clone(), cx));
        let friends_page = cx.new(|cx| FriendsPage::new(core.clone(), cx));
        let profile_page = cx.new(|cx| ProfilePage::new(core.clone(), cx));
        let jam_page = cx.new(|cx| JamPage::new(core.clone(), cx));
        let dj_page = cx.new(|cx| DjPage::new(core.clone(), cx));
        let mixes_page = cx.new(|cx| MixesPage::new(core.clone(), cx));
        let wrapped_page = cx.new(|cx| WrappedPage::new(core.clone(), cx));
        let library_page = cx.new(|cx| LibraryPage::new(core.clone(), cx));
        let collection_page = cx.new(|cx| CollectionPage::new(core.clone(), cx));
        let album_page = cx.new(|cx| AlbumPage::new(core.clone(), cx));
        let artist_page = cx.new(|cx| ArtistPage::new(core.clone(), cx));
        let source_page = cx.new(|cx| SourcePage::new(core.clone(), cx));
        let spots = Spots {
            home: home_page.read(cx).spot(),
            search: search_page.read(cx).spot(),
            downloads: downloads_page.read(cx).spot(),
            collection: collection_page.read(cx).spot(),
            album: album_page.read(cx).spot(),
            artist: artist_page.read(cx).spot(),
            source: source_page.read(cx).spot(),
            profile: profile_page.read(cx).spot(),
            dj: dj_page.read(cx).spot(),
            mixes: mixes_page.read(cx).spot(),
            wrapped: wrapped_page.read(cx).spot(),
            queue: queue.read(cx).spot(),
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        let snapshot = core.read(cx).snapshot();
        let device_error = snapshot.playback.device_error.as_ref().map(ToString::to_string);
        let social = core.read(cx).social_view();
        let weak = cx.weak_entity();
        let title_view = cx.new(|_| Chrome::new(weak.clone(), Part::TitleBar));
        let sidebar_view = cx.new(|_| Chrome::new(weak, Part::Sidebar));
        let mut shell = Self {
            focus,
            search,
            bar,
            banner,
            banner_shown,
            queue,
            lyrics,
            now_panel,
            connect_panel,
            stage_view,
            stage_open: false,
            stage_t: Tween::at(0.0),
            stage_reveal,
            stage_moving: false,
            stage_panel: None,
            stage_panel_last: SidePanel::Queue,
            #[cfg(feature = "video")]
            video,
            // The clip takes the cover's place by default (D-027); the person can choose the cover.
            video_on: true,
            stage_face: Face::saved(&snapshot.settings.ui),
            clip_offered: false,
            face_waiting: false,
            clip_share: 0.0,
            clip_alone: false,
            clip_touched: false,
            fullscreen: window_mode::Fullscreen::default(),
            clip_covers: false,
            layers_seen: (false, false, false),
            mode: (false, false),
            lyrics_wanted: false,
            search_page,
            home_page,
            news_page,
            downloads_page,
            settings_page,
            sign_in_page,
            friends_page,
            profile_page,
            jam_page,
            dj_page,
            mixes_page,
            wrapped_page,
            library_page,
            collection_page,
            album_page,
            artist_page,
            source_page,
            sources: HashMap::new(),
            people: HashMap::new(),
            account: account_chip(&social.account),
            own_handle: own_handle(&social),
            incoming: incoming(&social),
            invites: social.jam_invites.len(),
            spots,
            title_view,
            sidebar_view,
            chrome_keys: None,
            dialog: None,
            dialog_exit: crate::motion::Exit::default(),
            menu_exit: crate::motion::Exit::default(),
            toast_exit: crate::motion::Exit::default(),
            toast_last: None,
            pending_playlist: None,
            menu: None,
            busy_downloads: snapshot.downloads.busy_count(),
            unread_news: snapshot.library.unread_news,
            shown: Page::Home,
            history: History::new(Page::Home),
            panel: if launch.lyrics {
                Some(SidePanel::Lyrics)
            } else if launch.queue {
                Some(SidePanel::Queue)
            } else if launch.now {
                Some(SidePanel::Now)
            } else {
                None
            },
            panel_floats: false,
            deck_auto: false,
            deck_away: false,
            panel_last: SidePanel::Now,
            now_panel_width: snapshot.settings.config.now_panel_width,
            panel_drag: None,
            panel_limits: (now_panel::PANEL_MIN_W, now_panel::PANEL_MAX_W),
            panel_store: None,
            panel_handle: cx.focus_handle().tab_stop(true),
            panel_tween: None,
            last_now_panel_w: 0.0,
            playing: snapshot.playback.is_playing(),
            toasts: Toasts::default(),
            seen: Seen::at_start(&snapshot),
            update_restart_seq: snapshot.downloads.events.back().map_or(0, |raised| raised.seq),
            zoom_pref: ZoomPref::read(&snapshot.settings.ui),
            sidebar: Sidebar::new(
                SidebarPrefs::read(&snapshot.settings.ui),
                filter,
                Arc::clone(&snapshot.library),
                &snapshot.spotify.library,
                &core.read(cx).jam_view(),
            ),
            sidebar_rail: false,
            title_lead: 0.0,
            has_track: core.read(cx).snapshot().playback.queue.current().is_some(),
            field: field::Field::new(crate::theme::md::planes().room),
            intro: launch.wants_intro().then(|| intro::Intro::begin(cx)),
            intro_nudge: gpui::px(0.0),
            _subscriptions: Vec::new(),
            core: core.clone(),
        };
        // A core that did not start has nothing to wait for.
        if core.read(cx).start_error().is_some()
            && let Some(intro) = shell.intro.as_mut()
        {
            intro.ready(std::time::Instant::now());
        }
        // Every time `Shell` notifies: the title bar and the sidebar redraw only if what they show
        // changes, compared with what they show now.
        shell.chrome_keys = Some((shell.chrome_key(Part::TitleBar), shell.chrome_key(Part::Sidebar)));
        shell._subscriptions.push(cx.observe_self(|this, cx| this.sync_chrome(cx)));
        // `Auto` zoom follows the window width.
        shell
            ._subscriptions
            .push(cx.observe_window_bounds(window, |this, window, cx| this.apply_zoom(window, cx)));
        // What had the keyboard has left the window (a row removed, a menu closed): the window takes it back, or its
        // shortcuts would reach nobody.
        shell._subscriptions.push(cx.on_focus_lost(window, |this, window, cx| {
            let back = window.focus_lost_restore_target(cx).unwrap_or_else(|| this.focus.clone());
            window.focus(&back, cx);
        }));
        shell.apply_zoom(window, cx);
        shell
            ._subscriptions
            .push(cx.observe_window_bounds(window, |this, window, cx| this.sync_mode(window, cx)));
        shell.sync_mode(window, cx);
        shell._subscriptions.push(cx.subscribe_in(
            &core,
            window,
            |this, core, changed: &Changed, window, cx| {
                this.core_changed(core, *changed, window, cx);
            },
        ));
        shell._subscriptions.push(cx.subscribe(&shell.bar, |this, _, event: &BarEvent, cx| match event {
            BarEvent::ToggleQueue => this.toggle_panel(SidePanel::Queue, cx),
            BarEvent::ToggleLyrics => this.toggle_panel(SidePanel::Lyrics, cx),
            BarEvent::ToggleConnect => this.toggle_panel(SidePanel::Connect, cx),
            BarEvent::ToggleNow => this.toggle_panel(SidePanel::Now, cx),
            BarEvent::ToggleFocus => this.toggle_focus(cx),
            BarEvent::OpenArtist(id) => this.show(Page::Artist(*id), cx),
            BarEvent::OpenJam => this.show(Page::Jam, cx),
            BarEvent::Menu(menu) => this.open_track_menu(menu, cx),
            #[cfg(feature = "video")]
            BarEvent::ToggleVideo => {
                this.toggle_video(cx);
            }
            #[cfg(feature = "video")]
            BarEvent::FullVideo => this.open_clip(cx),
        }));
        shell._subscriptions.push(cx.subscribe(&shell.connect_panel, |this, _, event: &ConnectEvent, cx| {
            match event {
                ConnectEvent::Close => {
                    if this.panel == Some(SidePanel::Connect) || this.stage_panel == Some(SidePanel::Connect)
                    {
                        this.toggle_panel(SidePanel::Connect, cx);
                    }
                }
            }
        }));
        shell._subscriptions.push(cx.subscribe(
            &shell.queue,
            |this, _, event: &QueueEvent, cx| match event {
                QueueEvent::Menu(menu) => this.open_track_menu(menu, cx),
            },
        ));
        shell._subscriptions.push(cx.subscribe(&shell.stage_view, |this, _, event: &StageViewEvent, cx| {
            match event {
                StageViewEvent::Close => this.set_focus(false, cx),
                StageViewEvent::OpenArtist(id) => this.leave_stage_for(Page::Artist(*id), cx),
                StageViewEvent::OpenAlbum(id) => this.leave_stage_for(Page::Album(*id), cx),
                StageViewEvent::OpenQueue => this.toggle_panel(SidePanel::Queue, cx),
                StageViewEvent::NoScene => {
                    this.notify(Notice::error("La scena 3D non parte su questa scheda video."), cx);
                    this.sync_panels(cx);
                    cx.notify();
                }
            }
        }));
        shell._subscriptions.push(cx.subscribe(
            &shell.now_panel,
            |this, _, event: &NowEvent, cx| match event {
                NowEvent::OpenArtist(id) => this.show(Page::Artist(*id), cx),
                NowEvent::Video(on) => this.set_video_on(*on, cx),
                NowEvent::OpenQueue => this.select_tab(SidePanel::Queue, cx),
                NowEvent::Close => {
                    if let Some(panel) = this.panel {
                        this.toggle_panel(panel, cx);
                    }
                }
                NowEvent::Menu(menu) => this.open_track_menu(menu, cx),
                NowEvent::Expand => {
                    // «Ingrandisci» on the lyrics card: the stage, where the lyrics are largest (D-022).
                    if !this.stage_open {
                        this.toggle_focus(cx);
                    }
                }
                NowEvent::OpenJam => this.show(Page::Jam, cx),
            },
        ));
        #[cfg(feature = "video")]
        {
            // A clip that stops is a notice like any other.
            shell._subscriptions.push(cx.subscribe(
                &shell.video,
                |this, _, event: &StageEvent, cx| match event {
                    StageEvent::Notice(notice) => this.notify(notice.clone(), cx),
                    StageEvent::Status => cx.notify(),
                },
            ));
        }
        shell._subscriptions.push(cx.subscribe_in(
            &shell.search_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.home_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.downloads_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.news_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.library_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.collection_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.album_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.artist_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.settings_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.friends_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.profile_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.jam_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.dj_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.mixes_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.wrapped_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.sign_in_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        shell._subscriptions.push(cx.subscribe_in(
            &shell.source_page,
            window,
            |this, _, event: &PageEvent, window, cx| this.page_event(event, window, cx),
        ));
        // The Home always loads: it is the start page and the feed comes from it (the
        // other artists of the artist page, BACKLOG 32), whatever page is open.
        core.read(cx).catalog(CatalogCmd::Ensure(psytify_core::command::Resource::Home));
        if let Some(text) = launch.search.as_deref() {
            if search_page::pasted_link(text).is_some() || search_page::pasted_video(text).is_some() {
                shell.search_page.update(cx, |page, cx| page.set_text(text, cx));
            } else {
                core.read(cx).catalog(CatalogCmd::Search(text.trim().to_owned()));
            }
            shell.history = History::new(Page::Search);
        }
        if launch.focus && snapshot.playback.queue.current().is_some() {
            shell.stage_open = true;
            shell.stage_t = Tween::at(1.0);
            shell.stage_reveal.set(1.0);
        }
        #[cfg(feature = "video")]
        if launch.video {
            shell.video_on = true;
            shell.stage_face = Face::Clip;
            if !shell.stage_open && shell.panel.is_none() {
                shell.panel = Some(SidePanel::Now);
            }
        }
        if shell.panel.is_none() && shell.has_track && !shell.stage_open {
            // A restored queue opens the deck, the desktop's player (D-016).
            shell.panel = Some(SidePanel::Now);
            shell.deck_auto = true;
        }
        if let Some(tab) = shell.panel {
            shell.panel_last = tab;
        }
        shell.sync_panels(cx);
        match launch.page {
            Some(PageArg::Page(page)) => shell.history = History::new(page),
            Some(PageArg::FirstPlaylist) => {
                if let Some(first) = snapshot.library.playlists.first() {
                    shell.history = History::new(Page::Playlist(first.id));
                }
            }
            Some(PageArg::FirstAlbum) => {
                if let Some(first) = snapshot.library.saved_albums.first() {
                    shell.history = History::new(Page::Album(first.id));
                }
            }
            Some(PageArg::FirstArtist) => {
                if let Some(first) = snapshot.library.followed.first() {
                    shell.history = History::new(Page::Artist(first.id));
                }
            }
            Some(PageArg::Profile) => {
                // One's own profile, or (with the test data) the one the view has opened.
                let handle =
                    social.open.as_ref().map(|(handle, _)| handle.clone()).or(shell.own_handle.clone());
                if let Some(handle) = handle {
                    let key = PersonKey::of(&handle);
                    shell.people.insert(key, handle);
                    shell.history = History::new(Page::Profile(key));
                }
            }
            None => {}
        }
        shell.page_shown(true, cx);
        // The test data of a failed update carry the notice the core would give.
        #[cfg(feature = "fixtures")]
        if let Some(notice) = launch.fixture.as_deref().and_then(crate::fixtures::notice) {
            shell.notify(notice, cx);
        }
        if let Some(message) = device_error {
            shell.notify(Notice::error(message), cx);
        } else if let Some(message) = core.read(cx).start_error() {
            let message = format!("Il core non è partito: {message}");
            shell.notify(Notice::error(message), cx);
        }
        if let Some(link) = launch.deep_link {
            shell.handle_deep_link(link, cx);
        }
        shell
    }

    /// Handles a `psytify://` deep link from launch arguments or the single-instance Unix socket.
    pub fn handle_deep_link(&mut self, link: DeepLink, cx: &mut Context<Self>) {
        match link.clone() {
            DeepLink::Jam { code } => {
                self.core.read(cx).jam(JamCmd::Join { code, name: String::new() });
                self.show(Page::Jam, cx);
            }
            DeepLink::Playlist { handle, id } => self.open_linked_playlist(&handle, id, None, cx),
            DeepLink::PlaylistSlug { .. } => {
                // The playlist's name is in the link: the share site says which one it is, and the answer
                // (`CollabEvent::PlaylistResolved`) opens it.
                if let Some(command) = link.collab_command() {
                    self.core.read(cx).collab(command);
                    self.notify(Notice::info("Cerco la playlist…"), cx);
                }
            }
            DeepLink::Collab { .. } => {
                // Only a lookup (`collab_command` never joins): the question «Unirti a …?» opens when it
                // is back, and only its «Accetta» joins. No web page, argument or socket write can.
                if let Some(command) = link.collab_command() {
                    self.core.read(cx).collab(command);
                    self.notify(Notice::info("Cerco l'invito…"), cx);
                }
            }
            DeepLink::Listen { track_id, seek } => {
                let snapshot = self.core.read(cx).snapshot();
                if let Some(track) = find_track_in_snapshot(&snapshot, track_id) {
                    self.play_deep_link_track(track, seek, cx);
                    return;
                }
                let Some(rx) = self.core.read(cx).track(track_id) else {
                    self.notify(Notice::error("Core non disponibile per caricare il brano."), cx);
                    return;
                };
                self.notify(Notice::info("Caricamento brano…"), cx);
                cx.spawn(async move |this, cx| match rx.await {
                    Ok(Ok(track)) => {
                        let _ = this.update(cx, |shell, cx| shell.play_deep_link_track(track, seek, cx));
                    }
                    Ok(Err(err)) => {
                        let _ = this.update(cx, |shell, cx| {
                            shell.notify(Notice::error(format!("Brano non disponibile: {err}")), cx);
                        });
                    }
                    Err(_) => {
                        let _ = this.update(cx, |shell, cx| {
                            shell.notify(Notice::error("Richiesta brano annullata."), cx);
                        });
                    }
                })
                .detach();
            }
        }
    }

    fn play_deep_link_track(&mut self, track: Track, seek: DeepLinkSeek, cx: &mut Context<Self>) {
        // The core applies the point when the track has started.
        self.core.read(cx).playback(PlaybackCmd::PlayFrom { track: Box::new(track), seek });
    }

    /// What to do when the core publishes: notices and the mark. The views update by themselves.
    fn core_changed(
        &mut self,
        core: &Entity<CoreModel>,
        changed: Changed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let snapshot = core.read(cx).snapshot();
        // The core's first publication ends the intro's wait.
        if let Some(intro) = self.intro.as_mut() {
            intro.ready(std::time::Instant::now());
        }
        if changed.settings {
            let pref = ZoomPref::read(&snapshot.settings.ui);
            if pref != self.zoom_pref {
                self.zoom_pref = pref;
                self.apply_zoom(window, cx);
            }
            self.resync_panel_width(snapshot.settings.config.now_panel_width, cx);
        }
        if changed.playback || changed.connect {
            let playing =
                snapshot.playback.is_playing() || snapshot.connect.target.as_ref().is_some_and(|t| t.playing);
            if playing != self.playing {
                self.playing = playing;
                cx.notify();
            }
        }
        if (changed.playback || changed.dj)
            && self.sidebar.set_on_air(sidebar::OnAir::of(&snapshot.playback, &snapshot.dj))
        {
            cx.notify();
        }
        if changed.playback {
            let has_track = snapshot.playback.queue.current().is_some();
            if has_track != self.has_track {
                self.has_track = has_track;
                if has_track && self.panel.is_none() && !self.stage_open {
                    // The first track opens the deck, the desktop's player (D-016).
                    self.panel = Some(SidePanel::Now);
                    self.deck_auto = true;
                    self.sync_panels(cx);
                }
                cx.notify();
            }
            if self.stage_open && snapshot.playback.queue.current().is_none() {
                // Without a track the stage has nothing to show.
                self.set_focus(false, cx);
            }
            // A track with or without a clip moves the clip's place.
            #[cfg(feature = "video")]
            self.sync_panels(cx);
        }
        // The setting, or the server's video turning out unsuitable, changes what the lyrics areas show.
        #[cfg(feature = "video")]
        if changed.settings && !self.stage_open {
            self.stage_face = Face::saved(&snapshot.settings.ui);
        }
        #[cfg(feature = "video")]
        if changed.settings || changed.video {
            self.sync_panels(cx);
        }
        if changed.library
            && let Some(id) = self.pending_playlist
            && snapshot.library.playlists.iter().any(|playlist| playlist.id == id)
        {
            // The playlist just created is in the library: it is opened.
            self.pending_playlist = None;
            self.show(Page::Playlist(id), cx);
        }
        if changed.library && self.sidebar.take_library(Arc::clone(&snapshot.library)) {
            cx.notify();
        }
        if changed.spotify && self.sidebar.take_spotify(&snapshot.spotify.library) {
            cx.notify();
        }
        if changed.jam && self.sidebar.take_jam(&core.read(cx).jam_view()) {
            cx.notify();
        }
        if changed.library && snapshot.library.unread_news != self.unread_news {
            self.unread_news = snapshot.library.unread_news;
            cx.notify();
        }
        if changed.downloads {
            let busy = snapshot.downloads.busy_count();
            if busy != self.busy_downloads {
                self.busy_downloads = busy;
                cx.notify();
            }
            // The banner redraws itself if its row changes; `Shell` only when it appears or disappears.
            let line = update_line(core.read(cx).update_view(), Place::Banner);
            let shown = self.banner.update(cx, |banner, cx| banner.set(line, cx));
            if shown != self.banner_shown {
                self.banner_shown = shown;
                cx.notify();
            }
            if snapshot.downloads.events.iter().any(|raised| {
                raised.seq > self.update_restart_seq
                    && matches!(raised.event, psytify_core::snapshot::DownloadsEvent::UpdateRestarting)
            }) {
                if let Some(last) = snapshot.downloads.events.back() {
                    self.update_restart_seq = last.seq;
                }
                crate::life::quit(cx);
            }
        }
        if changed.social {
            self.social_changed(&core.read(cx).social_view(), cx);
        }
        if changed.catalog {
            let loading = snapshot.catalog.search.results.is_loading();
            self.search.update(cx, |field, cx| field.set_loading(loading, cx));
        }
        // The new events of each changed domain, in order: one system for all.
        let heard = self.seen.collect(&snapshot, changed);
        if heard.raise {
            window.activate_window();
        }
        for notice in heard.notices {
            self.notify(notice, cx);
        }
        if let Some(id) = heard.open_artist {
            // The official catalogue's artist asked for by the search is on the server: its page opens.
            self.show(Page::Artist(id), cx);
        }
        if let Some(url) = heard.copy_collab_invite.or(heard.copy_share_link) {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
        }
        if let Some((handle, id, local)) = heard.open_shared_playlist {
            // Same as the link with the id in it: one's own playlist opens editable.
            self.open_linked_playlist(&handle, id, local, cx);
        }
        if let Some(id) = heard.open_collab_playlist {
            self.show(Page::Playlist(id), cx);
        }
        if let Some(preview) = heard.ask_collab_invite {
            match preview.joined_as {
                // Already a member: nothing to ask.
                Some(local) => {
                    self.show(Page::Playlist(local), cx);
                    self.notify(Notice::info("Fai già parte di questa playlist."), cx);
                }
                None => self.open_dialog(DialogRequest::JoinCollab { preview }, window, cx),
            }
        }
    }

    /// The intro's frame now, `None` once it is over (or skipped). It asks for the next frame only at the next
    /// boundary, and starts the Home's enter when the shell begins to come in.
    fn intro_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<intro::Frame> {
        let now = std::time::Instant::now();
        let intro = self.intro.as_mut()?;
        let frame = intro.frame(now);
        if frame == intro::Frame::Done {
            self.intro = None;
            return None;
        }
        let start_home =
            matches!(frame, intro::Frame::Exit { .. } | intro::Frame::Fade { .. }) && !intro.entered;
        intro.entered |= start_home;
        intro.keep_going(now, window, cx);
        if start_home {
            self.home_page.update(cx, |page, cx| page.enter(true, cx));
        }
        Some(frame)
    }

    /// Any click or key during the drawing or the hold starts the intro's hand-off at once, quickly; once the
    /// hand-off runs the interface keeps the input (`false`).
    fn skip_intro(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(intro) = self.intro.as_mut() else { return false };
        if !intro.skip(std::time::Instant::now()) {
            return false;
        }
        cx.notify();
        true
    }

    /// The social view changed: the account in the bar, the number of requests and, once signed in,
    /// leaving the sign-in page.
    fn social_changed(&mut self, social: &SocialView, cx: &mut Context<Self>) {
        let chip = account_chip(&social.account);
        let handle = own_handle(social);
        let requests = incoming(social);
        let invites = social.jam_invites.len();
        let signed_in = matches!(chip, AccountChip::SignedIn { .. });
        if chip != self.account
            || handle != self.own_handle
            || requests != self.incoming
            || invites != self.invites
        {
            self.account = chip;
            self.own_handle = handle;
            self.incoming = requests;
            self.invites = invites;
            cx.notify();
        }
        // The sign-in page shows its confirmation first and asks to be left with `PageEvent::SignInDone`.
        if signed_in
            && self.history.current() == Page::SignIn
            && !self.sign_in_page.update(cx, |page, cx| page.celebrate(social, cx))
        {
            self.leave_sign_in(cx);
        }
    }

    /// Back to where the person was, or Home, and forget the sign-in page.
    fn leave_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.history.current() != Page::SignIn {
            return;
        }
        if self.history.can_back() {
            self.go_back(cx);
        } else {
            self.show(Page::Home, cx);
        }
        self.history.forget(|page| page == Page::SignIn);
    }

    /// Opens a playlist named by a link: the person's own copy (`local`, or the same id) when it is in the
    /// library, the read-only view of `handle`'s playlist otherwise.
    fn open_linked_playlist(
        &mut self,
        handle: &str,
        id: uuid::Uuid,
        local: Option<uuid::Uuid>,
        cx: &mut Context<Self>,
    ) {
        let snapshot = self.core.read(cx).snapshot();
        let own = local
            .into_iter()
            .chain([id])
            .find(|candidate| snapshot.library.playlists.iter().any(|p| p.id == *candidate));
        match own {
            Some(own) => self.show(Page::Playlist(own), cx),
            None => self.open_person(handle, Some(id), cx),
        }
    }

    /// Opens the profile of `handle` (its name stays in `people` while the history names it).
    fn open_person(&mut self, handle: &str, playlist: Option<uuid::Uuid>, cx: &mut Context<Self>) {
        let key = PersonKey::of(handle);
        self.people.insert(key, handle.to_owned());
        let page = match playlist {
            Some(id) => Page::FriendPlaylist(key, id),
            None => Page::Profile(key),
        };
        self.show(page, cx);
        if self.people.len() > SOURCE_PAGES {
            let kept: std::collections::HashSet<PersonKey> = self
                .history
                .pages()
                .filter_map(|page| match page {
                    Page::Profile(key) | Page::FriendPlaylist(key, _) => Some(key),
                    _ => None,
                })
                .collect();
            self.people.retain(|key, _| kept.contains(key));
        }
    }

    /// A click on the account in the bar: sign-in, or one's own profile (without a username: Amici, which
    /// asks to choose one).
    fn account_clicked(&mut self, cx: &mut Context<Self>) {
        match (&self.account, self.own_handle.clone()) {
            (AccountChip::SignedOut, _) => self.show(Page::SignIn, cx),
            (AccountChip::SignedIn { .. }, Some(handle)) => self.open_person(&handle, None, cx),
            (AccountChip::SignedIn { .. }, None) => self.show(Page::Friends, cx),
            (AccountChip::Hidden | AccountChip::Working, _) => {}
        }
    }

    /// Queues a notice; if the display is empty it shows it at once and arms the timer.
    fn notify(&mut self, notice: Notice, cx: &mut Context<Self>) {
        if self.toasts.push(notice) == Pushed::Shown {
            self.hold_toast(cx);
            cx.notify();
        }
    }

    /// The timer of the notice on the display: `TOAST_HOLD_MS`, then it moves to the next or leaves the
    /// display empty. There is only one at a time, and only while a notice is shown.
    fn hold_toast(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(u64::from(TOAST_HOLD_MS))).await;
            let _ = this.update(cx, |this, cx| {
                if this.toasts.expire() {
                    this.hold_toast(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens a page (and puts it in the history). Nothing if it is already that one.
    /// A page that opens closes the immersive view, which would cover it.
    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.sidebar.overlay {
            // Choosing a page closes the sidebar laid over the canvas.
            self.sidebar.overlay = false;
            cx.notify();
        }
        if self.history.go(page) {
            self.set_focus(false, cx);
            self.page_shown(true, cx);
        }
    }

    /// Ctrl+B and the title bar button: expanded or rail; under `BP_RAIL` the expanded sidebar over the canvas.
    fn toggle_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if to_dp(window.viewport_size().width) < BP_RAIL {
            self.sidebar.overlay = !self.sidebar.overlay;
        } else {
            self.sidebar.prefs.mode = match self.sidebar.prefs.mode {
                SidebarMode::Expanded => SidebarMode::Rail,
                SidebarMode::Rail => SidebarMode::Expanded,
            };
            self.core
                .read(cx)
                .settings(psytify_core::command::SettingsCmd::SaveUiPrefs(self.sidebar.prefs.prefs()));
        }
        cx.notify();
    }

    /// The right edge is being dragged to `x` (window dp).
    fn drag_sidebar(&mut self, x: f32, cx: &mut Context<Self>) {
        if let Some((start_x, start_w)) = self.sidebar.drag {
            let width = sidebar::clamp_width(start_w + x - start_x);
            if width != self.sidebar.prefs.width {
                self.sidebar.prefs.width = width;
                cx.notify();
            }
        }
    }

    /// The drag ends: the width is saved.
    fn end_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        if self.sidebar.drag.take().is_some() {
            self.core
                .read(cx)
                .settings(psytify_core::command::SettingsCmd::SaveUiPrefs(self.sidebar.prefs.prefs()));
            cx.notify();
        }
    }

    /// Computes the right panel's target width in dp, its limits and whether it docks beside the page.
    fn right_panel_width(&self, window_w: f32, sidebar_flow: f32) -> PanelFit {
        let default_w =
            psytify_design::m3::space::now_panel_width(window_w).clamp(DOCK_FLOOR_W, PANEL_AUTO_MAX);
        let desired = self.now_panel_width.unwrap_or(default_w);
        let tab = self.panel.unwrap_or(self.panel_last);
        let (min, max, docked) = panel_bounds(window_w, sidebar_flow, tab != SidePanel::Now, desired);
        PanelFit { width: now_panel::clamp_between(desired, min, max) + PANEL_GAP, min, max, docked }
    }

    /// The right panel's left edge is being dragged to `x` (window dp).
    fn drag_panel(&mut self, x: f32, cx: &mut Context<Self>) {
        if let Some((start_x, start_w)) = self.panel_drag {
            self.set_panel_width(start_w + (start_x - x), cx);
        }
    }

    /// Sets the right panel to `width` dp within the limits of the last draw; the same clamp as the shown width.
    fn set_panel_width(&mut self, width: f32, cx: &mut Context<Self>) {
        let (min, max) = self.panel_limits;
        let width = now_panel::clamp_between(width, min, max);
        if self.now_panel_width != Some(width) {
            self.now_panel_width = Some(width);
            self.now_panel.update(cx, |panel, cx| panel.set_panel_width(width, cx));
            cx.notify();
        }
    }

    /// The right panel drag ends: the width is persisted in `config.json`.
    fn end_panel_drag(&mut self, cx: &mut Context<Self>) {
        if self.panel_drag.take().is_some() {
            self.store_panel_width(cx);
            cx.notify();
        }
    }

    /// Double click on the handle: the panel goes back to its automatic width.
    fn reset_panel_width(&mut self, cx: &mut Context<Self>) {
        self.panel_drag = None;
        self.now_panel_width = None;
        self.store_panel_width(cx);
        cx.notify();
    }

    /// Asks the core to keep the panel's width, and remembers that it was asked.
    fn store_panel_width(&mut self, cx: &mut Context<Self>) {
        let core = self.core.read(cx);
        let mut config = (*core.snapshot().settings.config).clone();
        config.now_panel_width = self.now_panel_width;
        core.settings(psytify_core::command::SettingsCmd::Store(Box::new(config)));
        self.panel_store = Some((self.now_panel_width, std::time::Instant::now()));
    }

    /// The stored width as the core publishes it. While a drag is on, or a store of ours is not yet reflected
    /// (a snapshot from before it would put the old width back), the shell keeps its own.
    fn resync_panel_width(&mut self, stored: Option<f32>, cx: &mut Context<Self>) {
        if let Some((sent, at)) = self.panel_store {
            if sent == stored || at.elapsed() > PANEL_STORE_GRACE {
                self.panel_store = None;
            } else {
                return;
            }
        }
        if self.panel_drag.is_none() && self.now_panel_width != stored {
            self.now_panel_width = stored;
            cx.notify();
        }
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.history.back().is_some() {
            self.set_focus(false, cx);
            self.page_shown(false, cx);
        }
    }

    /// A sub-page's back: «Indietro» when the parent is the page behind (no loop in the history), else the
    /// parent opens as a new page.
    fn go_up(&mut self, parent: Page, cx: &mut Context<Self>) {
        if self.history.previous() == Some(parent) {
            self.go_back(cx);
        } else {
            self.show(parent, cx);
        }
    }

    fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.history.forward().is_some() {
            self.set_focus(false, cx);
            self.page_shown(false, cx);
        }
    }

    /// The current page changed: the view of that kind takes its object (and asks the core for it
    /// if there is none), and the root redraws.
    /// `rise`: the page enter rises (a new page), not on Back and Forward.
    fn page_shown(&mut self, rise: bool, cx: &mut Context<Self>) {
        let current = self.history.current();
        if self.shown == Page::News && current != Page::News {
            // Leaving «Novità» counts what was there as seen.
            self.core.read(cx).library(LibraryCmd::MarkNewsSeen);
        }
        if self.shown == Page::Wrapped && current != Page::Wrapped {
            self.wrapped_page.update(cx, |page, _| page.leave());
        }
        self.shown = current;
        match current {
            Page::Liked => self.collection_page.update(cx, |page, cx| page.show(Collection::Liked, cx)),
            Page::Playlist(id) => {
                self.collection_page.update(cx, |page, cx| page.show(Collection::Playlist(id), cx));
            }
            Page::Album(id) => self.album_page.update(cx, |page, cx| page.show(id, cx)),
            Page::Home => self.home_page.update(cx, |page, cx| {
                page.show(cx);
                page.enter(rise, cx);
            }),
            Page::News => self.news_page.update(cx, |page, cx| page.show(cx)),
            Page::Artist(id) => self.artist_page.update(cx, |page, cx| page.show(id, cx)),
            Page::Source(key) => {
                if let Some(playlist) = self.sources.get(&key).cloned() {
                    self.source_page.update(cx, |page, cx| page.show(playlist, cx));
                }
            }
            Page::SignIn => self.sign_in_page.update(cx, |page, cx| page.show(cx)),
            Page::Friends => self.friends_page.update(cx, |page, cx| page.show(cx)),
            Page::Profile(key) => {
                if let Some(handle) = self.people.get(&key).cloned() {
                    self.profile_page.update(cx, |page, cx| page.show(&handle, cx));
                }
            }
            Page::FriendPlaylist(key, id) => {
                if let Some(handle) = self.people.get(&key).cloned() {
                    self.collection_page.update(cx, |page, cx| page.show_public(&handle, id, cx));
                }
            }
            Page::Settings(section) => self.settings_page.update(cx, |page, cx| page.show(section, cx)),
            Page::Mix(ix) => self.mixes_page.update(cx, |page, cx| page.show_mix(ix, cx)),
            Page::Search | Page::Library | Page::Downloads | Page::Jam | Page::Dj | Page::Wrapped => {}
        }
        self.enter_page(current, rise, cx);
        self.sync_world(cx);
        cx.notify();
    }

    /// The cover whose world the window should be in: the song's in full screen, the record's on its page. `None`
    /// is home. A mix has a world without asking its pictures ([`Shell::sync_world`]).
    fn world_cover(&self, cx: &App) -> Option<SharedString> {
        if self.stage_open {
            let snapshot = self.core.read(cx).snapshot();
            let track = snapshot.playback.queue.current()?;
            return track.cover_url.clone().map(Into::into);
        }
        match self.history.current() {
            Page::Album(_) => self.album_page.read(cx).art_url(),
            Page::Artist(_) => self.artist_page.read(cx).art_url(),
            Page::Playlist(_) | Page::FriendPlaylist(..) => self.collection_page.read(cx).art_url(),
            Page::Source(_) => self.source_page.read(cx).art_url(),
            _ => None,
        }
    }

    /// Takes the window into the world of what it shows. Every view redraws when it changes. A cover that has not
    /// arrived yet leaves the window where it is: it asks again when it does.
    fn sync_world(&mut self, cx: &mut Context<Self>) {
        let story = !self.stage_open && matches!(self.history.current(), Page::Wrapped);
        // By day the song's world fills the full screen; by night it is in the lamp's pool.
        let day = crate::world::light() == psytify_design::identity::world::Light::Day;
        let lit = crate::world::show_full(story || (self.stage_open && day));
        let printed = match self.history.current() {
            Page::Source(_) if !self.stage_open => self.source_page.read(cx).printed_world(),
            _ => None,
        };
        let wanted = match self.world_cover(cx) {
            _ if printed.is_some() => printed,
            _ if story => {
                let (report, slide) = self.wrapped_page.read(cx).on_page();
                Some(wrapped_page::world_of(&report, slide, cx))
            }
            // Until its cover is here the page stays in the world the listener comes from.
            Some(url) => match crate::covers::Covers::world(&url, cx) {
                Some(world) => Some(world),
                None => Some(crate::world::current_ix()),
            },
            None if !self.stage_open && matches!(self.history.current(), Page::Mix(_)) => {
                let (mixes, selected) = self.mixes_page.read(cx).on_page();
                selected.and_then(|ix| mixes_page::mix_worlds(&mixes, cx).get(ix).copied())
            }
            None => None,
        };
        if crate::world::enter(wanted) || lit {
            // Also while drawing (a cover that has just arrived): the refresh waits for the draw to end.
            cx.defer(|cx| cx.refresh_windows());
        }
    }

    /// The page enter (desktop v2 §3) of the view that shows `page` (the Home starts its own above).
    fn enter_page(&mut self, page: Page, rise: bool, cx: &mut Context<Self>) {
        match page {
            Page::Album(_) => self.album_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Liked | Page::Playlist(_) | Page::FriendPlaylist(..) => {
                self.collection_page.update(cx, |page, cx| page.enter(rise, cx));
            }
            Page::Artist(_) => self.artist_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Source(_) => self.source_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::News => self.news_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Search => self.search_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Library => self.library_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Downloads => self.downloads_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Friends => self.friends_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Profile(_) => self.profile_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Jam => self.jam_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Dj => self.dj_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Mix(_) => self.mixes_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Wrapped => self.wrapped_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Settings(_) => self.settings_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::SignIn => self.sign_in_page.update(cx, |page, cx| page.enter(rise, cx)),
            Page::Home => {}
        }
    }

    /// Opens the page of an external tab; the tabs the history no longer names are dropped.
    fn open_source(&mut self, playlist: SourcePlaylist, cx: &mut Context<Self>) {
        let key = SourceKey::of(playlist.source, &playlist.id);
        self.sources.insert(key, playlist);
        self.show(Page::Source(key), cx);
        if self.sources.len() > SOURCE_PAGES {
            let kept: std::collections::HashSet<SourceKey> = self
                .history
                .pages()
                .filter_map(|page| if let Page::Source(key) = page { Some(key) } else { None })
                .collect();
            self.sources.retain(|key, _| kept.contains(key));
        }
    }

    /// The «Altro» menu of a track, at the click.
    fn open_track_menu(&mut self, menu: &TrackMenu, cx: &mut Context<Self>) {
        let library = Arc::clone(&self.core.read(cx).snapshot().library);
        let playlists = playlist_items(&library.playlists);
        let liked = library.liked.iter().any(|track| track.id == menu.track.id);
        let following = library.followed.iter().any(|artist| artist.id == menu.track.artist.id);
        let excluded_taste = library.excluded_taste_tracks.contains(&menu.track.id);
        let downloads = DownloadItems::of(&menu.track, &self.core.read(cx).snapshot().downloads);
        self.menu_exit.cancel();
        self.menu = Some(OpenMenu {
            at: menu.at,
            kind: OpenMenuKind::Track {
                menu: Box::new(menu.clone()),
                level: MenuLevel::Main,
                playlists,
                liked,
                following,
                excluded_taste,
                downloads,
            },
        });
        cx.notify();
    }

    /// Quick-actions menu of an artist, album, or playlist, at the click.
    fn open_context_menu(&mut self, menu: &ContextMenu, cx: &mut Context<Self>) {
        let library = Arc::clone(&self.core.read(cx).snapshot().library);
        let saved = match &menu.kind {
            ContextMenuKind::ServerAlbum { album } => {
                library.saved_albums.iter().any(|known| known.id == album.id)
            }
            _ => false,
        };
        let following = match &menu.kind {
            ContextMenuKind::ServerArtist { id, .. } => library.followed.iter().any(|known| known.id == *id),
            _ => false,
        };
        let excluded_taste = match &menu.kind {
            ContextMenuKind::LibraryPlaylist { id, .. } => library.is_playlist_taste_excluded(*id),
            _ => false,
        };
        self.menu_exit.cancel();
        self.menu = Some(OpenMenu {
            at: menu.at,
            kind: OpenMenuKind::Context { menu: Box::new(menu.clone()), saved, following, excluded_taste },
        });
        cx.notify();
    }

    /// A page asks to open another one or a dialog.
    fn page_event(&mut self, event: &PageEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PageEvent::Open(Page::Search) => self.focus_search(window, cx),
            PageEvent::Open(page) => self.show(*page, cx),
            PageEvent::Dialog(request) => self.open_dialog(request.clone(), window, cx),
            PageEvent::TrackMenu(menu) => {
                self.open_track_menu(menu, cx);
            }
            PageEvent::ContextMenu(menu) => {
                self.open_context_menu(menu, cx);
            }
            PageEvent::SignInDone => self.leave_sign_in(cx),
            PageEvent::OpenSource(playlist) => self.open_source((**playlist).clone(), cx),
            PageEvent::SaveSource => {
                // The playlist opens when the core publishes it; if it does not create it (empty, library full)
                // the identifier never appears.
                let id = uuid::Uuid::new_v4();
                self.pending_playlist = Some(id);
                self.core.read(cx).external(ExternalCmd::SavePlaylist { id });
            }
            PageEvent::ToggleSaveAlbum(album) => self.toggle_save_album((**album).clone(), cx),
            PageEvent::ToggleFollow(artist) => self.toggle_follow((**artist).clone(), cx),
            PageEvent::Search(text) => {
                self.search.update(cx, |field, cx| field.set_text(text.clone(), cx));
                self.core.read(cx).catalog(CatalogCmd::Search(text.to_string()));
                self.focus_search(window, cx);
            }
            PageEvent::Notice(notice) => self.notify(notice.clone(), cx),
            PageEvent::ImportLink(url) => self.import_link(url.clone(), cx),
            PageEvent::PlayVideoLink(url) => self.play_video_link(url.clone(), cx),
            PageEvent::OpenProfile(handle) => self.open_person(handle, None, cx),
            PageEvent::OpenAccountSettings => self.show(Page::Settings(Some(nav::Section::Account)), cx),
            PageEvent::Up(page) => self.go_up(*page, cx),
            PageEvent::Close => {
                if self.history.previous().is_some() {
                    self.go_back(cx);
                } else {
                    self.show(Page::Home, cx);
                }
            }
            PageEvent::OpenFriendPlaylist { handle, id } => self.open_person(handle, Some(*id), cx),
        }
    }

    /// Saves an album or removes it, with its notice.
    fn toggle_save_album(&mut self, album: SavedAlbum, cx: &mut Context<Self>) {
        let saved =
            self.core.read(cx).snapshot().library.saved_albums.iter().any(|known| known.id == album.id);
        let notice = if saved {
            format!("«{}» tolto dalla libreria", album.title)
        } else {
            format!("«{}» è nella tua libreria", album.title)
        };
        self.core.read(cx).library(LibraryCmd::ToggleSaveAlbum(album));
        self.notify(Notice::info(notice), cx);
    }

    /// Follows an artist or stops, with its notice.
    fn toggle_follow(&mut self, artist: FollowedArtist, cx: &mut Context<Self>) {
        let following =
            self.core.read(cx).snapshot().library.followed.iter().any(|known| known.id == artist.id);
        let notice = if following {
            format!("Non segui più {}", artist.name)
        } else {
            format!("Segui {}: le sue nuove uscite compaiono in Novità", artist.name)
        };
        self.core.read(cx).library(LibraryCmd::ToggleFollow(artist));
        self.notify(Notice::info(notice), cx);
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.menu.take() {
            self.menu_exit.start(open, crate::motion::reduced(cx), std::time::Instant::now());
            cx.notify();
        }
    }

    /// An entry of the «Altro» menu: the command to the core, the notice where it is given.
    fn menu_choice(&mut self, choice: MenuChoice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.menu.as_mut() else { return };
        let OpenMenuKind::Track { level, .. } = &mut open.kind else { return };
        match choice {
            MenuChoice::ShowPlaylists | MenuChoice::ShowQualities => {
                *level = match choice {
                    MenuChoice::ShowPlaylists => MenuLevel::Playlists,
                    _ => MenuLevel::Qualities,
                };
                cx.notify();
                return;
            }
            _ => {}
        }
        let Some(open) = self.menu.take() else { return };
        let menu = match &open.kind {
            OpenMenuKind::Track { menu, .. } => (**menu).clone(),
            OpenMenuKind::Context { .. } => return,
        };
        self.menu_exit.start(open, crate::motion::reduced(cx), std::time::Instant::now());
        cx.notify();
        let snapshot = self.core.read(cx).snapshot();
        if let Some(notice) = choice_notice(choice, &menu.track, &snapshot.library.playlists) {
            self.notify(notice, cx);
        }
        let core = self.core.read(cx);
        match choice {
            MenuChoice::Play => {
                core.playback(PlaybackCmd::Play { tracks: Arc::from(vec![menu.track]), start: 0 })
            }
            MenuChoice::PlayNext => core.playback(PlaybackCmd::EnqueueNext(Box::new(menu.track))),
            MenuChoice::Enqueue => core.playback(PlaybackCmd::Enqueue(Box::new(menu.track))),
            MenuChoice::ToggleLike => core.library(LibraryCmd::ToggleLike(menu.track)),
            MenuChoice::AddTo(id) => core.library(LibraryCmd::AddToPlaylist { id, track: menu.track }),
            MenuChoice::RemoveFromPlaylist => {
                if let Some((id, index)) = menu.from_playlist {
                    core.library(LibraryCmd::RemoveFromPlaylist { id, index });
                }
            }
            MenuChoice::NewPlaylist => {
                self.open_dialog(DialogRequest::NewPlaylist { seed: vec![menu.track] }, window, cx)
            }
            MenuChoice::Radio => core.playback(PlaybackCmd::StartRadio(Box::new(menu.track))),
            MenuChoice::GoToArtist => self.show(Page::Artist(menu.track.artist.id), cx),
            MenuChoice::GoToAlbum => {
                if let Some(album) = &menu.track.album {
                    self.show(Page::Album(album.id), cx);
                }
            }
            MenuChoice::ToggleFollow => {
                let artist = FollowedArtist {
                    id: menu.track.artist.id,
                    name: menu.track.artist.name.clone(),
                    cover_url: menu.track.cover_url.clone(),
                };
                self.toggle_follow(artist, cx);
            }
            MenuChoice::ToggleExcludeTaste => {
                let excluded = snapshot.library.excluded_taste_tracks.contains(&menu.track.id);
                core.library(LibraryCmd::ToggleExcludeTrack(menu.track.id));
                let notice = if excluded {
                    format!("«{}» incluso nel profilo dei gusti", menu.track.title)
                } else {
                    format!("«{}» escluso dal profilo dei gusti", menu.track.title)
                };
                self.notify(Notice::info(notice), cx);
            }
            MenuChoice::Copy => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_text(&menu.track)))
            }
            MenuChoice::Download => core.downloads(DownloadsCmd::Download(Box::new(menu.track))),
            MenuChoice::DownloadAs(quality) => {
                core.downloads(DownloadsCmd::DownloadAs(Box::new(menu.track), quality))
            }
            MenuChoice::RemoveDownload => core.downloads(DownloadsCmd::Remove(menu.track.id)),
            MenuChoice::ShowPlaylists | MenuChoice::ShowQualities => {}
        }
    }

    /// Copies `text` to the clipboard and shows the standard confirmation notice.
    fn copy_text_with_notice(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.notify(Notice::info("Copiato negli appunti"), cx);
    }

    /// Runs an action from an artist, album, or playlist context menu and closes the menu.
    fn run_context_action(
        &mut self,
        action: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_menu(cx);
        action(self, window, cx);
    }

    /// The panel of the open menu.
    fn menu_panel(&self, open: &OpenMenu, cx: &mut Context<Self>) -> MenuPanel {
        match &open.kind {
            OpenMenuKind::Track { menu, level, playlists, liked, following, excluded_taste, downloads } => {
                self.track_menu_panel(
                    menu,
                    TrackMenuState {
                        level: *level,
                        playlists,
                        liked: *liked,
                        following: *following,
                        excluded_taste: *excluded_taste,
                        downloads: *downloads,
                    },
                    cx,
                )
            }
            OpenMenuKind::Context { menu, saved, following, excluded_taste } => {
                self.context_menu_panel(menu, *saved, *following, *excluded_taste, cx)
            }
        }
    }

    fn context_menu_panel(
        &self,
        open: &ContextMenu,
        saved: bool,
        following: bool,
        excluded_taste: bool,
        cx: &mut Context<Self>,
    ) -> MenuPanel {
        type ContextAction = Box<dyn Fn(&mut Shell, &mut Window, &mut Context<Shell>)>;
        let item = |id: &'static str, label: &'static str, icon: &'static str, action: ContextAction| {
            MenuItem::new(id, label).icon(icon).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    this.close_menu(cx);
                    action(this, window, cx);
                },
            ))
        };
        match &open.kind {
            ContextMenuKind::ServerArtist { id, name, cover_url } => {
                let id = *id;
                let artist_name = name.clone();
                let copy_name = name.clone();
                let cover_url = cover_url.clone();
                let (follow_label, follow_icon) = follow_item(following);
                MenuPanel::new()
                    .item(item(
                        "ctx-open-artist",
                        "Apri artista",
                        sprite::ICON_ACCOUNT,
                        Box::new(move |this, _, cx| this.show(Page::Artist(id), cx)),
                    ))
                    .item(item(
                        "ctx-follow-artist",
                        follow_label,
                        follow_icon,
                        Box::new(move |this, _, cx| {
                            this.toggle_follow(
                                FollowedArtist {
                                    id,
                                    name: artist_name.clone(),
                                    cover_url: cover_url.clone(),
                                },
                                cx,
                            );
                        }),
                    ))
                    .separator()
                    .item(item(
                        "ctx-copy-artist",
                        "Copia nome artista",
                        sprite::ICON_COPY,
                        Box::new(move |this, _, cx| this.copy_text_with_notice(copy_name.clone(), cx)),
                    ))
            }
            ContextMenuKind::OfficialArtist { meta_id, name } => {
                let meta_id = *meta_id;
                let copy_name = name.clone();
                MenuPanel::new()
                    .item(item(
                        "ctx-open-meta-artist",
                        "Apri artista",
                        sprite::ICON_ACCOUNT,
                        Box::new(move |this, _, cx| {
                            this.core.read(cx).catalog(CatalogCmd::OpenMetaArtist(meta_id));
                        }),
                    ))
                    .separator()
                    .item(item(
                        "ctx-copy-artist",
                        "Copia nome artista",
                        sprite::ICON_COPY,
                        Box::new(move |this, _, cx| this.copy_text_with_notice(copy_name.clone(), cx)),
                    ))
            }
            ContextMenuKind::ServerAlbum { album } => {
                let id = album.id;
                let album_save = album.clone();
                let copy_title = album.title.clone();
                let (save_label, save_icon) = if saved {
                    ("Rimuovi dalla libreria", sprite::ICON_HEART_FILL)
                } else {
                    ("Salva nella libreria", sprite::ICON_HEART)
                };
                MenuPanel::new()
                    .item(item(
                        "ctx-open-album",
                        "Apri album",
                        sprite::ICON_LIBRARY,
                        Box::new(move |this, _, cx| this.show(Page::Album(id), cx)),
                    ))
                    .item(item(
                        "ctx-save-album",
                        save_label,
                        save_icon,
                        Box::new(move |this, _, cx| this.toggle_save_album(album_save.clone(), cx)),
                    ))
                    .separator()
                    .item(item(
                        "ctx-copy-title",
                        "Copia titolo",
                        sprite::ICON_COPY,
                        Box::new(move |this, _, cx| this.copy_text_with_notice(copy_title.clone(), cx)),
                    ))
            }
            ContextMenuKind::OfficialRelease { playlist } => {
                let is_playlist = playlist.kind == "playlist";
                let open_label = if is_playlist { "Apri playlist" } else { "Apri album" };
                let open_icon = if is_playlist { sprite::ICON_LIST } else { sprite::ICON_LIBRARY };
                let open_playlist = playlist.clone();
                let copy_title = playlist.title.clone();
                MenuPanel::new()
                    .item(item(
                        "ctx-open-release",
                        open_label,
                        open_icon,
                        Box::new(move |this, _, cx| this.open_source(open_playlist.clone(), cx)),
                    ))
                    .separator()
                    .item(item(
                        "ctx-copy-title",
                        "Copia titolo",
                        sprite::ICON_COPY,
                        Box::new(move |this, _, cx| this.copy_text_with_notice(copy_title.clone(), cx)),
                    ))
            }
            ContextMenuKind::LibraryPlaylist { id, name } => {
                let id = *id;
                let rename_name = name.clone();
                let delete_name = name.clone();
                let taste_name = name.clone();
                let copy_title = name.clone();
                let (image_name, remove_name) = (name.clone(), name.clone());
                let has_cover = self
                    .core
                    .read(cx)
                    .snapshot()
                    .library
                    .playlists
                    .iter()
                    .any(|playlist| playlist.id == id && playlist.cover.is_some());
                let (taste_label, taste_icon) = exclude_taste_item(excluded_taste);
                let mut panel = MenuPanel::new();
                if self.history.current() != Page::Playlist(id) {
                    panel = panel.item(item(
                        "ctx-open-playlist",
                        "Apri playlist",
                        sprite::ICON_LIST,
                        Box::new(move |this, _, cx| this.show(Page::Playlist(id), cx)),
                    ));
                }
                panel = panel.item(item(
                    "ctx-image-playlist",
                    "Cambia immagine…",
                    crate::md::icons::ICON_IMAGE_ADD,
                    Box::new(move |this, _, cx| {
                        this.collection_page
                            .update(cx, |page, cx| page.pick_cover(id, image_name.clone(), cx));
                    }),
                ));
                if has_cover {
                    panel = panel.item(item(
                        "ctx-image-off-playlist",
                        "Rimuovi immagine",
                        crate::md::icons::ICON_IMAGE_OFF,
                        Box::new(move |this, window, cx| {
                            this.open_dialog(
                                DialogRequest::RemoveCover { id, name: remove_name.clone() },
                                window,
                                cx,
                            );
                        }),
                    ));
                }
                panel
                    .item(item(
                        "ctx-rename-playlist",
                        "Rinomina",
                        sprite::ICON_EDIT,
                        Box::new(move |this, window, cx| {
                            this.open_dialog(
                                DialogRequest::Rename { id, name: rename_name.clone() },
                                window,
                                cx,
                            );
                        }),
                    ))
                    .item(item(
                        "ctx-exclude-taste-playlist",
                        taste_label,
                        taste_icon,
                        Box::new(move |this, _, cx| {
                            this.core.read(cx).library(LibraryCmd::ToggleExcludePlaylist(id));
                            let notice = if excluded_taste {
                                format!("«{taste_name}» inclusa nel profilo dei gusti")
                            } else {
                                format!("«{taste_name}» esclusa dal profilo dei gusti")
                            };
                            this.notify(Notice::info(notice), cx);
                        }),
                    ))
                    .item(
                        MenuItem::new("ctx-delete-playlist", "Elimina la playlist")
                            .icon(sprite::ICON_TRASH)
                            .destructive(true)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                let name = delete_name.clone();
                                this.run_context_action(
                                    move |this, window, cx| {
                                        this.open_dialog(DialogRequest::Delete { id, name }, window, cx);
                                    },
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .separator()
                    .item(item(
                        "ctx-copy-title",
                        "Copia titolo",
                        sprite::ICON_COPY,
                        Box::new(move |this, _, cx| this.copy_text_with_notice(copy_title.clone(), cx)),
                    ))
            }
            ContextMenuKind::PersonalMix { ix } => {
                let ix = *ix;
                MenuPanel::new()
                    .item(item(
                        "ctx-open-mix",
                        "Apri mix",
                        sprite::ICON_LIST,
                        Box::new(move |this, _, cx| this.show(Page::Mix(ix), cx)),
                    ))
                    .item(item(
                        "ctx-play-mix",
                        "Riproduci",
                        sprite::ICON_PLAY,
                        Box::new(move |this, _, cx| {
                            if let Some(mix) = this.core.read(cx).snapshot().mixes.get(ix) {
                                this.core.read(cx).playback(PlaybackCmd::Play {
                                    tracks: Arc::clone(&mix.tracks),
                                    start: 0,
                                });
                            }
                        }),
                    ))
                    .item(item(
                        "ctx-shuffle-mix",
                        "Riproduci in ordine casuale",
                        sprite::ICON_SHUFFLE,
                        Box::new(move |this, _, cx| {
                            if let Some(mix) = this.core.read(cx).snapshot().mixes.get(ix) {
                                this.core
                                    .read(cx)
                                    .playback(PlaybackCmd::ShufflePlay(Arc::clone(&mix.tracks)));
                            }
                        }),
                    ))
                    .separator()
                    .item(item(
                        "ctx-save-mix",
                        "Salva come playlist",
                        sprite::ICON_PLUS,
                        Box::new(move |this, _, cx| {
                            let snapshot = this.core.read(cx).snapshot();
                            if let Some(mix) = snapshot.mixes.get(ix) {
                                this.core.read(cx).library(LibraryCmd::CreatePlaylist {
                                    id: uuid::Uuid::new_v4(),
                                    name: mix.title.clone(),
                                    tracks: mix.tracks.to_vec(),
                                    pending: Vec::new(),
                                });
                                this.notify(
                                    Notice::info(format!("Mix salvato come playlist «{}».", mix.title)),
                                    cx,
                                );
                            }
                        }),
                    ))
            }
            ContextMenuKind::LikedPlaylist => MenuPanel::new()
                .item(item(
                    "ctx-open-liked",
                    "Apri playlist",
                    sprite::ICON_LIST,
                    Box::new(|this, _, cx| this.show(Page::Liked, cx)),
                ))
                .separator()
                .item(item(
                    "ctx-copy-title",
                    "Copia titolo",
                    sprite::ICON_COPY,
                    Box::new(|this, _, cx| {
                        this.copy_text_with_notice("Brani che ti piacciono".to_owned(), cx)
                    }),
                )),
        }
    }

    fn track_menu_panel(
        &self,
        menu: &TrackMenu,
        state: TrackMenuState<'_>,
        cx: &mut Context<Self>,
    ) -> MenuPanel {
        // The main panel is always the same: the playlists and qualities open in a side panel
        // ([`Self::track_side_panel`]).
        let TrackMenuState { liked, following, excluded_taste, downloads, .. } = state;
        let choose = |id: &'static str, label: &'static str, icon: &'static str, choice: MenuChoice| {
            MenuItem::new(id, label).icon(icon).on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.menu_choice(choice, window, cx)),
            )
        };
        {
            {
                let (like, like_icon) = like_item(liked);
                use psytify_core::locale::{S, t};
                let mut panel = MenuPanel::new()
                    .item(choose("menu-play", t(S::menu_play), sprite::ICON_PLAY, MenuChoice::Play))
                    .item(choose("menu-next", t(S::menu_play_next), sprite::ICON_NEXT, MenuChoice::PlayNext))
                    .item(choose("menu-queue", t(S::menu_enqueue), sprite::ICON_QUEUE, MenuChoice::Enqueue))
                    .item(choose("menu-radio", t(S::menu_radio), sprite::ICON_RADIO, MenuChoice::Radio))
                    .separator()
                    .item(choose("menu-like", like, like_icon, MenuChoice::ToggleLike))
                    .item(
                        choose(
                            "menu-lists",
                            t(S::menu_add_playlist),
                            sprite::ICON_LIST,
                            MenuChoice::ShowPlaylists,
                        )
                        .submenu(true),
                    );
                if menu.from_playlist.is_some() {
                    panel = panel.item(
                        choose(
                            "menu-remove",
                            t(S::menu_remove_playlist),
                            sprite::ICON_TRASH,
                            MenuChoice::RemoveFromPlaylist,
                        )
                        .destructive(true),
                    );
                }
                panel = panel.separator().item(choose(
                    "menu-artist",
                    t(S::menu_go_artist),
                    sprite::ICON_ACCOUNT,
                    MenuChoice::GoToArtist,
                ));
                if menu.track.album.is_some() {
                    panel = panel.item(choose(
                        "menu-album",
                        t(S::menu_go_album),
                        sprite::ICON_LIBRARY,
                        MenuChoice::GoToAlbum,
                    ));
                }
                let (follow, follow_icon) = follow_item(following);
                let (taste_label, taste_icon) = exclude_taste_item(excluded_taste);
                panel = panel
                    .item(choose("menu-follow", follow, follow_icon, MenuChoice::ToggleFollow))
                    .item(choose(
                        "menu-exclude-taste",
                        taste_label,
                        taste_icon,
                        MenuChoice::ToggleExcludeTaste,
                    ))
                    .item(choose("menu-copy", t(S::menu_copy), sprite::ICON_COPY, MenuChoice::Copy));
                // Downloads after «Copia».
                if downloads.offer || downloads.remove {
                    panel = panel.separator();
                }
                if downloads.offer {
                    let label = download_label(downloads.quality);
                    panel = panel
                        .item(MenuItem::new("menu-download", label).icon(sprite::ICON_DOWNLOAD).on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.menu_choice(MenuChoice::Download, window, cx)
                            }),
                        ))
                        .item(
                            choose(
                                "menu-download-as",
                                t(S::menu_download_as),
                                sprite::ICON_DOWNLOAD,
                                MenuChoice::ShowQualities,
                            )
                            .submenu(true),
                        );
                }
                if downloads.remove {
                    panel = panel.item(choose(
                        "menu-download-remove",
                        t(S::menu_remove_download),
                        sprite::ICON_TRASH,
                        MenuChoice::RemoveDownload,
                    ));
                }
                panel
            }
        }
    }

    /// The side panel of the track menu, to the right of the main one: the playlists («Nuova playlist…» then
    /// the list) or the qualities of «Scarica in…», with its distance from the main panel's top (the entry that
    /// opened it). `None` while the menu shows only the main panel.
    fn track_side_panel(
        &self,
        menu: &TrackMenu,
        state: TrackMenuState<'_>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<(f32, MenuPanel)> {
        let TrackMenuState { level, playlists, downloads, .. } = state;
        let raw_top = side_panel_offset(level, menu.from_playlist.is_some(), menu.track.album.is_some())?;
        let max_h = to_dp(window.viewport_size().height) * crate::components::menu::MENU_MAX_H_SHARE;
        let (side_items, panel) = match level {
            MenuLevel::Main => return None,
            MenuLevel::Qualities => {
                let current = downloads.quality;
                let items = quality_items();
                let count = items.len();
                let panel = items.into_iter().enumerate().fold(
                    MenuPanel::new().id("menu-side-qualities"),
                    |panel, (ix, (quality, label))| {
                        panel.item(
                            MenuItem::new(("menu-quality", ix), label).checked(quality == current).on_click(
                                cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.menu_choice(MenuChoice::DownloadAs(quality), window, cx)
                                }),
                            ),
                        )
                    },
                );
                (count, panel)
            }
            MenuLevel::Playlists => {
                let lists = playlists.iter().enumerate().map(|(ix, (id, name))| {
                    let id = *id;
                    MenuItem::new(("menu-playlist", ix), name.clone()).icon(sprite::ICON_LIST).on_click(
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.menu_choice(MenuChoice::AddTo(id), window, cx)
                        }),
                    )
                });
                let panel = MenuPanel::new()
                    .id("menu-side-playlists")
                    .item(
                        MenuItem::new(
                            "menu-new",
                            psytify_core::locale::t(psytify_core::locale::S::menu_new_playlist),
                        )
                        .icon(sprite::ICON_PLUS)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.menu_choice(MenuChoice::NewPlaylist, window, cx)
                        })),
                    )
                    .child(
                        div()
                            .id("menu-playlists")
                            .max_h(dp(MENU_LIST_MAX_H))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(lists),
                    );
                (1 + playlists.len(), panel)
            }
        };
        let top = track_menu::clamp_side_offset(raw_top, max_h, side_items);
        Some((top, panel))
    }

    /// The main panel with the side panel beside it, as one block: the window snaps them together, so the side
    /// panel stays next to the entry that opened it and never lands on the main panel. `live`: they take
    /// clicks (not while leaving).
    fn menu_group(&self, open: &OpenMenu, live: bool, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let main = div().id("track-menu-main").child(self.menu_panel(open, cx));
        let side = self.menu_side_panel(open, window, cx).map(|(top, side)| {
            let side = div().id("track-menu-side-box").mt(dp(top)).child(side);
            crate::motion::Appear::new(
                "track-menu-side",
                psytify_design::tokens::motion::MOTION_FAST,
                2,
                if live { side.occlude() } else { side },
            )
        });
        let main = if live { main.occlude() } else { main };
        div().flex().items_start().gap(dp(SIDE_GAP)).child(main).children(side)
    }

    /// The side panel of the open menu, if its level asks for one.
    fn menu_side_panel(
        &self,
        open: &OpenMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<(f32, MenuPanel)> {
        let OpenMenuKind::Track { menu, level, playlists, liked, following, excluded_taste, downloads } =
            &open.kind
        else {
            return None;
        };
        self.track_side_panel(
            menu,
            TrackMenuState {
                level: *level,
                playlists,
                liked: *liked,
                following: *following,
                excluded_taste: *excluded_taste,
                downloads: *downloads,
            },
            window,
            cx,
        )
    }

    /// Opens a Psytify link (`psytify://...` or a link of the share site) inside the app, with the same
    /// handling as a deep link (a collab invite asks «Unirti a …?» first). `false` if `text` is no such link.
    fn open_share_link(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let share_base = self.core.read(cx).snapshot().collab.share_base_url.clone();
        let Some(link) = parse_deep_link_with(text, &share_base) else { return false };
        self.handle_deep_link(link, cx);
        true
    }

    /// The search field changed to `text`: if it is a Psytify link that the clipboard holds (it was pasted)
    /// it opens here, and the field empties.
    fn open_pasted_share_link(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let pasted = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|clip| clip.trim() == text.trim());
        if !pasted || !self.open_share_link(text, cx) {
            return false;
        }
        let field = self.search.clone();
        cx.defer(move |cx| field.update(cx, |field, cx| field.set_text(String::new(), cx)));
        true
    }

    /// Plays the video of a pasted YouTube link: the server imports it and the core plays it (a link that
    /// does not work is a notice from the core).
    fn play_video_link(&mut self, url: String, cx: &mut Context<Self>) {
        self.core.read(cx).external(ExternalCmd::PlayVideoLink { url });
        self.notify(Notice::info("Apro il video…"), cx);
    }

    /// Ctrl+V outside a text field: a YouTube link in the clipboard goes into the search field, where Enter or
    /// the row plays it.
    fn paste_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else { return };
        // A Psytify link opens inside the app, as if it had been clicked.
        if self.open_share_link(&text, cx) {
            return;
        }
        if search_page::pasted_video(&text).is_none() && search_page::pasted_link(&text).is_none() {
            return;
        }
        let text = text.trim().to_owned();
        self.search.update(cx, |field, cx| field.set_text(text.clone(), cx));
        self.search_page.update(cx, |page, cx| page.set_text(&text, cx));
        self.core.read(cx).catalog(CatalogCmd::SearchInput(String::new()));
        self.focus_search(window, cx);
    }

    /// Imports the playlist of a streaming service link as a new playlist, which opens when the core
    /// publishes it (if the link gives nothing, the core says why and nothing opens).
    fn import_link(&mut self, url: String, cx: &mut Context<Self>) {
        let full =
            self.core.read(cx).snapshot().library.playlists.len() >= psytify_core::config::MAX_PLAYLISTS;
        if full {
            let max = psytify_core::config::MAX_PLAYLISTS;
            self.notify(Notice::error(format!("Al massimo {max} playlist")), cx);
            return;
        }
        let id = uuid::Uuid::new_v4();
        self.pending_playlist = Some(id);
        self.core.read(cx).external(ExternalCmd::ImportLink { url, save_as: Some(id) });
        self.notify(Notice::info(playlist_dialog::READING_LINK), cx);
    }

    fn open_dialog(&mut self, request: DialogRequest, window: &mut Window, cx: &mut Context<Self>) {
        let before = window.focused(cx);
        let core = self.core.clone();
        let dialog = cx.new(|cx| PlaylistDialog::new(core, request, window, cx));
        let subscription = cx.subscribe_in(&dialog, window, |this, _, event: &DialogEvent, window, cx| {
            this.dialog_done(event.clone(), window, cx);
        });
        self.dialog_exit.cancel();
        self.dialog = Some((dialog, before, subscription));
        cx.notify();
    }

    /// The dialog is over: it closes, focus returns to where it was and what the outcome says is done.
    fn dialog_done(&mut self, event: DialogEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((dialog, before, _)) = self.dialog.take() {
            self.dialog_exit.start(dialog, crate::motion::reduced(cx), std::time::Instant::now());
            let target = before.unwrap_or_else(|| self.focus.clone());
            window.focus(&target, cx);
        }
        cx.notify();
        let DialogEvent::Done { notice, open, deleted } = event else { return };
        if let Some(notice) = notice {
            self.notify(notice, cx);
        }
        if open.is_some() {
            self.pending_playlist = open;
        }
        if let Some(id) = deleted {
            // Leaves the deleted playlist, then removes it from the whole history.
            if self.history.current() == Page::Playlist(id) {
                self.show(Page::Library, cx);
            }
            self.history.forget(|page| page == Page::Playlist(id));
        }
    }

    /// The history keys for the title bar, lit only when there is a step to take.
    fn history_buttons(&self, cx: &mut Context<Self>) -> HistoryButtons {
        let shell = cx.entity().downgrade();
        let back = self.history.can_back().then(|| {
            let shell = shell.clone();
            std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.go_back(cx)).ok();
            }) as OnClose
        });
        let forward = self.history.can_forward().then(|| {
            std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.go_forward(cx)).ok();
            }) as OnClose
        });
        HistoryButtons { on_back: back, on_forward: forward }
    }

    /// The queue (Q), lyrics (T) or now-playing (the bar cover) button: the panel on that tab, or shut.
    fn toggle_panel(&mut self, kind: SidePanel, cx: &mut Context<Self>) {
        // The Wrapped story holds the whole canvas (D-039): no panel opens behind it to pop out on close.
        if self.history.current() == Page::Wrapped && !self.stage_open {
            return;
        }
        if self.stage_open {
            self.toggle_stage_panel(kind, cx);
            return;
        }
        self.deck_auto = false;
        self.deck_away = false;
        self.panel = toggled(self.panel, kind);
        self.sync_panels(cx);
        cx.notify();
    }

    /// The same buttons in full screen: the lyrics are the turntable's own, the queue and the devices open beside it, and
    /// *In riproduzione* goes back to the page with its deck.
    fn toggle_stage_panel(&mut self, kind: SidePanel, cx: &mut Context<Self>) {
        match kind {
            SidePanel::Lyrics => self.stage_view.update(cx, |view, cx| view.toggle_lyrics(cx)),
            SidePanel::Queue | SidePanel::Connect => self.stage_panel = toggled(self.stage_panel, kind),
            SidePanel::Now => {
                self.panel = Some(SidePanel::Now);
                self.set_focus(false, cx);
            }
        }
        self.sync_panels(cx);
        cx.notify();
    }

    /// A page asked for in full screen: the turntable goes back to the bar.
    fn leave_stage_for(&mut self, page: Page, cx: &mut Context<Self>) {
        self.set_focus(false, cx);
        self.show(page, cx);
    }

    /// A tab of the open panel.
    fn select_tab(&mut self, tab: SidePanel, cx: &mut Context<Self>) {
        // A tab picked by hand is the user's choice: a narrow window no longer steps the deck away.
        self.deck_auto = false;
        self.deck_away = false;
        if self.panel != Some(tab) {
            self.panel = Some(tab);
            self.sync_panels(cx);
            cx.notify();
        }
    }

    /// Tab and Maiusc+Tab. On a clip the first one brings the controls up.
    fn move_focus(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.clip_alone {
            self.stage_view.update(cx, |view, cx| view.show_overlay(cx));
        }
        if next {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
    }

    /// F: opens the stage if a track is queued, closes it if open.
    fn toggle_focus(&mut self, cx: &mut Context<Self>) {
        let open = !self.stage_open && self.core.read(cx).snapshot().playback.queue.current().is_some();
        self.set_focus(open, cx);
    }

    fn set_focus(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.stage_open == open {
            return;
        }
        self.stage_open = open;
        self.stage_panel = None;
        if open {
            self.retry_clip(cx);
        } else {
            // A clip asked for once ([`Self::open_clip`]) is not a choice: the saved one is back.
            self.stage_face = Face::saved(&self.core.read(cx).snapshot().settings.ui);
        }
        let ms = crate::motion::duration(MOTION_TRACK, cx);
        self.stage_t.set(if open { 1.0 } else { 0.0 }, ms, std::time::Instant::now());
        self.sync_panels(cx);
        self.sync_world(cx);
        cx.notify();
    }

    /// What the full screen's picture is for the song that plays: the listener's choice, when the song has it.
    fn face(&self, cx: &App) -> Face {
        self.stage_face.shown(self.has_video(cx))
    }

    /// The listener's choice of picture, kept in the settings.
    fn choose_face(&mut self, face: Face, cx: &mut Context<Self>) {
        self.stage_face = face;
        self.core.read(cx).settings(psytify_core::command::SettingsCmd::SaveUiPrefs(face.prefs()));
        self.retry_clip(cx);
        self.sync_panels(cx);
        cx.notify();
    }

    /// Whether the picture chosen for the full screen is still on its way.
    fn face_on_its_way(&self, cx: &App) -> bool {
        match self.face(cx) {
            _ if !self.stage_open => false,
            Face::Table => false,
            Face::Scene => self.stage_view.read(cx).scene_waiting(),
            #[cfg(feature = "video")]
            Face::Clip => matches!(self.video.read(cx).status(), crate::video::stage::Status::Loading),
            #[cfg(not(feature = "video"))]
            Face::Clip => false,
        }
    }

    /// A clip that did not open is tried again when it is asked for.
    fn retry_clip(&mut self, cx: &mut Context<Self>) {
        #[cfg(feature = "video")]
        if self.face(cx) == Face::Clip
            && matches!(self.video.read(cx).status(), crate::video::stage::Status::Failed)
        {
            self.video.read(cx).retry(cx);
        }
        #[cfg(not(feature = "video"))]
        let _ = cx;
    }

    /// The playing track has a clip that may take the cover's place: the setting «Videoclip al posto della copertina»
    /// is on and the server's video is not known to be something else than a music video of the track (D-027).
    fn has_video(&self, cx: &App) -> bool {
        let core = self.core.read(cx);
        let snapshot = core.snapshot();
        if !snapshot.settings.config.video_instead_of_lyrics {
            return false;
        }
        let Some(track) = snapshot.playback.queue.current().filter(|track| track.has_video) else {
            return false;
        };
        #[cfg(feature = "video")]
        if core.clip_view().unsuitable_for(track.id) {
            return false;
        }
        #[cfg(not(feature = "video"))]
        let _ = track;
        true
    }

    /// The bar's «Videoclip» and V. In full screen: the clip in the whole window, or the turntable again. On a page: the clip
    /// in the side panel's slot (opened on *In riproduzione* if it is not there), or the cover again.
    #[cfg(feature = "video")]
    fn toggle_video(&mut self, cx: &mut Context<Self>) {
        if !self.has_video(cx) {
            return;
        }
        if self.stage_open {
            self.choose_face(if self.face(cx) == Face::Clip { Face::Table } else { Face::Clip }, cx);
            return;
        }
        let shown = self.video_on && self.panel == Some(SidePanel::Now);
        if !shown && self.panel != Some(SidePanel::Now) {
            self.panel = Some(SidePanel::Now);
        }
        self.set_video_on(!shown, cx);
        self.sync_panels(cx);
        cx.notify();
    }

    /// «Videoclip» with Shift: the clip in the whole window from wherever the listener is, this time only. Only for a song
    /// that has one. The side panel stays as it was, for when the full screen closes.
    #[cfg(feature = "video")]
    fn open_clip(&mut self, cx: &mut Context<Self>) {
        if !self.has_video(cx) {
            return;
        }
        self.stage_face = Face::Clip;
        self.set_focus(true, cx);
        self.retry_clip(cx);
        self.sync_panels(cx);
        cx.notify();
    }

    /// The Cover / Video switch of the side panel.
    fn set_video_on(&mut self, on: bool, cx: &mut Context<Self>) {
        #[cfg(feature = "video")]
        if on && matches!(self.video.read(cx).status(), crate::video::stage::Status::Failed) {
            self.video.read(cx).retry(cx);
        }
        if self.video_on != on {
            self.video_on = on;
            self.sync_panels(cx);
        }
    }

    /// Tells every view whether it shows (only then it has its timers) and the core whether anyone shows the
    /// lyrics.
    fn sync_panels(&mut self, cx: &mut Context<Self>) {
        let (panel, stage) = (self.panel, self.stage_open);
        if let Some(tab) = panel {
            self.panel_last = tab;
        }
        let shown = |tab| panel == Some(tab) && !stage;
        self.lyrics.update(cx, |lyrics, cx| lyrics.set_visible(shown(SidePanel::Lyrics), cx));
        let now_shown = shown(SidePanel::Now);
        let offered = self.has_video(cx);
        self.clip_offered = offered;
        let deck_clip = self.video_on && offered;
        let face = self.face(cx);
        let stage_clip = stage && face == Face::Clip;
        // The bar is always on screen (D-024), also under the stage, where its buttons are for what is on it.
        let lit = if stage {
            player_bar::Lit {
                lyrics: self.stage_view.read(cx).lyrics_on(),
                queue: self.stage_panel == Some(SidePanel::Queue),
                connect: self.stage_panel == Some(SidePanel::Connect),
            }
        } else {
            player_bar::Lit {
                lyrics: panel == Some(SidePanel::Lyrics),
                queue: panel == Some(SidePanel::Queue),
                connect: panel == Some(SidePanel::Connect),
            }
        };
        self.bar.update(cx, |bar, cx| {
            bar.set_lit(lit, cx);
            bar.set_stage(stage, cx);
        });
        self.now_panel.update(cx, |view, cx| {
            view.set_visible(now_shown, cx);
            view.set_video_offered(offered, cx);
            view.set_video(deck_clip, cx);
        });
        self.stage_view.update(cx, |view, cx| {
            view.set_open(stage, cx);
            view.set_video_offered(offered, cx);
            view.set_video(stage_clip, cx);
            view.set_scene(face == Face::Scene, cx);
        });
        #[cfg(feature = "video")]
        {
            let surface = video_surface(panel, stage.then_some(stage_clip), deck_clip);
            // On its way back into the sleeve the clip still has its picture.
            let leaving = !stage_clip && self.clip_share > 0.0;
            let drawn = if leaving { Some(Surface::Stage) } else { surface };
            self.video.update(cx, |video, cx| video.set_surface(drawn, cx));
            self.bar.update(cx, |bar, cx| {
                bar.set_video_offered(offered, cx);
                bar.set_video_shown(surface.is_some(), cx);
            });
        }
        let wanted = shown(SidePanel::Lyrics) || now_shown || stage;
        if wanted != self.lyrics_wanted {
            self.lyrics_wanted = wanted;
            self.core.read(cx).playback(PlaybackCmd::Lyrics(wanted));
        }
    }

    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_focus(false, cx);
        self.show(Page::Search, cx);
        let handle = self.search.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    /// Sets the zoom the preference asks for this window width; a change lays everything out again (the
    /// cached views too, through `Window::refresh`).
    fn apply_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        if crate::theme::set_zoom(self.zoom_pref.effective(width, crate::theme::zoom())) {
            window.refresh();
            cx.notify();
        }
    }

    /// The window was maximized, restored or put in (or taken out of) full screen, by us or by the system: the
    /// title bar's button follows. Full screen is read from the window, never assumed.
    fn sync_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = (window.is_maximized(), window.is_fullscreen());
        if mode != self.mode {
            self.mode = mode;
            cx.notify();
        }
    }

    /// F11 and the title bar's exit button: full screen on or off. The listener owns it from now on.
    fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fullscreen.chosen();
        window.toggle_fullscreen();
        cx.notify();
    }

    /// The clip has this much of the window now: with all of it the lights go down, the bars leave the window's own layout
    /// for the clip's controls, and what is under it is not drawn.
    fn clip_moved(&mut self, share: f32, cx: &mut Context<Self>) {
        let alone = share >= 1.0;
        let (was, was_alone) = (std::mem::replace(&mut self.clip_share, share), self.clip_alone);
        self.clip_alone = alone;
        if crate::world::dim(alone) {
            cx.defer(|cx| cx.refresh_windows());
        }
        if alone != was_alone || (was > 0.0 && share <= 0.0) {
            self.clip_touched = false;
            self.sync_panels(cx);
            self.title_view.update(cx, |_, cx| cx.notify());
        }
    }

    /// The clip covers the screen, not only the window: from its first picture until the listener leaves it the window is in
    /// the OS full screen, also between one song and the next. Done at the draw, where the window is at hand, once for
    /// each change.
    ///
    /// The control that was clicked to open or close the stage or the clip leaves the tree and takes the keyboard focus
    /// with it, and so do the clip's controls when they hide: Esc, F, V and F11 would then reach no one and there would be
    /// no way back to the window. Each change gives the focus back to `Shell`.
    fn sync_clip_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.stage_open && self.stage_face == Face::Clip;
        let covers = wanted && (self.clip_covers || self.clip_share > 0.0);
        if self.clip_covers != covers {
            self.clip_covers = covers;
            if self.fullscreen.clip(covers, window.is_fullscreen()) {
                window.toggle_fullscreen();
            }
        }
        let layers = (self.stage_open, self.clip_alone, self.clip_alone && self.clip_held(cx));
        if self.layers_seen != layers {
            self.layers_seen = layers;
            if self.dialog.is_none() {
                let focus = self.focus.clone();
                window.defer(cx, move |window, cx| window.focus(&focus, cx));
            }
        }
    }

    /// The clip's controls are up: the mouse has just moved, the music is stopped, or something is open on them.
    fn clip_held(&self, cx: &App) -> bool {
        let busy = self.menu.is_some() || self.dialog.is_some() || self.stage_panel.is_some();
        busy || self.clip_touched || !self.playing || self.stage_view.read(cx).overlay()
    }

    /// Ctrl+= / Ctrl+- (`Some(true)` / `Some(false)`) pin the next preset, Ctrl+0 (`None`) goes back to `Auto`.
    fn step_zoom(&mut self, up: Option<bool>, window: &mut Window, cx: &mut Context<Self>) {
        let pref = match up {
            Some(up) => ZoomPref::stepped(crate::theme::zoom(), up),
            None => ZoomPref::Auto,
        };
        if pref != self.zoom_pref {
            self.zoom_pref = pref;
            self.core.read(cx).settings(psytify_core::command::SettingsCmd::SaveUiPrefs(pref.prefs()));
            self.apply_zoom(window, cx);
        }
    }

    /// What the title bar or the sidebar shows (`chrome.rs`).
    fn chrome_key(&self, part: Part) -> ChromeKey {
        match part {
            Part::TitleBar => ChromeKey::TitleBar {
                playing: self.playing,
                back: self.history.can_back(),
                forward: self.history.can_forward(),
                mode: self.mode,
                current: self.history.current(),
                unread_news: self.unread_news,
                account: self.account.clone(),
                stage: self.stage_open.then_some((self.clip_offered, self.stage_face, self.face_waiting)),
            },
            Part::Sidebar => ChromeKey::Sidebar {
                current: self.history.current(),
                counts: [self.busy_downloads, self.unread_news, self.incoming, self.invites],
                rail: self.sidebar_rail,
                rev: self.sidebar.rev,
                tab: self.sidebar.tab,
                account: self.account.clone(),
            },
        }
    }

    /// `Shell` notified itself: the title bar and the sidebar redraw if what they show changes
    /// (the frame of a sprite painted by `Shell` does not redo them).
    fn sync_chrome(&mut self, cx: &mut Context<Self>) {
        let keys = (self.chrome_key(Part::TitleBar), self.chrome_key(Part::Sidebar));
        let Some(before) = self.chrome_keys.replace(keys.clone()) else { return };
        if before.0 != keys.0 {
            self.title_view.update(cx, |_, cx| cx.notify());
        }
        if before.1 != keys.1 {
            self.sidebar_view.update(cx, |_, cx| cx.notify());
        }
    }

    fn title_utility(&self) -> TitleUtility {
        match self.history.current() {
            Page::News => TitleUtility::News,
            Page::Settings(_) => TitleUtility::Settings,
            Page::Profile(key)
                if self.own_handle.as_deref().is_some_and(|handle| PersonKey::of(handle) == key) =>
            {
                TitleUtility::Profile
            }
            Page::SignIn => TitleUtility::SignIn,
            _ => TitleUtility::None,
        }
    }

    /// The elements of the title bar or the sidebar, for their cached view (`Chrome`).
    fn chrome(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        match part {
            Part::TitleBar => {
                let shell = cx.entity().downgrade();
                let open = |page: Page| {
                    let shell = shell.clone();
                    Some(std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        shell.update(cx, |shell, cx| shell.show(page, cx)).ok();
                    }) as OnClose)
                };
                let on_account = match self.account {
                    AccountChip::Hidden | AccountChip::Working => None,
                    AccountChip::SignedOut | AccountChip::SignedIn { .. } => {
                        let shell = shell.clone();
                        Some(std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                            shell.update(cx, |shell, cx| shell.account_clicked(cx)).ok();
                        }) as OnClose)
                    }
                };
                let state = TitleBarState {
                    search: self.search.clone(),
                    playing: self.playing,
                    history: self.history_buttons(cx),
                    on_close: Self::close_handler(),
                    on_sidebar: Some({
                        let shell = shell.clone();
                        std::rc::Rc::new(move |window: &mut Window, cx: &mut App| {
                            shell.update(cx, |shell, cx| shell.toggle_sidebar(window, cx)).ok();
                        })
                    }),
                    active: self.title_utility(),
                    unread_news: self.unread_news,
                    account: self.account.clone(),
                    on_news: open(Page::News),
                    on_settings: open(Page::Settings(None)),
                    on_account,
                    on_light: Some({
                        let core = self.core.clone();
                        std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                            let light = crate::world::other_light();
                            crate::world::apply_light(light, cx);
                            core.read(cx).settings(psytify_core::command::SettingsCmd::SaveUiPrefs(
                                crate::world::light_prefs(light),
                            ));
                        })
                    }),
                    lead: self.title_lead,
                    over_clip: self.clip_alone,
                    stage: self.stage_open.then(|| {
                        let (leave, choose) = (shell.clone(), shell.clone());
                        StageKeys {
                            on_leave: std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                                leave.update(cx, |shell, cx| shell.set_focus(false, cx)).ok();
                            }),
                            faces: Face::ALL
                                .into_iter()
                                .filter(|face| face.possible(self.clip_offered))
                                .collect(),
                            face: self.stage_face.shown(self.clip_offered),
                            waiting: self.face_waiting,
                            on_face: std::rc::Rc::new(move |face, _: &mut Window, cx: &mut App| {
                                choose.update(cx, |shell, cx| shell.choose_face(face, cx)).ok();
                            }),
                        }
                    }),
                };
                title_row(state, window, cx).into_any_element()
            }
            Part::Sidebar => {
                let rail = self.sidebar_rail;
                self.sidebar(rail, window, cx)
            }
        }
    }

    /// The notice on the display, above everything (also the video); a notice that just went fades out.
    fn toast(&mut self, window: &mut Window, cx: &mut App) -> Option<gpui::Div> {
        let now = std::time::Instant::now();
        let ms = crate::motion::duration(MOTION_FAST, cx);
        let current = self.toasts.current().map(|notice| (self.toasts.turn(), notice.clone()));
        let mut exiting = None;
        if current.is_some() {
            self.toast_exit.cancel();
        } else {
            if let Some(last) = self.toast_last.take() {
                self.toast_exit.start(last, crate::motion::reduced(cx), now);
            }
            exiting = self.toast_exit.progress(ms, now);
        }
        self.toast_last = current.clone();
        crate::motion::keep_running(window, exiting.is_some());
        let (turn, notice) = current.or_else(|| self.toast_exit.value().cloned())?;
        // It floats above the player bar, or where it would be on a clip.
        let bottom = player_bar::BAR_H + 16.0;
        // Each notice rises 4 AP into place with opacity (`MOTION_BASE`) and leaves the same way backwards.
        let appear = Appear::new(
            ("toast", turn),
            MOTION_BASE,
            -4,
            Toast::new(notice.text.clone()).error(notice.error),
        );
        let appear = match exiting {
            Some(progress) => appear.exiting(progress),
            None => appear,
        };
        Some(div().absolute().bottom(dp(bottom)).left_0().w_full().flex().justify_center().child(appear))
    }

    /// The title bar's close: to the system tray or quit (`crate::life`).
    fn close_handler() -> OnClose {
        std::rc::Rc::new(crate::life::close)
    }

    /// The desktop body (D-057): lacquer on a coloured table. The sidebar is a slab, the page is printed on the table
    /// itself and fades into it at its edges, the open side panel is a slab beside the page if there is room and over
    /// it otherwise. The player bar is not part of the body: it has its own row under it (D-024).
    #[allow(clippy::too_many_arguments)]
    fn body(
        &mut self,
        layout: SidebarLayout,
        width: f32,
        docked: bool,
        panel_w: f32,
        panel_full: f32,
        still: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        // Under the overlay the row keeps an empty rail-wide strip: the view draws once, over the canvas.
        // Fully eased away (the Wrapped story, D-039), the sidebar is not drawn at all: no hidden tab stops.
        let mut slot = div().relative().flex_none().h_full().w(dp(width));
        if layout.overlay.is_none() && width > 0.5 {
            let view = if self.sidebar_rail {
                self.sidebar_view.clone().cached(fill()).into_any_element()
            } else {
                // Expanded content keeps its width while the slot eases open or shut.
                div()
                    .w(dp(sidebar::SLAB_W))
                    .h_full()
                    .child(self.sidebar_view.clone().cached(fill()))
                    .into_any_element()
            };
            let mut inside = div().size_full().overflow_hidden().child(view);
            if !self.sidebar_rail && width < sidebar::EXPANDED_W {
                let t = ((width - sidebar::RAIL_W) / (sidebar::EXPANDED_W - sidebar::RAIL_W)).clamp(0.0, 1.0);
                inside = inside.opacity(0.35 + 0.65 * t);
            }
            slot = slot.pl(dp(GAP)).pb(dp(GAP)).child(div().relative().size_full().lacquer().child(inside));
        }
        if self.intro_nudge > gpui::px(0.0) {
            slot = slot.left(-self.intro_nudge);
        }
        // The Wrapped story takes the whole canvas, edge to edge.
        let story = layout.flow <= 0.0 && layout.overlay.is_none() && width <= 0.5;
        // The page column: just the page. The player is not in it: the bar has a row of its own under the whole
        // body (`render`), so no panel opening beside the page can move, clip or cover it (D-024).
        let mut page = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(self.page_content())
            .children(self.page_spot().map(spot_overlay));
        if !story && still {
            page = page.child(edge(true)).child(edge(false));
        }
        let left = div().relative().flex_1().min_w_0().h_full().flex().child(slot).child(page);
        let mut body = div().relative().flex_1().min_h_0().flex().child(left);
        if panel_w > 0.0 {
            let side =
                self.side_panel(self.panel.unwrap_or(self.panel_last), panel_w, panel_full, docked, cx);
            body = if docked {
                body.child(side)
            } else {
                // Floating: a veil over the page (fading with the slide) closes the panel on a click.
                let veil_t = if panel_full > 0.0 { (panel_w / panel_full).clamp(0.0, 1.0) } else { 0.0 };
                let mut veil = crate::components::overlay::clear_scrim().id("panel-veil").opacity(veil_t);
                if self.panel.is_some() {
                    let tab = self.panel.unwrap_or(self.panel_last);
                    veil = veil.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.toggle_panel(tab, cx)),
                    );
                }
                body.child(veil).child(div().absolute().top_0().bottom_0().right_0().occlude().child(side))
            };
        }
        if let Some(over) = layout.overlay {
            // A click beside the laid-over sidebar closes it.
            body = body
                .child(crate::components::overlay::clear_scrim().id("sidebar-veil").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.sidebar.overlay = false;
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(dp(over))
                        .pl(dp(GAP))
                        .pb(dp(GAP))
                        .occlude()
                        .child(
                            div().relative().size_full().floating(SLAB).child(
                                div()
                                    .size_full()
                                    .overflow_hidden()
                                    .child(self.sidebar_view.clone().cached(fill())),
                            ),
                        ),
                );
        }
        body
    }

    /// The key that closes the side panel.
    fn panel_close(&self, tab: SidePanel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        crate::md::tap::Tap::new(
            "panel-close",
            crate::md::icons::ARROW_FORWARD_IOS,
            crate::theme::md::on_surface(),
        )
        .sized(22.0, 40.0)
        .tip("Chiudi")
        .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| this.toggle_panel(tab, cx)))
    }

    /// The queue or the devices in full screen, `None` while they are shut, and the width they take when open.
    fn stage_side(
        &mut self,
        width: f32,
        beside: impl Fn(f32) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(gpui::Div, bool)> {
        let full = psytify_design::m3::space::now_panel_width(width).clamp(FLOATING_PANEL_W, PANEL_AUTO_MAX)
            + PANEL_GAP;
        let target = if self.stage_panel.is_some() { full } else { 0.0 };
        let open = crate::motion::follow("stage-panel", target, MOTION_PANEL, window, cx).round();
        if let Some(panel) = self.stage_panel {
            self.stage_panel_last = panel;
        }
        let docked = beside(full);
        (open > 0.0).then(|| (self.side_panel(self.stage_panel_last, open, full, docked, cx), docked))
    }

    /// The full screen: the turntable, and the queue or the devices beside it when they are asked for (over it in a
    /// narrow window).
    fn stage_row(&mut self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        /// The least room the turntable and its words keep beside a panel.
        const STAGE_LEAST: f32 = 760.0;
        let row = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .child(div().flex_1().min_w_0().h_full().child(self.stage_view.clone().cached(fill())));
        match self.stage_side(width, |full| width - full >= STAGE_LEAST, window, cx) {
            Some((side, true)) => row.child(side),
            Some((side, false)) => {
                row.child(div().absolute().top_0().bottom_0().right_0().occlude().child(side))
            }
            None => row,
        }
    }

    /// The clip over everything, and what goes on it: the black it lies on, its frame, the song's label or the line being
    /// sung, and the controls. Without a clip there, only the frame of the side panel's slot.
    #[cfg(feature = "video")]
    fn clip_layer(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let video = self.video.clone().into_any_element();
        if self.clip_share <= 0.0 {
            self.bar.update(cx, |bar, cx| bar.set_hidden(false, cx));
            return vec![video];
        }
        let ground = div()
            .id("clip")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(crate::theme::md::alpha(crate::theme::md::scheme().scrim, self.clip_share))
            .occlude()
            .on_mouse_move(cx.listener(|this, _: &gpui::MouseMoveEvent, _, cx| this.show_clip_controls(cx)))
            // As on any player: a double click covers the screen, or gives it back.
            .on_press(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.toggle_fullscreen(window, cx);
                }
            }));
        let up = self.clip_alone && self.clip_held(cx);
        let shown =
            crate::motion::follow("clip-controls", if up { 1.0 } else { 0.0 }, MOTION_PANEL, window, cx);
        let hidden = self.clip_alone && shown <= 0.01;
        self.bar.update(cx, |bar, cx| bar.set_hidden(hidden, cx));
        let mut layer = vec![ground.into_any_element(), video];
        let lift = shown * player_bar::BAR_H;
        layer.extend(self.stage_view.update(cx, |view, cx| view.on_clip(lift, window, cx)));
        if self.clip_alone && !hidden {
            layer.push(self.clip_controls(shown, width, window, cx));
        }
        layer
    }

    #[cfg(feature = "video")]
    fn show_clip_controls(&mut self, cx: &mut Context<Self>) {
        self.stage_view.update(cx, |view, cx| view.show_overlay(cx));
    }

    /// The controls of the clip: the title bar and the player bar as everywhere else, sliding in over it from their
    /// edges, and the queue or the devices between them. They stay while the pointer is on them.
    #[cfg(feature = "video")]
    fn clip_controls(
        &mut self,
        shown: f32,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use crate::titlebar::TITLE_H;
        let away = 1.0 - shown;
        let rail = |id: &'static str, cx: &mut Context<Self>| {
            div()
                .id(id)
                .absolute()
                .right_0()
                .occlude()
                .on_mouse_move(
                    cx.listener(|this, _: &gpui::MouseMoveEvent, _, cx| this.show_clip_controls(cx)),
                )
                .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                    this.clip_touched = *inside;
                    this.show_clip_controls(cx);
                }))
        };
        let side = self.stage_side(width, |_| false, window, cx);
        let side = side.map(|(side, _)| {
            rail("clip-side", cx).top(dp(TITLE_H)).bottom(dp(player_bar::BAR_H)).opacity(shown).child(side)
        });
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .children(side)
            .child(
                rail("clip-title", cx)
                    .left_0()
                    .top(dp(-away * TITLE_H))
                    .h(dp(TITLE_H))
                    .child(self.title_view.clone().cached(title_style())),
            )
            .child(
                rail("clip-bar", cx)
                    .left_0()
                    .bottom(dp(-away * player_bar::BAR_H))
                    .h(dp(player_bar::BAR_H))
                    .child(self.bar.clone().cached(bar_style())),
            )
            .into_any_element()
    }

    /// The right panel, `width` dp of its `full` width while it slides open (the content keeps the full width
    /// and is clipped, so the cached views keep their size). *In riproduzione* has its own top bar; *Testo*
    /// and *Coda* show the three chips and a close button above their view.
    fn side_panel(
        &self,
        tab: SidePanel,
        width: f32,
        full: f32,
        docked: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let content = match tab {
            SidePanel::Queue => div()
                .relative()
                .size_full()
                .child(self.queue.clone().cached(fill()))
                .child(spot_overlay(self.spots.queue.clone())),
            SidePanel::Lyrics => div().size_full().child(self.lyrics.clone().cached(fill())),
            SidePanel::Now => div().relative().size_full().child(self.now_panel.clone().cached(fill())),
            SidePanel::Connect => div().size_full().child(self.connect_panel.clone().cached(fill())),
        };
        let mut column = div().size_full().flex().flex_col();
        if self.stage_open && tab == SidePanel::Queue {
            // In full screen the song and its words are on the table: the panel is the queue alone, under its own title.
            column = column.child(
                div().flex_none().h(dp(44.0)).flex().items_end().px(dp(8.0)).child(self.panel_close(tab, cx)),
            );
        } else if tab != SidePanel::Now && tab != SidePanel::Connect {
            let shell = cx.entity().downgrade();
            let tabs = Tabs::new(
                SidePanel::ALL
                    .iter()
                    .map(|tab| crate::components::navigation::Tab::new(("panel-tab", tab.ix()), tab.label()))
                    .collect(),
                tab.ix(),
            )
            .on_select(move |ix, _, cx| {
                let tab = SidePanel::ALL.get(ix).copied().unwrap_or(SidePanel::Now);
                shell.update(cx, |this, cx| this.select_tab(tab, cx)).ok();
            });
            column = column.child(
                div()
                    .flex_none()
                    .h(dp(64.0))
                    .flex()
                    .items_center()
                    .gap(dp(4.0))
                    .px(dp(8.0))
                    .child(self.panel_close(tab, cx))
                    .child(div().flex_1().min_w_0().child(tabs)),
            );
        }
        let column = column.child(
            div()
                .flex_1()
                .min_h_0()
                .child(Appear::new(("panel-content", tab.ix()), MOTION_BASE, 0, content).cover()),
        );
        let slab = div().relative().size_full();
        let slab = if docked { slab.lacquer() } else { slab.floating(SLAB) };
        let inner = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(dp(full))
            .pr(dp(GAP))
            .pb(dp(GAP))
            .child(slab.child(div().size_full().overflow_hidden().child(column)));
        let scheme = crate::theme::md::scheme();
        let dragging = self.panel_drag.is_some();
        // The panel's left edge: drag to resize, double click for the automatic width, arrow keys when focused.
        let mut resize_handle = div()
            .id("panel-resize-handle")
            .track_focus(&self.panel_handle)
            .tab_stop(true)
            .absolute()
            .top_0()
            .bottom_0()
            .left(dp(-10.0))
            .w(dp(6.0))
            .cursor(gpui::CursorStyle::ResizeLeftRight)
            .rounded(dp(4.0))
            .hover(move |style| style.bg(crate::theme::md::c(scheme.surface_container_highest)))
            .focus_visible(move |style| style.bg(crate::theme::md::c(scheme.primary)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    window.focus(&this.panel_handle, cx);
                    if event.click_count >= 2 {
                        this.reset_panel_width(cx);
                    } else {
                        this.panel_drag = Some((to_dp(event.position.x), full - PANEL_GAP));
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                // The edge moves left to widen the panel, right to narrow it.
                let step = match event.keystroke.key.as_str() {
                    "left" => PANEL_KEY_STEP,
                    "right" => -PANEL_KEY_STEP,
                    _ => return,
                };
                this.set_panel_width(full - PANEL_GAP + step, cx);
                this.store_panel_width(cx);
                cx.stop_propagation();
            }));
        resize_handle = crate::components::tooltip::with_tooltip(
            resize_handle,
            "Trascina per ridimensionare · doppio clic per ripristinare",
            None,
        );
        if dragging {
            resize_handle = resize_handle.bg(crate::theme::md::c(scheme.primary));
        }
        // While it slides it is clipped on the side it comes from; settled, its handle lies in the gap beside it.
        let mut side = div().relative().flex_none().h_full().w(dp(width)).child(inner.child(resize_handle));
        if width < full {
            side = side.overflow_hidden();
        }
        side
    }

    /// The equaliser spot of the current page, if it is a page with track rows.
    fn page_spot(&self) -> Option<PlayingSpot> {
        let spot = match self.history.current() {
            Page::Home => &self.spots.home,
            Page::Search => &self.spots.search,
            Page::Downloads => &self.spots.downloads,
            Page::Liked | Page::Playlist(_) | Page::FriendPlaylist(..) => &self.spots.collection,
            Page::Profile(_) => &self.spots.profile,
            Page::Album(_) => &self.spots.album,
            Page::Artist(_) => &self.spots.artist,
            Page::Source(_) => &self.spots.source,
            Page::Dj => &self.spots.dj,
            Page::Mix(_) => &self.spots.mixes,
            Page::Wrapped => &self.spots.wrapped,
            Page::Library | Page::News | Page::Settings(_) | Page::SignIn | Page::Friends | Page::Jam => {
                return None;
            }
        };
        Some(spot.clone())
    }

    fn page_content(&self) -> gpui::AnyElement {
        match self.history.current() {
            Page::Home => self.home_page.clone().cached(fill()).into_any_element(),
            Page::News => self.news_page.clone().cached(fill()).into_any_element(),
            Page::Search => self.search_page.clone().cached(fill()).into_any_element(),
            Page::Downloads => self.downloads_page.clone().cached(fill()).into_any_element(),
            Page::Library => self.library_page.clone().cached(fill()).into_any_element(),
            Page::Liked | Page::Playlist(_) | Page::FriendPlaylist(..) => {
                self.collection_page.clone().cached(fill()).into_any_element()
            }
            Page::Album(_) => self.album_page.clone().cached(fill()).into_any_element(),
            Page::Artist(_) => self.artist_page.clone().cached(fill()).into_any_element(),
            Page::Source(_) => self.source_page.clone().cached(fill()).into_any_element(),
            Page::Settings(_) => column(self.settings_page.clone().cached(fill()).into_any_element(), 920.0),
            Page::SignIn => self.sign_in_page.clone().cached(fill()).into_any_element(),
            Page::Friends => column(self.friends_page.clone().cached(fill()).into_any_element(), 920.0),
            Page::Profile(_) => self.profile_page.clone().cached(fill()).into_any_element(),
            Page::Jam => self.jam_page.clone().cached(fill()).into_any_element(),
            Page::Dj => self.dj_page.clone().cached(fill()).into_any_element(),
            Page::Mix(_) => self.mixes_page.clone().cached(fill()).into_any_element(),
            Page::Wrapped => self.wrapped_page.clone().cached(fill()).into_any_element(),
        }
    }
}

/// A page of short lines (settings, people) in a column of at most `max_w` dp. It starts where every other page does,
/// under the search field: a title never jumps from one page to the next.
fn column(page: gpui::AnyElement, max_w: f32) -> gpui::AnyElement {
    div().h_full().w_full().max_w(dp(max_w)).child(page).into_any_element()
}

/// The account as the title bar shows it.
fn account_chip(account: &Account) -> AccountChip {
    match account {
        Account::Unavailable => AccountChip::Hidden,
        Account::Working => AccountChip::Working,
        Account::SignedOut => AccountChip::SignedOut,
        Account::SignedIn(me) => {
            let profile = me.profile.as_ref();
            AccountChip::SignedIn {
                avatar: profile.and_then(|p| p.avatar_url.clone()).map(Into::into),
                name: profile.map_or_else(|| "Il tuo account".into(), |p| p.display_name.clone().into()),
            }
        }
    }
}

/// One's own username, if one has been chosen.
fn own_handle(social: &SocialView) -> Option<String> {
    social.account.profile().map(|profile| profile.handle.clone())
}

/// Incoming friend requests.
fn incoming(social: &SocialView) -> usize {
    social.friends.ready().map_or(0, |friends| friends.incoming.len())
}

/// The style with which a full-area view enters `.cached()`: GPUI's cache does not measure the children,
/// it gives the view the container's size. The view redraws only when it notifies itself, when
/// its size changes or when the window redraws entirely (`Window::refresh`: resize,
/// arrival of a cover, mouse over the edges); sprite frames invalidate only the view
/// that painted them (`md::anim`).
fn fill() -> StyleRefinement {
    StyleRefinement::default().size_full()
}

/// The player bar in `.cached()`: as wide as the window, `BAR_H` high.
fn bar_style() -> StyleRefinement {
    StyleRefinement::default().w_full().h(dp(player_bar::BAR_H)).flex_none()
}

/// The page column keeps at least this width: when the sidebar, the open panel and the gutters would leave it
/// less, the right panel floats over the page with its own veil instead of narrowing it.
const MIN_PAGE_W: f32 = 560.0;
/// The floating panel is at least this wide (its three tab chips need it).
const FLOATING_PANEL_W: f32 = 352.0;

/// The least the Now panel is docked at, unless its owner chose a narrower one: below it the panel floats.
const DOCK_FLOOR_W: f32 = 280.0;
/// How far an arrow key moves the right panel's edge, in dp.
const PANEL_KEY_STEP: f32 = 16.0;
/// How long a settings snapshot may lag behind the width the shell just stored before it is believed.
const PANEL_STORE_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// The right panel's width limits and whether it docks beside the page, for the window `window_w` dp wide
/// with `sidebar_w` dp of sidebar. The panel docks while the page column keeps `MIN_PAGE_W` and the room is
/// no less than its floor (`DOCK_FLOOR_W`, or the owner's narrower choice; the queue and lyrics planes need
/// `FLOATING_PANEL_W` for their close button and three tabs); otherwise it floats over the page, and then
/// the same floor holds. `desired` is the width asked for. Pure: returns `(min, max, docked)`.
fn panel_bounds(window_w: f32, sidebar_w: f32, tabbed: bool, desired: f32) -> (f32, f32, bool) {
    let room = (window_w - sidebar_w - MIN_PAGE_W).min(now_panel::PANEL_MAX_W);
    let floor = if tabbed { FLOATING_PANEL_W } else { now_panel::clamp_width(desired, DOCK_FLOOR_W) };
    if room >= floor {
        let min = if tabbed { FLOATING_PANEL_W } else { now_panel::PANEL_MIN_W };
        (min, room, true)
    } else {
        let max = (window_w - 48.0).clamp(now_panel::PANEL_MIN_W, now_panel::PANEL_MAX_W);
        (FLOATING_PANEL_W.min(max), max, false)
    }
}

/// How the right panel fits the window: see [`panel_bounds`].
struct PanelFit {
    /// Its width (with the gutter).
    width: f32,
    min: f32,
    max: f32,
    docked: bool,
}
/// The side panel's gutter: its width is its slab's plus this.
const PANEL_GAP: f32 = GAP;
/// The widest the side panel opens by itself: the page is what the window is for (D-053).
const PANEL_AUTO_MAX: f32 = 352.0;
/// The deck opens by itself only in a window at least this wide: in a smaller one the page needs the room.
const DECK_AUTO_W: f32 = 1680.0;
/// How far a page fades into the table at its top and at its bottom, in dp.
const EDGE_TOP: f32 = 18.0;
const EDGE_BOTTOM: f32 = 30.0;

/// The edge of a page, where what scrolls away fades into the table.
fn edge(top: bool) -> gpui::Div {
    let room = crate::theme::md::planes().room;
    let (from, to) = (crate::theme::md::c(room), crate::theme::md::alpha(room, 0.0));
    let strip = div().absolute().left_0().right_0();
    if top {
        strip.top_0().h(dp(EDGE_TOP)).bg(gpui::linear_gradient(
            180.0,
            gpui::linear_color_stop(from, 0.0),
            gpui::linear_color_stop(to, 1.0),
        ))
    } else {
        strip.bottom_0().h(dp(EDGE_BOTTOM)).bg(gpui::linear_gradient(
            0.0,
            gpui::linear_color_stop(from, 0.0),
            gpui::linear_color_stop(to, 1.0),
        ))
    }
}
/// The width the player bar assumes before it has measured itself.
pub(crate) const BAR_ASSUMED_W: f32 = 1280.0;

/// The title bar row in `.cached()`: as wide as the window, `TITLE_BAR_H` high.
fn title_style() -> StyleRefinement {
    StyleRefinement::default().w_full().h(dp(crate::titlebar::TITLE_H)).flex_none()
}

/// The update banner in `.cached()`: as wide as the window, `BANNER_H` high.
fn banner_style() -> StyleRefinement {
    StyleRefinement::default().w_full().h(dp(BANNER_H)).flex_none()
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = to_dp(window.viewport_size().width);
        // The Wrapped story takes the whole canvas (D-039): sidebar, deck and player bar step aside while it
        // is open (their widths ease to nothing) and come back as they were when it closes.
        let story = self.history.current() == Page::Wrapped && !self.stage_open;
        let mut layout = self.sidebar.layout(width);
        // The docking of the deck is decided on the sidebar's own width, story or not, so opening the story
        // never moves the deck out of its place.
        let flow = layout.flow;
        if story {
            layout.flow = 0.0;
            layout.overlay = None;
        }
        let intro_frame = self.intro_frame(window, cx);
        self.intro_nudge =
            intro_frame.map_or(gpui::px(0.0), |frame| intro::sidebar_nudge(frame, Ap::of(window)));
        let (side_w, moving) = self.sidebar.width(layout.flow, crate::motion::duration(MOTION_PANEL, cx));
        crate::motion::keep_running(window, moving);
        // The rail's icons only once the width has settled: while it moves the expanded content stays at its
        // full width, clipped and faded by the slot, so nothing jumps (expanding or collapsing).
        let shown_rail = layout.rail && !moving;
        if shown_rail != self.sidebar_rail {
            self.sidebar_rail = shown_rail;
            self.sidebar_view.update(cx, |_, cx| cx.notify());
        }
        let PanelFit { width: panel_full, min: panel_min, max: panel_max, docked } =
            self.right_panel_width(width, flow);
        self.panel_limits = (panel_min, panel_max);
        let content_w = (panel_full - PANEL_GAP).max(now_panel::PANEL_MIN_W);
        if (content_w - self.last_now_panel_w).abs() > 0.5 {
            self.last_now_panel_w = content_w;
            self.now_panel.update(cx, |panel, cx| panel.set_panel_width(content_w, cx));
        }
        if (!docked || width < DECK_AUTO_W) && self.deck_auto && self.panel == Some(SidePanel::Now) {
            // Too narrow for the deck: the capsule is the player.
            self.deck_auto = false;
            self.deck_away = true;
            self.panel = None;
            self.sync_panels(cx);
        } else if docked
            && width >= DECK_AUTO_W
            && self.deck_away
            && self.panel.is_none()
            && self.has_track
            && !self.stage_open
        {
            // Wide again: the deck comes back.
            self.deck_away = false;
            self.deck_auto = true;
            self.panel = Some(SidePanel::Now);
            self.sync_panels(cx);
        }
        let panel_target = if self.panel.is_some() && !story { panel_full } else { 0.0 };
        let panel_ms = if self.panel_drag.is_some() { 0 } else { crate::motion::duration(MOTION_PANEL, cx) };
        let panel_now = std::time::Instant::now();
        let panel_tween = self.panel_tween.get_or_insert_with(|| crate::motion::Tween::at(panel_target));
        panel_tween.set(panel_target, panel_ms, panel_now);
        crate::motion::keep_running(window, panel_tween.running(panel_now));
        let panel_w = panel_tween.value(panel_now).round().min(panel_full);
        // The stage reveal: while it moves the stage lies over page and bar, uncached.
        let now = std::time::Instant::now();
        let stage_moving = self.stage_t.running(now);
        let reveal = self.stage_t.value(now);
        self.stage_reveal.set(reveal);
        crate::motion::keep_running(window, stage_moving);
        if self.stage_moving && !stage_moving {
            // Landed: the cached stage view redraws once with the final reveal, or puts its things away.
            let open = self.stage_open;
            self.stage_view.update(cx, |view, cx| if open { cx.notify() } else { view.put_away(window) });
        }
        self.stage_moving = stage_moving;
        #[cfg(feature = "video")]
        let clip = self.stage_view.update(cx, |view, cx| view.follow_clip(window, cx));
        #[cfg(not(feature = "video"))]
        let clip = 0.0;
        self.clip_moved(clip, cx);
        // The clip has the whole window: nothing under it is drawn, and the bars are its controls.
        let alone = self.clip_alone;
        // The sleeve is in one place: in the bar, on its way or on the table.
        let away = (self.stage_open || stage_moving) && !alone;
        self.bar.update(cx, |bar, cx| bar.set_sleeve_away(away, cx));
        let stage_shown = self.stage_open && !stage_moving;
        self.sync_clip_fullscreen(window, cx);
        self.panel_floats = !docked && self.panel.is_some() && !story;
        // In cache like the pages: they redraw only when what they show changes (`sync_chrome`), not at every
        // frame of the equaliser that `Shell` paints over the pages (BACKLOG 23).
        let lead = layout.flow + psytify_design::tokens::size::frame_margin(width);
        if (lead - self.title_lead).abs() > 0.5 {
            self.title_lead = lead;
            self.title_view.update(cx, |_, cx| cx.notify());
        }
        // A cover that has just arrived may have opened its world.
        self.sync_world(cx);
        let flood_ms = if crate::motion::reduced(cx) { 0 } else { field::FLOOD_MS };
        let ground = self.field.follow(crate::theme::md::planes().room, flood_ms, window);
        let pool = self.stage_view.update(cx, |view, cx| view.ground(window, cx));
        let waiting = self.face_on_its_way(cx);
        if waiting != self.face_waiting {
            self.face_waiting = waiting;
            self.title_view.update(cx, |_, cx| cx.notify());
        }
        let bar = self.title_view.clone().cached(title_style());
        let mut root = div()
            .id("shell")
            .key_context(SHELL_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(ground.base)
            .children((!alone).then(|| ground.paint()).into_iter().flatten())
            .children(pool)
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.move_focus(true, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrev, window, cx| this.move_focus(false, window, cx)))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| this.focus_search(window, cx)))
            .on_action(cx.listener(|_, _: &Quit, _, cx| crate::life::quit(cx)))
            .on_action(
                cx.listener(|this, _: &ToggleQueueAction, _, cx| this.toggle_panel(SidePanel::Queue, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleLyricsAction, _, cx| this.toggle_panel(SidePanel::Lyrics, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleFocusAction, _, cx| this.toggle_focus(cx)))
            .on_action(cx.listener(|this, _: &PasteLink, window, cx| this.paste_link(window, cx)))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.go_back(cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.show(Page::Settings(None), cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| this.step_zoom(Some(true), window, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| this.step_zoom(Some(false), window, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.step_zoom(None, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)))
            .on_action(
                cx.listener(|this, _: &ToggleFullscreen, window, cx| this.toggle_fullscreen(window, cx)),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if this.skip_intro(cx) {
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.menu.is_some() {
                    this.close_menu(cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape"
                    && this.stage_open
                    && this.dialog.is_none()
                    && let Some(panel) = this.stage_panel
                {
                    // In full screen the queue closes first.
                    this.toggle_panel(panel, cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape"
                    && this.panel_floats
                    && !this.stage_open
                    && this.dialog.is_none()
                {
                    this.panel = None;
                    this.sync_panels(cx);
                    cx.notify();
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.dialog.is_none() {
                    // Esc walks back one layer: the stage, whatever it shows, then the window's full screen.
                    match window_mode::escape(this.stage_open, window.is_fullscreen()) {
                        window_mode::Escape::Stage => this.set_focus(false, cx),
                        window_mode::Escape::Window => this.toggle_fullscreen(window, cx),
                        window_mode::Escape::Nothing => return,
                    }
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &GoForward, _, cx| this.go_forward(cx)))
            // The mouse side buttons, as in a browser.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.go_back(cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| this.go_forward(cx)),
            )
            .on_action(cx.listener(|this, _: &TogglePlay, _, cx| {
                this.core.read(cx).playback(psytify_core::command::PlaybackCmd::Toggle);
            }))
            .on_action(cx.listener(|this, _: &NextTrack, _, cx| {
                this.core.read(cx).playback(psytify_core::command::PlaybackCmd::Next);
            }))
            .on_action(cx.listener(|this, _: &PreviousTrack, _, cx| {
                this.core.read(cx).playback(psytify_core::command::PlaybackCmd::Previous);
            }))
            .on_action(cx.listener(|this, _: &ToggleShuffle, _, cx| {
                this.core.read(cx).playback(psytify_core::command::PlaybackCmd::ToggleShuffle);
            }))
            .on_action(cx.listener(|this, _: &CycleRepeat, _, cx| {
                this.core.read(cx).playback(psytify_core::command::PlaybackCmd::CycleRepeat);
            }))
            .children((!alone).then_some(bar));
        #[cfg(feature = "video")]
        {
            root = root.on_action(cx.listener(|this, _: &ToggleVideoFocus, _, cx| this.toggle_video(cx)));
        }
        // The update strip slides open and shut (its height eases in `MOTION_BASE`); cached at its own height,
        // so the download loader redraws only the banner.
        let banner_target = if self.banner_shown && !stage_shown && !alone { BANNER_H } else { 0.0 };
        let banner_h = crate::motion::follow("banner-height", banner_target, MOTION_BASE, window, cx);
        if banner_h > 0.5 {
            root = root.child(
                div()
                    .flex_none()
                    .w_full()
                    .h(dp(banner_h.min(BANNER_H)))
                    .overflow_hidden()
                    .child(self.banner.clone().cached(banner_style())),
            );
        }
        root = if alone {
            root
        } else if stage_shown {
            // The stage takes everything between the title bar and the player bar, with the queue beside it.
            root.child(self.stage_row(width, window, cx))
        } else {
            // The page leaves as the sleeve comes, and comes back as it goes.
            let page = (1.0 - reveal * 1.7).max(0.0);
            let mut below = div().relative().flex_1().min_h_0().flex().flex_col();
            if page > 0.0 {
                let body = self.body(layout, side_w, docked, panel_w, panel_full, ground.still(), cx);
                below = below.child(if stage_moving { body.opacity(page) } else { body });
            }
            if stage_moving {
                below = below.child(
                    div().absolute().top_0().left_0().size_full().occlude().child(self.stage_view.clone()),
                );
            }
            root.child(below)
        };
        // The player bar (D-024): its own row at the foot of the window, under the sidebar, the page, the panel and
        // the stage alike, so nothing opening above it can cover, move or clip it. Cached like the pages: it redraws
        // when it notifies itself (a state change, or a frame while the track plays), not at every `Shell` draw
        // (BACKLOG 23). Over a clip it is one of its controls.
        if !alone && !story {
            root = root.child(self.bar.clone().cached(bar_style()));
        }
        if stage_moving {
            // The sleeve on its way between the bar and the table, over both.
            root = root.children(self.stage_view.update(cx, |view, cx| view.flying(window, cx)));
        }
        // The video stage after the page, panels and immersive view: it paints the frame in the well that the
        // panel or the immersive view marked in this same draw (`VideoStage::well`). A
        // frame redoes `Shell` (the root: GPUI redoes it on every draw) and the stage; the cached views, the
        // panel and the immersive view included, are reused (BACKLOG 41).
        if self.sidebar.drag.is_some() {
            // Window-wide listeners only while the edge is dragged.
            let shell = cx.entity().downgrade();
            root = root.child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        let moved = shell.clone();
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, _, cx| {
                            moved.update(cx, |this, cx| this.drag_sidebar(to_dp(event.position.x), cx)).ok();
                        });
                        let released = shell.clone();
                        window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, cx| {
                            released.update(cx, |this, cx| this.end_sidebar_drag(cx)).ok();
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        if self.panel_drag.is_some() {
            // Window-wide listeners while the right panel's left edge is dragged.
            let shell = cx.entity().downgrade();
            root = root.child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        let moved = shell.clone();
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, _, cx| {
                            // The button went up where no mouse-up reached the window (outside it, over a
                            // menu): the drag is over, whatever was missed.
                            let held = event.pressed_button == Some(MouseButton::Left);
                            moved
                                .update(cx, |this, cx| {
                                    if held {
                                        this.drag_panel(to_dp(event.position.x), cx);
                                    } else {
                                        this.end_panel_drag(cx);
                                    }
                                })
                                .ok();
                        });
                        let released = shell.clone();
                        window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, cx| {
                            released.update(cx, |this, cx| this.end_panel_drag(cx)).ok();
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        #[cfg(feature = "video")]
        {
            root = root.children(self.clip_layer(width, window, cx));
        }

        if let Some(open) = &self.menu {
            // A click outside the menu closes it (and does not reach what is underneath).
            let close = |this: &mut Self,
                         _: &gpui::MouseDownEvent,
                         _: &mut Window,
                         cx: &mut Context<Self>| { this.close_menu(cx) };
            root = root.child(deferred(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(close))
                    .on_mouse_down(MouseButton::Right, cx.listener(close)),
            ));
            // The panel covers the scrim: a click on an entry does not reach the scrim (which closes).
            let group = self.menu_group(open, true, window, cx);
            root = root.child(popup("track-menu", open.at, group));
        } else {
            let exit =
                self.menu_exit.progress(crate::motion::duration(MOTION_FAST, cx), std::time::Instant::now());
            crate::motion::keep_running(window, exit.is_some());
            if let (Some(progress), Some(open)) = (exit, self.menu_exit.value()) {
                let group = self.menu_group(open, false, window, cx);
                root = root.child(crate::components::menu::popup_leaving(
                    "track-menu",
                    open.at,
                    group,
                    Some(progress),
                ));
            }
        }
        let dialog_exit =
            self.dialog_exit.progress(crate::motion::duration(MOTION_BASE, cx), std::time::Instant::now());
        crate::motion::keep_running(window, dialog_exit.is_some());
        let dialog_shown = match (&self.dialog, self.dialog_exit.value()) {
            (Some((dialog, ..)), _) => Some((dialog.clone(), None)),
            (None, Some(dialog)) => dialog_exit.map(|progress| (dialog.clone(), Some(progress))),
            _ => None,
        };
        if let Some((dialog, leaving)) = dialog_shown {
            // The scrim covers the whole window; a click on the scrim closes it, like «Annulla». While it leaves
            // it takes no click.
            let veil = match leaving {
                None => scrim().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.dialog_done(DialogEvent::Cancelled, window, cx)),
                ),
                Some(_) => scrim(),
            };
            let fade = |appear: Appear| match leaving {
                Some(progress) => appear.exiting(progress),
                None => appear,
            };
            root = root.child(deferred(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(fade(Appear::new("dialog-veil", MOTION_BASE, 0, veil).cover()))
                    .child(fade(Appear::new("dialog", MOTION_BASE, -4, dialog))),
            ));
        }
        if let Some(tip) = crate::components::tooltip::ghost(window, cx) {
            root = root.child(deferred(tip));
        }
        if let Some(frame) = intro_frame {
            // Above everything, it takes the clicks: any one ends it.
            let skip = |this: &mut Self, _: &gpui::MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.skip_intro(cx);
            };
            root = root.child(deferred(
                intro::overlay(frame, window)
                    .on_mouse_down(MouseButton::Left, cx.listener(skip))
                    .on_mouse_down(MouseButton::Right, cx.listener(skip)),
            ));
        }
        window_frame(root.children(self.toast(window, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_docks_only_while_the_page_keeps_its_minimum() {
        // 900 dp, rail sidebar: the room beside a 560 dp page is 268 dp, under the 280 floor: it floats.
        assert!(!panel_bounds(900.0, 72.0, false, 400.0).2);
        // 1100 dp with the expanded sidebar: 260 dp of room, it floats too.
        assert!(!panel_bounds(1100.0, 280.0, false, 400.0).2);
        // 1706 dp: plenty.
        let (min, max, docked) = panel_bounds(1706.0, 280.0, false, 400.0);
        assert!(docked && min == now_panel::PANEL_MIN_W && max == now_panel::PANEL_MAX_W);
        // The limit is inclusive.
        assert!(panel_bounds(MIN_PAGE_W + 280.0 + DOCK_FLOOR_W, 280.0, false, 400.0).2);
        assert!(!panel_bounds(MIN_PAGE_W + 280.0 + DOCK_FLOOR_W - 1.0, 280.0, false, 400.0).2);
    }

    #[test]
    fn a_narrow_choice_docks_where_the_default_would_float() {
        // 270 dp of room: the automatic width floats, the owner's 260 dp still docks.
        let window = MIN_PAGE_W + 280.0 + 270.0;
        assert!(!panel_bounds(window, 280.0, false, 400.0).2);
        assert!(panel_bounds(window, 280.0, false, 260.0).2);
    }

    #[test]
    fn the_floating_panel_and_the_tab_planes_keep_their_floor() {
        // Floating: the floor is the floating width, in the shown width and in the drag alike.
        let (min, max, docked) = panel_bounds(800.0, 72.0, false, 260.0);
        assert!(!docked);
        assert_eq!(now_panel::clamp_between(260.0, min, max), FLOATING_PANEL_W);
        assert_eq!(now_panel::clamp_between(540.0, min, max), 540.0_f32.min(max));
        // The queue and the lyrics need the floating width even when there is room to dock.
        let (min, _, docked) = panel_bounds(1706.0, 280.0, true, 260.0);
        assert!(docked);
        assert_eq!(min, FLOATING_PANEL_W);
        // And with less room than that they float rather than squeeze.
        assert!(!panel_bounds(MIN_PAGE_W + 280.0 + FLOATING_PANEL_W - 1.0, 280.0, true, 400.0).2);
    }

    #[test]
    fn the_title_bar_shows_the_account_as_the_core_says() {
        use psytify_core::api::Me;
        use psytify_core::api::social::MyProfile;
        assert_eq!(account_chip(&Account::Unavailable), AccountChip::Hidden);
        assert_eq!(account_chip(&Account::Working), AccountChip::Working);
        assert_eq!(account_chip(&Account::SignedOut), AccountChip::SignedOut);
        let mut me = Me { user_id: "u".to_owned(), admin: false, profile: None };
        assert_eq!(
            account_chip(&Account::SignedIn(me.clone())),
            AccountChip::SignedIn { avatar: None, name: "Il tuo account".into() }
        );
        me.profile = Some(MyProfile {
            handle: "psy".to_owned(),
            display_name: "Psy".to_owned(),
            avatar_url: None,
            share_activity: true,
        });
        let social = SocialView { account: Account::SignedIn(me.clone()), ..SocialView::default() };
        assert_eq!(own_handle(&social).as_deref(), Some("psy"));
        assert_eq!(account_chip(&social.account), AccountChip::SignedIn { avatar: None, name: "Psy".into() });
        assert_eq!(incoming(&social), 0);
    }

    #[cfg(feature = "video")]
    #[test]
    fn the_clip_shows_in_one_media_slot_at_a_time() {
        let now = Some(SidePanel::Now);
        assert_eq!(video_surface(now, None, true), Some(Surface::Panel));
        assert_eq!(video_surface(now, None, false), None, "the clip is off: the cover");
        assert_eq!(video_surface(Some(SidePanel::Queue), None, true), None, "another tab hides the slot");
        assert_eq!(video_surface(None, None, true), None);
        // The stage covers the panel, and has a choice of its own.
        assert_eq!(video_surface(now, Some(true), true), Some(Surface::Stage));
        assert_eq!(video_surface(None, Some(true), false), Some(Surface::Stage));
        assert_eq!(video_surface(now, Some(false), true), None, "the turntable: no clip is decoded");
    }

    #[test]
    fn the_panel_tabs_are_in_order_and_toggle() {
        assert_eq!(SidePanel::ALL.map(SidePanel::label), ["In riproduzione", "Testo", "Coda"]);
        assert_eq!(SidePanel::Queue.ix(), 2);
        assert_eq!(toggled(Some(SidePanel::Now), SidePanel::Now), None);
        assert_eq!(toggled(Some(SidePanel::Now), SidePanel::Lyrics), Some(SidePanel::Lyrics));
    }

    #[test]
    fn the_queue_and_the_lyrics_share_the_panel() {
        // A button opens its tab, or closes the panel if that tab was open.
        assert_eq!(toggled(None, SidePanel::Lyrics), Some(SidePanel::Lyrics));
        assert_eq!(toggled(Some(SidePanel::Queue), SidePanel::Lyrics), Some(SidePanel::Lyrics));
        assert_eq!(toggled(Some(SidePanel::Lyrics), SidePanel::Lyrics), None);
        assert_eq!(toggled(Some(SidePanel::Lyrics), SidePanel::Queue), Some(SidePanel::Queue));
    }

    #[test]
    fn deep_links_parse_listen_and_jam_urls() {
        let id = uuid::Uuid::from_u128(0x1234_5678_9abc_def0_1234_5678_9abc_def0);
        assert_eq!(
            parse_deep_link(&format!("psytify://listen?track={id}&t=1700000000000")),
            Some(DeepLink::Listen { track_id: id, seek: DeepLinkSeek::StartedAtEpochMs(1_700_000_000_000) })
        );
        assert_eq!(
            parse_deep_link(&format!("psytify://listen?track={id}&at=45000")),
            Some(DeepLink::Listen { track_id: id, seek: DeepLinkSeek::PositionMs(45_000) })
        );
        assert_eq!(
            parse_deep_link("psytify://jam/ABCD12"),
            Some(DeepLink::Jam { code: "ABCD12".to_owned() })
        );
        assert_eq!(
            parse_deep_link("psytify://listen?jam=XYZ999"),
            Some(DeepLink::Jam { code: "XYZ999".to_owned() })
        );
        assert_eq!(parse_deep_link("psytify://listen?track=not-a-uuid"), None);
        assert_eq!(parse_deep_link("https://example.com/listen"), None);
        assert_eq!(
            parse_deep_link(&format!("psytify://playlist/mario/{id}")),
            Some(DeepLink::Playlist { handle: "mario".to_owned(), id })
        );
        assert_eq!(
            parse_deep_link("psytify://collab/INVITE42"),
            Some(DeepLink::Collab { invite_code: "INVITE42".to_owned() })
        );
    }
}
