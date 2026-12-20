//! A person's profile (`Page::Profile`), your own too: the Moonlit hero head (D-017) with the round avatar, the
//! name as the display title, «@name · N amici» and the relation button (Modifica profilo, Amici, Accetta la
//! richiesta, Richiesta inviata, Aggiungi agli amici); the «Sta ascoltando» soft card with the cover and
//! «Ascolta»; then plain section titles over soft rows: the most played artists as a ranking, the recent
//! listens as track rows (`TrackRow`), the public playlists, which open their page, and the mutual friends. A stranger's activity is
//! private and the page says so. Everything sits at the frame margins and enters with the page-enter move.
//!
//! The social view keeps one open (`SocialView::open`): `Shell` asks for `OpenProfile` when the page opens,
//! and the page shows it only if it is its handle's (else the skeleton). Texts are rebuilt when the open
//! profile or a request for it changes. `render` does not read the snapshot.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, ElementId, Entity, EventEmitter, IntoElement, ListState, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, list,
};
use psytify_core::api::Track;
use psytify_core::api::social::{NowPlaying, Relation, UserPage};
use psytify_core::catalog::Load;
use psytify_core::collab::PublicPlaylist;
use psytify_core::command::{CollabCmd, LibraryCmd, PlaybackCmd, SocialCmd};
use psytify_core::snapshot::{CollabView, DownloadsView, OpenProfile, SocialView};
use psytify_design::identity;
use psytify_design::sprite;
use psytify_design::tokens::color::{TEXT_PRIMARY, TEXT_SECONDARY};
use psytify_design::tokens::size::cover::ART_SHORTCUT;
use psytify_design::tokens::space::{SPACE_2, SPACE_3, SPACE_5, SPACE_9};
use psytify_design::tokens::type_::{TYPE_ARTIST, TYPE_BODY, TYPE_HEADING, TYPE_TRACK_TITLE};
use uuid::Uuid;

use super::Page;
use super::PageEvent;
use super::album_page::failure;
use super::page_frame::PageFrame;
use super::page_list::{new_list, remeasure_header, set_rows, to_top};
use super::people::{QuickMenu, at, attach_menu, copy_handle, friends, plays};
use super::playlist_dialog::DialogRequest;
use super::track_list::{
    RowText, download_command, download_state, now_playing, plays as row_plays, with_links,
};
use super::track_menu::TrackMenu;
use crate::components::badge::live_kicker;
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::frame::{Frame, measure};
use crate::components::indicators::PlayState;
use crate::components::list_row::{ListRow, RowArt};
use crate::components::menu::{MenuItem, MenuPanel};
use crate::components::navigation::{SOFT_HOVER, SOFT_PRESSED};
use crate::components::overlay::EmptyState;
use crate::components::page_header::{HeaderArt, PageHeader};
use crate::components::person_row::{PersonRow, Status};
use crate::components::playing_spot::PlayingSpot;
use crate::components::section::{Note, note_at, title_meta_at};
use crate::components::tile::Cover;
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::md::shape::inset_ring;
use crate::theme::{IdText, TypeStyle, col, dp, md, r};

/// The album column of the recent listens shows from this inner width (dp) up.
const ALBUM_COLUMN_MIN: f32 = 640.0;
/// The «Sta ascoltando» card keeps a readable width on a wide canvas.
const PRESENCE_MAX_W: f32 = 640.0;
/// Top-artist circular card portrait diameter and card padding.
const ARTIST_PHOTO: f32 = 148.0;
const ARTIST_CARD_PAD: f32 = 10.0;
const ARTIST_CARD_W: f32 = ARTIST_PHOTO + 2.0 * ARTIST_CARD_PAD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    TopArtists,
    Recent,
    Playlists,
    Mutual,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::TopArtists => "Artisti più ascoltati",
            Self::Recent => "Ascolti recenti",
            Self::Playlists => "Playlist pubbliche",
            Self::Mutual => "Amici in comune",
        }
    }

    fn meta(self) -> &'static str {
        match self {
            Self::TopArtists => "ultimi 30 giorni",
            _ => "",
        }
    }
}

/// One row after the head, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Presence,
    Heading(Section),
    TopArtistsGrid,
    Recent(usize),
    NoListens,
    /// The activity is for friends only.
    Private,
    Playlist(usize),
    Mutual(usize),
}

/// The profile's rows (`playlists`: how many public playlists are listed, from the account and from the share
/// site together). Pure.
fn plan(page: &UserPage, recent: usize, playlists: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    match &page.activity {
        Some(activity) => {
            if activity.now_playing.is_some() {
                rows.push(Row::Presence);
            }
            if !activity.top_artists.is_empty() {
                rows.push(Row::Heading(Section::TopArtists));
                rows.push(Row::TopArtistsGrid);
            }
            rows.push(Row::Heading(Section::Recent));
            if recent == 0 {
                rows.push(Row::NoListens);
            }
            rows.extend((0..recent).map(Row::Recent));
        }
        None if page.relation != Relation::Me => rows.push(Row::Private),
        None => {}
    }
    if playlists > 0 {
        rows.push(Row::Heading(Section::Playlists));
        rows.extend((0..playlists).map(Row::Playlist));
    }
    if !page.mutual_friends.is_empty() {
        rows.push(Row::Heading(Section::Mutual));
        rows.extend((0..page.mutual_friends.len()).map(Row::Mutual));
    }
    rows
}

/// What the relation button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RelationClick {
    /// Asks for friendship (`true`) or withdraws the request (`false`) at once.
    Send(bool),
    /// Removes a friend, but asks for confirmation first (the owner's decision: one click was too little).
    ConfirmUnfriend,
}

/// The relation button in the head: the text, the icon and what it does. `None` for one's own profile
/// (there is «Modifica profilo»).
fn relation_action(relation: Relation) -> Option<(&'static str, Option<&'static str>, RelationClick)> {
    match relation {
        Relation::Me => None,
        Relation::Friend => Some(("Amici", Some(sprite::ICON_CHECK), RelationClick::ConfirmUnfriend)),
        Relation::Incoming => Some(("Accetta la richiesta", None, RelationClick::Send(true))),
        Relation::Outgoing => Some(("Richiesta inviata", None, RelationClick::Send(false))),
        Relation::None => Some(("Aggiungi agli amici", Some(sprite::ICON_PLUS), RelationClick::Send(true))),
    }
}

/// What the profile page of `handle` shows, from the social view.
#[derive(Clone, Debug)]
enum Shown {
    Loading,
    Missing,
    Failed(SharedString),
    Ready(Arc<OpenProfile>),
}

fn shown(view: &SocialView, handle: &str) -> Shown {
    match &view.open {
        Some((open, Load::Ready(profile))) if open == handle => Shown::Ready(Arc::clone(profile)),
        Some((open, Load::Failed(error))) if open == handle => {
            if error.is_not_found() {
                Shown::Missing
            } else {
                Shown::Failed(error.to_string().into())
            }
        }
        _ => Shown::Loading,
    }
}

/// The same state (so the texts are not redone): the same published profile, or the same load.
fn same(a: &Shown, b: &Shown) -> bool {
    match (a, b) {
        (Shown::Ready(a), Shown::Ready(b)) => Arc::ptr_eq(a, b),
        (Shown::Loading, Shown::Loading) | (Shown::Missing, Shown::Missing) => true,
        (Shown::Failed(a), Shown::Failed(b)) => a == b,
        _ => false,
    }
}

/// A top-artist card's ready data.
#[derive(Clone, Debug)]
struct TopArtistCard {
    id: Uuid,
    name: SharedString,
    plays: SharedString,
    cover_url: Option<SharedString>,
}

/// Defensively deduplicates recent listens by `track.id`, preserving newest-first order. Pure.
fn dedup_recent(recent: &[Track]) -> Arc<[Track]> {
    let mut seen = HashSet::with_capacity(recent.len());
    let unique: Vec<Track> = recent.iter().filter(|track| seen.insert(track.id)).cloned().collect();
    Arc::from(unique)
}

/// The public playlists of a profile as rows (id, name, detail): the account's, then the share site's that the
/// account does not list. The share site takes any handle as the owner's, so one of its playlists says
/// «non verificata» unless `verified` holds it (this device has its owner token). Pure.
fn public_playlists(
    page: &UserPage,
    shared: &[PublicPlaylist],
    verified: &HashSet<Uuid>,
) -> Vec<(Uuid, SharedString, SharedString)> {
    let tracks = |track_count: u64| -> String {
        if track_count == 1 { "1 brano".to_owned() } else { format!("{track_count} brani") }
    };
    let detail =
        |track_count: u64| -> SharedString { format!("Playlist pubblica · {}", tracks(track_count)).into() };
    let shared_detail = |id: Uuid, track_count: u64| -> SharedString {
        if verified.contains(&id) {
            detail(track_count)
        } else {
            format!("Link condiviso, non verificata · {}", tracks(track_count)).into()
        }
    };
    let known: HashSet<Uuid> = page.playlists.iter().map(|playlist| playlist.id).collect();
    page.playlists
        .iter()
        .map(|playlist| (playlist.id, playlist.name.clone().into(), detail(u64::from(playlist.track_count))))
        .chain(shared.iter().filter(|playlist| !known.contains(&playlist.id)).map(|playlist| {
            (
                playlist.id,
                playlist.title.clone().into(),
                shared_detail(playlist.id, u64::try_from(playlist.track_count).unwrap_or(0)),
            )
        }))
        .collect()
}

/// A profile's ready texts.
#[derive(Clone, Debug, Default)]
struct Texts {
    meta: SharedString,
    avatar: Option<SharedString>,
    name: SharedString,
    presence: Option<(NowPlaying, RowText)>,
    artists: Vec<TopArtistCard>,
    recent_tracks: Arc<[Track]>,
    recent: Vec<RowText>,
    playlists: Vec<(Uuid, SharedString, SharedString)>,
    mutual: Vec<(String, SharedString, Option<SharedString>)>,
}

impl Texts {
    /// `shared`: the playlists the person put on the share site as public; those the account already lists are
    /// not shown twice.
    fn of(open: &OpenProfile, shared: &[PublicPlaylist], verified: &HashSet<Uuid>) -> Self {
        let page = &open.page;
        let activity = page.activity.as_ref();
        let recent_tracks = dedup_recent(&open.recent);
        let mut fallback_covers: HashMap<Uuid, SharedString> = HashMap::new();
        if let Some(now) = activity.and_then(|a| a.now_playing.as_ref())
            && let Some(url) = now.track.cover_url.as_ref()
        {
            fallback_covers.entry(now.track.artist.id).or_insert_with(|| SharedString::from(url.clone()));
        }
        for track in recent_tracks.iter() {
            if let Some(url) = track.cover_url.as_ref() {
                fallback_covers.entry(track.artist.id).or_insert_with(|| SharedString::from(url.clone()));
            }
        }
        Self {
            meta: format!("@{} · {}", page.profile.handle, friends(page.friend_count)).into(),
            avatar: page.profile.avatar_url.clone().map(Into::into),
            name: page.profile.display_name.clone().into(),
            presence: activity.and_then(|activity| activity.now_playing.clone()).map(|now| {
                let text = RowText::of(&now.track);
                (now, text)
            }),
            artists: activity
                .map(|activity| {
                    activity
                        .top_artists
                        .iter()
                        .map(|artist| TopArtistCard {
                            id: artist.id,
                            name: artist.name.clone().into(),
                            plays: plays(artist.plays).into(),
                            cover_url: artist
                                .cover_url
                                .clone()
                                .map(SharedString::from)
                                .or_else(|| fallback_covers.get(&artist.id).cloned()),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            recent: recent_tracks.iter().map(RowText::of).collect(),
            recent_tracks,
            playlists: public_playlists(page, shared, verified),
            mutual: page
                .mutual_friends
                .iter()
                .map(|p| {
                    (p.handle.clone(), p.display_name.clone().into(), p.avatar_url.clone().map(Into::into))
                })
                .collect(),
        }
    }
}

pub struct ProfilePage {
    core: Entity<CoreModel>,
    handle: String,
    shown: Shown,
    /// A friendship request for this person is in flight.
    busy: bool,
    rows: Vec<Row>,
    texts: Texts,
    /// The public playlists of `handle` on the share site (`CollabView::profile_playlists`).
    shared: Arc<[PublicPlaylist]>,
    /// The share site's playlists this device owns (it has their owner token): the only ones known to be this
    /// person's.
    verified: HashSet<Uuid>,
    downloads: Arc<DownloadsView>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<(Uuid, PlayState)>,
    list: ListState,
    frame: PageFrame,
    spot: PlayingSpot,
    menu: QuickMenu<usize>,
    _changes: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MutualQuick {
    Profile,
    Invite,
    Copy,
}

impl EventEmitter<PageEvent> for ProfilePage {}

impl ProfilePage {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        Self {
            handle: String::new(),
            shown: Shown::Loading,
            busy: false,
            rows: Vec::new(),
            texts: Texts::default(),
            shared: Arc::from([]),
            verified: HashSet::new(),
            downloads: Arc::clone(&snapshot.downloads),
            liked: core.read(cx).liked(),
            now: now_playing(&snapshot.playback),
            list: new_list(0),
            frame: PageFrame::default(),
            spot: PlayingSpot::new(),
            menu: QuickMenu::new(cx),
            core,
            _changes: changes,
        }
    }

    /// This view's equalizer spot, for `Shell`'s layer.
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    /// The page comes into view (`Shell::page_shown`).
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        cx.notify();
    }

    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame != self.frame.frame {
            self.frame.frame = frame;
            cx.notify();
        }
    }

    /// Shows `handle`'s profile and asks the core for it (nothing happens if it is open and ready).
    pub fn show(&mut self, handle: &str, cx: &mut Context<Self>) {
        self.core.read(cx).social(SocialCmd::OpenProfile(handle.to_owned()));
        // The playlists the person made public on the share site: always asked for again, they are quick and a
        // playlist may have been made public since the page was last open.
        self.core.read(cx).collab(CollabCmd::LoadPublicPlaylists { handle: handle.to_owned() });
        if handle == self.handle {
            return;
        }
        self.handle = handle.to_owned();
        self.shared = Arc::from([]);
        self.menu.clear();
        to_top(&self.list);
        let view = self.core.read(cx).social_view();
        self.take(&view);
        self.take_shared(&self.core.read(cx).snapshot().collab.clone());
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu.close(window, cx);
        cx.notify();
    }

    fn mutual_action(&mut self, ix: usize, action: MutualQuick, window: &mut Window, cx: &mut Context<Self>) {
        self.menu.close(window, cx);
        cx.notify();
        let Some((handle, _, _)) = self.texts.mutual.get(ix).cloned() else { return };
        match action {
            MutualQuick::Profile => cx.emit(PageEvent::OpenProfile(handle)),
            MutualQuick::Invite => self.core.read(cx).social(SocialCmd::InviteToJam(vec![handle])),
            MutualQuick::Copy => copy_handle(&handle, cx),
        }
    }

    fn mutual_panel(&self, ix: usize, cx: &mut Context<Self>) -> Option<MenuPanel> {
        self.texts.mutual.get(ix)?;
        let item =
            |id: &'static str, label: &'static str, icon: &'static str, action: MutualQuick| {
                MenuItem::new(id, label).icon(icon).on_click(cx.listener(
                    move |this, _: &ClickEvent, window, cx| this.mutual_action(ix, action, window, cx),
                ))
            };
        Some(
            MenuPanel::new()
                .item(item("profile-quick-open", "Apri profilo", sprite::ICON_ACCOUNT, MutualQuick::Profile))
                .item(item(
                    "profile-quick-invite",
                    "Invita nella jam",
                    sprite::ICON_PEOPLE,
                    MutualQuick::Invite,
                ))
                .item(item("profile-quick-copy", "Copia nome utente", sprite::ICON_COPY, MutualQuick::Copy)),
        )
    }

    /// Takes the new view; `true` if what is shown has changed.
    fn take(&mut self, view: &SocialView) -> bool {
        let next = shown(view, &self.handle);
        let busy = view.pending.contains(&self.handle);
        if same(&next, &self.shown) && busy == self.busy {
            return false;
        }
        if !same(&next, &self.shown) {
            match &next {
                Shown::Ready(open) => {
                    self.texts = Texts::of(open, &self.shared, &self.verified);
                    self.rows = plan(&open.page, self.texts.recent.len(), self.texts.playlists.len());
                }
                _ => {
                    self.texts = Texts::default();
                    self.rows.clear();
                }
            }
            set_rows(&self.list, self.rows.len());
        }
        self.shown = next;
        self.busy = busy;
        remeasure_header(&self.list);
        true
    }

    /// Takes the share site's list for this profile; `true` if the rows changed with it.
    fn take_shared(&mut self, collab: &CollabView) -> bool {
        let next: Arc<[PublicPlaylist]> = match &collab.profile_playlists {
            Some(listed) if listed.handle.eq_ignore_ascii_case(&self.handle) => {
                Arc::from(listed.playlists.clone())
            }
            _ => Arc::from([]),
        };
        let verified: HashSet<Uuid> = collab
            .playlists
            .values()
            .filter(|info| info.role == psytify_core::collab::CollabRole::Owner)
            .map(|info| info.remote_playlist_id)
            .collect();
        if *next == *self.shared && verified == self.verified {
            return false;
        }
        self.shared = next;
        self.verified = verified;
        if let Shown::Ready(open) = &self.shown {
            self.texts = Texts::of(open, &self.shared, &self.verified);
            self.rows = plan(&open.page, self.texts.recent.len(), self.texts.playlists.len());
            set_rows(&self.list, self.rows.len());
            remeasure_header(&self.list);
        }
        true
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let mut dirty = false;
        if changed.social {
            dirty |= self.take(&core.read(cx).social_view());
        }
        if changed.collab {
            dirty |= self.take_shared(&core.read(cx).snapshot().collab);
        }
        let snapshot = core.read(cx).snapshot();
        if changed.library {
            let liked = core.read(cx).liked();
            if !Arc::ptr_eq(&liked, &self.liked) {
                self.liked = liked;
                dirty = true;
            }
        }
        if changed.downloads && !Arc::ptr_eq(&snapshot.downloads, &self.downloads) {
            self.downloads = Arc::clone(&snapshot.downloads);
            dirty = true;
        }
        if changed.playback {
            let now = now_playing(&snapshot.playback);
            if now != self.now {
                self.now = now;
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    fn open(&self) -> Option<&Arc<OpenProfile>> {
        match &self.shown {
            Shown::Ready(open) => Some(open),
            _ => None,
        }
    }

    /// Opens the listener's Wrapped story (`Page::Wrapped`).
    pub(crate) fn open_wrapped(&self, cx: &mut Context<Self>) {
        cx.emit(PageEvent::Open(Page::Wrapped));
    }

    fn header(&self, open: &OpenProfile, cx: &mut Context<Self>) -> AnyElement {
        let mut header =
            PageHeader::new(HeaderArt::Avatar(self.texts.avatar.clone()), "Profilo", self.texts.name.clone())
                .margin(self.frame.margin())
                .hero()
                .room(self.frame.frame.inner)
                .meta(self.texts.meta.clone());
        let relation = open.page.relation;
        match relation_action(relation) {
            None => {
                header = header.action(
                    Button::new("profile-edit", "Modifica profilo")
                        .secondary()
                        .icon(sprite::ICON_EDIT)
                        .on_click(
                            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::OpenAccountSettings)),
                        ),
                );
                // Only while the Wrapped is open (28 November to 15 January).
                if psytify_core::wrapped::wrapped_available() {
                    header = header.action(
                        Button::new("profile-wrapped", "Il tuo Wrapped")
                            .primary()
                            .icon(sprite::ICON_SPARKLE)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_wrapped(cx))),
                    );
                }
            }
            Some((label, icon, click)) => {
                let handle = open.page.profile.handle.clone();
                let name = open.page.profile.display_name.clone();
                let mut button = Button::new("profile-relation", label)
                    .loading(self.busy)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| match click {
                        RelationClick::Send(add) => {
                            this.core
                                .read(cx)
                                .social(SocialCmd::FriendAction { handle: handle.clone(), add });
                        }
                        RelationClick::ConfirmUnfriend => {
                            cx.emit(PageEvent::Dialog(DialogRequest::Unfriend {
                                handle: handle.clone(),
                                name: name.clone(),
                            }));
                        }
                    }));
                button = if relation == Relation::Outgoing { button.ghost() } else { button.secondary() };
                if let Some(icon) = icon {
                    button = button.icon(icon);
                }
                header = header.action(button);
            }
        }
        header.into_any_element()
    }

    fn presence(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (now, text) = self.texts.presence.clone()?;
        // The state as a quiet mono kicker: a round dot while it plays (a shape and a word), none in pause.
        let kicker = live_kicker(if now.paused { "In pausa" } else { "Sta ascoltando" }, !now.paused);
        let track = now.track.clone();
        let card = Card::new().soft().child(
            div()
                .flex()
                .items_center()
                .gap(dp(SPACE_5))
                .child(Cover::new(ART_SHORTCUT).url(text.cover_url.clone()).radius(identity::shape::SOFT))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(dp(SPACE_2))
                        .child(kicker)
                        .child(
                            div()
                                .type_role(TYPE_TRACK_TITLE)
                                .text_color(col(TEXT_PRIMARY))
                                .truncate()
                                .child(text.title.clone()),
                        )
                        .child(
                            div()
                                .type_role(TYPE_ARTIST)
                                .text_color(col(TEXT_SECONDARY))
                                .truncate()
                                .child(text.artist.clone()),
                        ),
                )
                .child(
                    Button::new("profile-listen", "Ascolta").secondary().icon(sprite::ICON_PLAY).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let tracks: Arc<[Track]> = Arc::from(vec![track.clone()]);
                            this.core.read(cx).playback(PlaybackCmd::Play { tracks, start: 0 });
                        }),
                    ),
                ),
        );
        Some(
            div()
                .px(dp(self.frame.margin()))
                .pt(dp(SPACE_3))
                .pb(dp(SPACE_5))
                .child(div().max_w(dp(PRESENCE_MAX_W)).child(card))
                .into_any_element(),
        )
    }

    fn recent(&self, ix: usize, wide: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let track = self.texts.recent_tracks.get(ix)?;
        let text = self.texts.recent.get(ix)?;
        let data = TrackData {
            index: u32::try_from(ix + 1).unwrap_or(u32::MAX),
            title: text.title.clone(),
            artist: text.artist.clone(),
            album: text.album.clone(),
            duration: text.duration.clone(),
            liked: self.liked.contains(&track.id),
            download: download_state(&self.downloads, track),
            available: true,
            cover_url: text.cover_url.clone(),
        };
        let (liked, download, menu) = (track.clone(), track.clone(), track.clone());
        let mut row = TrackRow::new(("profile-recent", ix), data)
            .soft()
            .show_album(wide)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if row_plays(event) {
                    this.play_recent(ix, cx);
                }
            }))
            .on_like(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).library(LibraryCmd::ToggleLike(liked.clone()));
            }))
            .on_download(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).downloads(download_command(&this.downloads, &download));
            }))
            .on_more(cx.listener(move |_, event: &ClickEvent, _, cx| {
                cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                    track: menu.clone(),
                    at: event.position(),
                    from_playlist: None,
                })));
            }));
        row = with_links(row, track, cx);
        if let Some((id, state)) = self.now
            && id == track.id
        {
            row = row.playing_at(state, &self.spot);
        }
        Some(self.frame.row(row))
    }

    /// Double click on a listen: the queue becomes the recent listens from there; on the playing track,
    /// play or pause.
    fn play_recent(&self, start: usize, cx: &gpui::App) {
        let core = self.core.read(cx);
        match (self.texts.recent_tracks.get(start), self.now) {
            (Some(track), Some((id, _))) if track.id == id => core.playback(PlaybackCmd::Toggle),
            _ => core.playback(PlaybackCmd::Play { tracks: Arc::clone(&self.texts.recent_tracks), start }),
        }
    }

    fn top_artists_grid(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let scheme = md::scheme();
        let margin = self.frame.margin();
        let cards = self.texts.artists.iter().enumerate().map(|(ix, artist)| {
            let id = artist.id;
            let wired = wire(&ElementId::from(("profile-artist", ix)), false, Preview::Live, window, cx);
            let v = wired.visual;
            let bg = if v.pressed {
                Some(md::alpha(scheme.on_surface, SOFT_PRESSED))
            } else if v.hover_t > 0.0 {
                Some(md::alpha(scheme.on_surface, SOFT_HOVER * v.hover_t))
            } else {
                None
            };
            let photo_veil = if v.pressed {
                Some(md::alpha(scheme.on_surface, 0.10))
            } else if v.hover_t > 0.0 {
                Some(md::alpha(scheme.on_surface, 0.06 * v.hover_t))
            } else {
                None
            };
            let rank = div()
                .px(dp(6.0))
                .h(dp(20.0))
                .rounded(r(identity::shape::PILL))
                .bg(md::alpha(scheme.surface_container_highest, 0.92))
                .flex()
                .items_center()
                .justify_center()
                .id_type(identity::typography::METADATA)
                .text_color(md::c(if ix == 0 { scheme.primary } else { scheme.on_surface }))
                .child(format!("#{:02}", ix + 1));
            let mut portrait = div()
                .relative()
                .flex_none()
                .size(dp(ARTIST_PHOTO))
                .child(Cover::new(ARTIST_PHOTO).url(artist.cover_url.clone()).circle());
            if let Some(veil) = photo_veil {
                portrait = portrait.child(
                    div().absolute().top_0().left_0().size_full().rounded(r(identity::shape::ROUND)).bg(veil),
                );
            }
            portrait = portrait.child(div().absolute().top_0().left_0().child(rank));
            let mut name = div()
                .w_full()
                .pt(dp(identity::space::S3))
                .id_type(identity::typography::TRACK_TITLE)
                .text_color(md::c(scheme.on_surface))
                .truncate()
                .text_center()
                .child(artist.name.clone());
            if v.hovered {
                name = name.underline();
            }
            let plays_label = div()
                .w_full()
                .id_type(identity::typography::METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .truncate()
                .text_center()
                .child(artist.plays.clone());
            let mut card = wired
                .element
                .relative()
                .flex_none()
                .w(dp(ARTIST_CARD_W))
                .p(dp(ARTIST_CARD_PAD))
                .rounded(r(identity::shape::TILE))
                .flex()
                .flex_col()
                .items_center()
                .child(portrait)
                .child(name)
                .child(plays_label)
                .child(inset_ring(identity::shape::TILE, wired.focus.clone(), v.force_ring));
            if let Some(bg) = bg {
                card = card.bg(bg);
            }
            let on_click = Some(std::rc::Rc::new(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(PageEvent::Open(Page::Artist(id)));
            })) as OnClick);
            with_click(card, on_click).into_any_element()
        });
        div()
            .w_full()
            .px(dp((margin - ARTIST_CARD_PAD).max(0.0)))
            .pt(dp(identity::space::S2))
            .pb(dp(identity::space::S5))
            .flex()
            .flex_wrap()
            .gap(dp(identity::space::S2))
            .children(cards)
            .into_any_element()
    }

    fn row(&self, row: Row, wide: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let margin = self.frame.margin();
        Some(match row {
            Row::Presence => return self.presence(cx),
            Row::Heading(section) => {
                title_meta_at(section.title().into(), section.meta().into(), margin).into_any_element()
            }
            Row::TopArtistsGrid => self.top_artists_grid(window, cx),
            Row::Recent(ix) => return self.recent(ix, wide, cx),
            Row::NoListens => note_at(Note::empty("Ancora nessun ascolto."), margin)
            .into_any_element(),
            Row::Private => div()
                .px(dp(margin))
                .py(dp(SPACE_5))
                .flex()
                .flex_col()
                .gap(dp(SPACE_2))
                .child(
                    div()
                        .type_role(TYPE_HEADING)
                        .text_color(col(TEXT_PRIMARY))
                        .child("L'attività è per gli amici"),
                )
                .child(div().max_w(measure(TYPE_BODY)).type_role(TYPE_BODY).text_color(col(TEXT_SECONDARY)).child(
                    "Quando siete amici vedi cosa ascolta, gli ascolti recenti e i suoi artisti preferiti.",
                ))
                .into_any_element(),
            Row::Playlist(ix) => {
                let (id, name, detail) = self.texts.playlists.get(ix)?.clone();
                let handle = self.handle.clone();
                self.frame.row(
                    ListRow::new(("profile-playlist", ix), RowArt::Sprite(sprite::ICON_LIST), name)
                        .inset(SPACE_3)
                        .soft()
                        .detail(detail)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::OpenFriendPlaylist { handle: handle.clone(), id })
                        })),
                )
            }
            Row::Mutual(ix) => {
                let (handle, name, avatar) = self.texts.mutual.get(ix)?.clone();
                self.frame.row(
                    PersonRow::new(("profile-mutual", ix), name, Status::Plain(at(&handle)))
                        .avatar(avatar)
                        .on_menu(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            this.menu.open(ix, event.position(), window, cx);
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::OpenProfile(handle.clone()))
                        })),
                )
            }
        })
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let element = match ix.checked_sub(1) {
            None => self.open().cloned().map(|open| self.header(&open, cx)),
            Some(row) => {
                let wide = self.frame.frame.inner >= ALBUM_COLUMN_MIN;
                self.rows.get(row).copied().and_then(|r| self.row(r, wide, window, cx))
            }
        };
        let element = element.unwrap_or_else(|| div().into_any_element());
        // The head, then one step per section.
        let section = ix.checked_sub(1).map_or(0, |row| {
            1 + self.rows.iter().take(row + 1).filter(|row| matches!(row, Row::Heading(_))).count()
        });
        self.frame.wrap(element, section, window)
    }
}

impl Render for ProfilePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.spot.clear();
        self.frame.begin(window, Some(&self.list));
        let page = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(crate::theme::md::window())
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame));
        match &self.shown {
            Shown::Loading => page.child(PageHeader::loading_hero(true, self.frame.margin())),
            Shown::Missing => page.child(
                div().flex_1().flex().justify_center().pt(dp(SPACE_9)).child(
                    EmptyState::crate_(
                        "Questa persona non esiste più",
                        "Forse ha chiuso l'account o cambiato nome utente.",
                    )
                    .action(Button::new("profile-friends", "Vai agli amici").on_click(
                        cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Friends))),
                    )),
                ),
            ),
            Shown::Failed(error) => page.child(failure(
                "profile-retry",
                error.clone(),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).social(SocialCmd::ReloadProfile)
                }),
            )),
            Shown::Ready(_) => {
                let list = list(
                    self.list.clone(),
                    cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
                )
                .size_full();
                let page = page.child(div().flex_1().min_h_0().child(list));
                if let Some((&ix, at)) = self.menu.current()
                    && let Some(panel) = self.mutual_panel(ix, cx)
                {
                    attach_menu(
                        page,
                        "profile-menu",
                        at,
                        self.menu.focus(),
                        panel,
                        Self::close_menu,
                        window,
                        cx,
                    )
                } else {
                    page
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use psytify_core::api::models::fixtures;
    use psytify_core::api::social::{Activity, PlaylistSummary, Profile, TopArtist};
    use psytify_core::error::AppError;

    use super::*;

    fn person(handle: &str) -> Profile {
        Profile { handle: handle.to_owned(), display_name: handle.to_owned(), avatar_url: None }
    }

    fn user(relation: Relation, activity: Option<Activity>) -> UserPage {
        UserPage {
            profile: person("luca"),
            relation,
            friend_count: 1,
            mutual_friends: vec![person("sara")],
            playlists: vec![PlaylistSummary {
                id: Uuid::nil(),
                name: "Sera".to_owned(),
                track_count: 1,
                cover_url: None,
            }],
            activity,
        }
    }

    #[test]
    fn a_friend_shows_what_they_play_their_artists_and_listens() {
        let activity = Activity {
            now_playing: Some(NowPlaying { track: fixtures::track(1), position_ms: 0, paused: false }),
            recent: Vec::new(),
            top_artists: vec![TopArtist {
                id: Uuid::nil(),
                name: "Marea".to_owned(),
                plays: 3,
                cover_url: None,
            }],
        };
        assert_eq!(
            plan(&user(Relation::Friend, Some(activity)), 2, 1),
            vec![
                Row::Presence,
                Row::Heading(Section::TopArtists),
                Row::TopArtistsGrid,
                Row::Heading(Section::Recent),
                Row::Recent(0),
                Row::Recent(1),
                Row::Heading(Section::Playlists),
                Row::Playlist(0),
                Row::Heading(Section::Mutual),
                Row::Mutual(0),
            ]
        );
    }

    #[test]
    fn the_share_sites_public_playlists_follow_the_accounts_and_are_never_shown_twice() {
        let page = user(Relation::Friend, None);
        let shared = |id: u128, title: &str, track_count: usize| PublicPlaylist {
            id: Uuid::from_u128(id),
            slug: Some("mix-abc123".into()),
            title: title.to_owned(),
            owner_handle: "luca".to_owned(),
            owner_name: "Luca".to_owned(),
            cover_url: None,
            track_count,
            updated_at: 1,
        };
        // `user()` lists the account's playlist under the nil id.
        // Playlist 7 is owned on this device; 8 could have been put there by anyone under this handle.
        let verified = HashSet::from([Uuid::from_u128(7)]);
        let rows = public_playlists(
            &page,
            &[shared(0, "Sera", 1), shared(7, "Mix", 3), shared(8, "Solo uno", 1)],
            &verified,
        );
        let names: Vec<&str> = rows.iter().map(|(_, name, _)| name.as_ref()).collect();
        assert_eq!(names, ["Sera", "Mix", "Solo uno"]);
        assert_eq!(rows[1].2.as_ref(), "Playlist pubblica · 3 brani");
        assert_eq!(rows[2].2.as_ref(), "Link condiviso, non verificata · 1 brano");
        // Without any from the account the share site's alone make the section.
        let none = UserPage { playlists: Vec::new(), ..page };
        assert_eq!(public_playlists(&none, &[shared(7, "Mix", 3)], &verified).len(), 1);
        assert!(plan(&none, 0, 1).contains(&Row::Heading(Section::Playlists)));
        assert!(!plan(&none, 0, 0).contains(&Row::Heading(Section::Playlists)));
    }

    #[test]
    fn texts_deduplicates_recent_tracks_by_id_preserving_order() {
        let t1 = fixtures::track(1);
        let t2 = fixtures::track(2);
        let open = OpenProfile {
            page: user(Relation::Me, None),
            recent: Arc::from(vec![t1.clone(), t2.clone(), t1.clone(), t2.clone()]),
        };
        let texts = Texts::of(&open, &[], &HashSet::new());
        let ids: Vec<Uuid> = texts.recent_tracks.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![t1.id, t2.id]);
        assert_eq!(texts.recent.len(), 2);
    }

    #[test]
    fn a_stranger_keeps_the_activity_private_and_an_empty_history_says_so() {
        let rows = plan(&user(Relation::None, None), 0, 1);
        assert_eq!(rows[0], Row::Private);
        let quiet = Activity { now_playing: None, recent: Vec::new(), top_artists: Vec::new() };
        assert_eq!(
            plan(&user(Relation::Me, Some(quiet)), 0, 1)[..2],
            [Row::Heading(Section::Recent), Row::NoListens]
        );
        assert!(
            !plan(&user(Relation::Me, None), 0, 1).contains(&Row::Private),
            "il proprio profilo non è privato"
        );
    }

    #[test]
    fn the_relation_button_matches_the_iced_client() {
        assert_eq!(relation_action(Relation::Me), None);
        assert_eq!(relation_action(Relation::Friend).map(|a| a.0), Some("Amici"));
        assert_eq!(relation_action(Relation::Incoming).map(|a| a.0), Some("Accetta la richiesta"));
        assert_eq!(relation_action(Relation::Outgoing).map(|a| a.0), Some("Richiesta inviata"));
        assert_eq!(relation_action(Relation::None).map(|a| a.0), Some("Aggiungi agli amici"));
        assert_eq!(friends(12), "12 amici");
    }

    #[test]
    fn removing_a_friend_asks_first_and_the_rest_acts_at_once() {
        let click = |relation| relation_action(relation).map(|a| a.2);
        assert_eq!(click(Relation::Friend), Some(RelationClick::ConfirmUnfriend));
        assert_eq!(click(Relation::Incoming), Some(RelationClick::Send(true)));
        assert_eq!(click(Relation::Outgoing), Some(RelationClick::Send(false)));
        assert_eq!(click(Relation::None), Some(RelationClick::Send(true)));
    }

    #[test]
    fn only_the_profile_of_this_handle_is_shown() {
        let open =
            Arc::new(OpenProfile { page: user(Relation::Friend, None), recent: Arc::from(Vec::new()) });
        let mut view = SocialView {
            open: Some(("luca".to_owned(), Load::Ready(Arc::clone(&open)))),
            ..SocialView::default()
        };
        assert!(matches!(shown(&view, "luca"), Shown::Ready(_)));
        assert!(matches!(shown(&view, "sara"), Shown::Loading), "un altro profilo aperto: lo scheletro");
        assert!(same(&shown(&view, "luca"), &Shown::Ready(open)));
        view.open = Some((
            "luca".to_owned(),
            Load::Failed(AppError::Api { status: 404, code: "not_found".into(), message: "x".into() }),
        ));
        assert!(matches!(shown(&view, "luca"), Shown::Missing));
        view.open = Some(("luca".to_owned(), Load::Failed(AppError::Network)));
        assert!(matches!(shown(&view, "luca"), Shown::Failed(_)));
    }
}
