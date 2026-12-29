//! An album of the official catalogue, a Bandcamp album or a YouTube playlist
//! The head with the cover, the kind («ALBUM», «EP», «ALBUM ·
//! BANDCAMP»), the title, the author, tracks and duration; the 56 dp play button, «Salva nella libreria» and
//! «Torna alla ricerca», how many tracks are on their way to the queue, a note on how the audio arrives
//! (within the running-text measure); then the tracks (`SourceRow`). A track enters the server catalogue
//! when it is played (`ExternalCmd::PlayPlaylist`: the core imports and plays); saving imports them all,
//! one at a time. The page fills the frame and enters with the page-enter move.
//!
//! A playlist imported from a link (`link/…`) says its service in the kicker and lists at the bottom, dimmed,
//! the tracks the catalogue does not have: they are not played nor saved.
//!
//! The core's external domain keeps the open playlist (`ExternalView::open`): opening the page sends
//! `ExternalCmd::OpenPlaylist` when another one is open, and the page shows what the core publishes.

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, IntoElement, ListState, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, list,
};
use psytify_core::api::{SourceItem, SourceKind, SourcePlaylist, UnmatchedItem};
use psytify_core::catalog::Load;
use psytify_core::command::ExternalCmd;
use psytify_core::snapshot::ExternalView;
use psytify_design::sprite;
use psytify_design::tokens::color::TEXT_TERTIARY;
use psytify_design::tokens::space::SPACE_5;
use psytify_design::tokens::type_::{TYPE_BODY, TYPE_META};
use uuid::Uuid;

use super::album_page::skeleton_page;
use super::page_frame::PageFrame;
use super::page_list::{new_list, remeasure_header, set_rows, to_top};
use super::search_page::source_data;
use super::track_list::{item_playing, now_playing, plays};
use super::{Page, PageEvent};
use crate::components::button::Button;
use crate::components::frame::{Frame, measure};
use crate::components::indicators::PlayState;
use crate::components::page_header::{HeaderArt, PageHeader, head_button, hero_button, mosaic_urls};
use crate::components::playing_spot::PlayingSpot;
use crate::components::section::{Note, note_at, plain_heading_at};
use crate::components::source_row::{SourceData, SourceRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::lacquer::Place;
use crate::theme::{TypeStyle, col, dp};

/// The kind above the title.
fn kicker(playlist: &SourcePlaylist) -> &'static str {
    match playlist.link_service() {
        Some("Spotify") => return "Playlist · Spotify",
        Some("YouTube") => return "Playlist · YouTube",
        Some("Deezer") => return "Playlist · Deezer",
        Some("SoundCloud") => return "Playlist · SoundCloud",
        _ => {}
    }
    match playlist.source {
        SourceKind::Deezer => playlist.kind_label(),
        SourceKind::Bandcamp => "Album · Bandcamp",
        SourceKind::Spotify if playlist.kind_label() == "Playlist" => "Dalla tua libreria di Spotify",
        SourceKind::Spotify => "Album · dalla tua libreria di Spotify",
        SourceKind::YouTube | SourceKind::SoundCloud => "Playlist · YouTube",
    }
}

/// How the audio arrives.
fn explanation(playlist: &SourcePlaylist) -> &'static str {
    if playlist.link_service().is_some() {
        "I brani sono stati cercati nel catalogo ufficiale: il server trova l'audio quando premi play. Quelli \
         non trovati restano in fondo, in grigio, e non entrano nella libreria."
    } else if playlist.source == SourceKind::Spotify {
        "L'elenco viene da Spotify, l'audio no: ogni brano viene cercato nel catalogo quando lo ascolti. Quelli che \
         il catalogo non ha si saltano."
    } else if playlist.source == SourceKind::Deezer {
        "Il server trova l'audio quando premi play. Salvando, i brani entrano nella libreria uno alla volta, \
         anche se chiudi l'app."
    } else {
        "L'audio passa dal server: ogni brano entra nel catalogo quando lo ascolti, o tutti quando salvi la \
         playlist. Quelli senza licenza libera verificata si ascoltano ma non si scaricano."
    }
}

/// «Author · 12 brani · 48 min» (the duration when the sources give it).
fn meta(playlist: &SourcePlaylist, items: Option<&[SourceItem]>) -> String {
    let Some(items) = items else { return playlist.owner.clone() };
    let total: u64 = items.iter().filter_map(|item| item.duration_ms).sum();
    let mut parts = vec![playlist.owner.clone(), format::tracks(items.len())];
    if total > 0 {
        parts.push(format::total(total));
    }
    parts.retain(|part| !part.is_empty());
    parts.join(" · ")
}

/// «Titolo — Artista · 3:15», the text of a track not found in the catalogue.
fn unmatched_text(item: &UnmatchedItem) -> SharedString {
    let mut text = format!("{} — {}", item.title, item.artist);
    if let Some(ms) = item.duration_ms {
        text.push_str(&format!(" · {}", format::clock_ms(ms)));
    }
    text.into()
}

/// What the list shows after the head.
#[derive(Clone, Debug, PartialEq)]
enum Body {
    Loading,
    Failed(SharedString),
    Empty,
    Items,
}

pub struct SourcePage {
    core: Entity<CoreModel>,
    /// The playlist the page shows (`Shell` picks it).
    playlist: Option<SourcePlaylist>,
    items: Option<Arc<[SourceItem]>>,
    /// The tracks of a playlist from a link that the catalogue does not have, and their texts.
    unmatched: Arc<[UnmatchedItem]>,
    unmatched_rows: Vec<SharedString>,
    rows: Vec<SourceData>,
    body: Body,
    meta: SharedString,
    external: Arc<ExternalView>,
    /// The track playing, for the equaliser on its row (`Shell` paints it at the spot).
    now: Option<(Uuid, PlayState)>,
    spot: PlayingSpot,
    /// A right click on a result waiting for its track to open the menu.
    source_menu: super::track_list::SourceMenu,
    list: ListState,
    frame: PageFrame,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for SourcePage {}

impl SourcePage {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let (external, now) = (Arc::clone(&snapshot.external), now_playing(&snapshot.playback));
        Self {
            playlist: None,
            items: None,
            unmatched: Arc::from(Vec::new()),
            unmatched_rows: Vec::new(),
            rows: Vec::new(),
            body: Body::Loading,
            meta: SharedString::default(),
            external,
            now,
            spot: PlayingSpot::new(),
            source_menu: Default::default(),
            list: new_list(0),
            frame: PageFrame::default(),
            core,
            _changes: changes,
        }
    }

    /// The equaliser spot of this view, for `Shell`'s layer.
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    /// The cover the page takes its colour from: the release's, or the first song's of a set without one.
    pub fn art_url(&self) -> Option<SharedString> {
        let own = self.playlist.as_ref().and_then(|playlist| playlist.cover_url.clone());
        own.or_else(|| self.items.as_ref()?.iter().find_map(|item| item.cover_url.clone())).map(Into::into)
    }

    /// The world an editor's playlist is printed in: its page is in it too.
    pub fn printed_world(&self) -> Option<usize> {
        super::release_tile::pick_world(self.playlist.as_ref()?)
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

    /// Shows `playlist`: if the core has another one open, opens this one.
    pub fn show(&mut self, playlist: SourcePlaylist, cx: &mut Context<Self>) {
        let open = self.external.open.as_ref().map(|open| &open.playlist);
        if !open.is_some_and(|open| open.source == playlist.source && open.id == playlist.id) {
            self.core.read(cx).external(ExternalCmd::OpenPlaylist(playlist.clone()));
        }
        if self.playlist.as_ref() == Some(&playlist) {
            return;
        }
        self.playlist = Some(playlist);
        self.items = None;
        self.body = Body::Loading;
        let external = Arc::clone(&self.external);
        self.take(&external);
        self.rebuild();
        to_top(&self.list);
        cx.notify();
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        if changed.playback {
            let now = now_playing(&core.read(cx).snapshot().playback);
            if now != self.now {
                self.now = now;
                cx.notify();
            }
        }
        if !changed.external {
            return;
        }
        let external = Arc::clone(&core.read(cx).snapshot().external);
        if Arc::ptr_eq(&external, &self.external) {
            return;
        }
        let imports_changed =
            external.imports != self.external.imports || external.missing != self.external.missing;
        self.external = Arc::clone(&external);
        if let Some(menu) = self.source_menu.arrived(&self.external.links) {
            cx.emit(PageEvent::TrackMenu(Box::new(menu)));
        }
        let loading = self.body == Body::Loading;
        let rebuild = self.take(&external);
        if loading && self.body == Body::Items {
            self.frame.land(cx);
            if let Some(items) = &self.items {
                let core = self.core.read(cx);
                for item in items.iter().take(2) {
                    if !self.external.is_missing(item.source, &item.id) {
                        core.external(ExternalCmd::Prefetch { source: item.source, id: item.id.clone() });
                    }
                }
            }
        }
        if rebuild {
            self.rebuild();
        }
        if rebuild || imports_changed {
            cx.notify();
        }
    }

    /// Takes this page's tracks; `true` if what is shown changed.
    fn take(&mut self, external: &ExternalView) -> bool {
        let Some(playlist) = &self.playlist else { return false };
        let open = external
            .open
            .as_ref()
            .filter(|open| open.playlist.source == playlist.source && open.playlist.id == playlist.id);
        let (body, items) = match open.map(|open| &open.items) {
            Some(Load::Ready(items)) if items.is_empty() => (Body::Empty, Some(Arc::clone(items))),
            Some(Load::Ready(items)) => (Body::Items, Some(Arc::clone(items))),
            Some(Load::Failed(error)) => (Body::Failed(error.to_string().into()), None),
            _ => (Body::Loading, None),
        };
        let unmatched = open.map_or_else(|| Arc::from(Vec::new()), |open| Arc::clone(&open.unmatched));
        let same = match (&items, &self.items) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if same && body == self.body && Arc::ptr_eq(&unmatched, &self.unmatched) {
            return false;
        }
        self.body = body;
        self.items = items;
        self.unmatched = unmatched;
        true
    }

    fn rebuild(&mut self) {
        let Some(playlist) = &self.playlist else { return };
        self.meta = meta(playlist, self.items.as_deref()).into();
        self.rows = self
            .items
            .as_deref()
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(position, item)| source_data(position, item))
            .collect();
        self.unmatched_rows = self.unmatched.iter().map(unmatched_text).collect();
        // The note, then the tracks or a state row, then the heading and the tracks not found.
        let missing = if self.unmatched_rows.is_empty() { 0 } else { 1 + self.unmatched_rows.len() };
        let rows = 1 + if self.body == Body::Items { self.rows.len() } else { 1 } + missing;
        set_rows(&self.list, rows);
        remeasure_header(&self.list);
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let element = match ix {
            0 => self.playlist.clone().map(|playlist| self.header(&playlist, cx).into_any_element()),
            1 => self.playlist.as_ref().map(|playlist| {
                self.frame
                    .inset(
                        div()
                            .max_w(measure(TYPE_META))
                            .type_role(TYPE_META)
                            .text_color(col(TEXT_TERTIARY))
                            .child(explanation(playlist)),
                    )
                    .pb(dp(SPACE_5))
                    .into_any_element()
            }),
            _ => self.row(ix - 2, cx),
        };
        let element = element.unwrap_or_else(|| div().into_any_element());
        let element = self.frame.wrap(element, ix.min(2), window);
        self.frame.fade(element, ix)
    }

    fn header(&self, playlist: &SourcePlaylist, cx: &mut Context<Self>) -> PageHeader {
        let meta = self.meta.clone();
        // A set without a picture of its own shows its songs', as any playlist does.
        let art = match (&playlist.cover_url, self.items.as_deref()) {
            (None, Some(items)) if !items.is_empty() => {
                HeaderArt::Mosaic(mosaic_urls(items.iter().map(|item| item.cover_url.as_deref())))
            }
            (cover, _) => HeaderArt::Cover(cover.clone().map(SharedString::from)),
        };
        let mut header = PageHeader::new(art, kicker(playlist), playlist.title.clone())
            .margin(self.frame.margin())
            .room(self.frame.frame.inner)
            .meta(meta);
        if self.body == Body::Items {
            header = header
                .play("source-play", cx.listener(|this, _: &ClickEvent, _, cx| this.play(0, cx)))
                .action(
                    head_button("source-save", "Salva nella libreria")
                        .icon(sprite::ICON_PLUS)
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::SaveSource))),
                );
        }
        header = header.action(
            hero_button("source-back", sprite::ICON_SEARCH)
                .tooltip("Torna alla ricerca", None)
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Search)))),
        );
        header
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let margin = self.frame.margin();
        let shown = if self.body == Body::Items { self.rows.len() } else { 1 };
        if let Some(extra) = ix.checked_sub(shown) {
            return Some(match extra {
                0 => plain_heading_at(
                    "Non trovati nel catalogo".into(),
                    format::tracks(self.unmatched_rows.len()).into(),
                    margin,
                )
                .into_any_element(),
                n => note_at(
                    div()
                        .type_role(TYPE_BODY)
                        .text_color(col(TEXT_TERTIARY))
                        .child(self.unmatched_rows.get(n - 1)?.clone()),
                    margin,
                )
                .into_any_element(),
            });
        }
        Some(match &self.body {
            Body::Loading => div().into_any_element(),
            Body::Failed(error) => note_at(
                Note::error(error.clone()).action(Button::new("source-retry", "Riprova").table().on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.core.read(cx).external(ExternalCmd::RetryPlaylist);
                    }),
                )),
                margin,
            )
            .into_any_element(),
            Body::Empty => {
                note_at(Note::empty("Questa playlist non ha brani che si possano ascoltare."), margin)
                    .into_any_element()
            }
            Body::Items => {
                let item = self.items.as_ref()?.get(ix)?;
                let playing = item_playing(&self.external.links, item, self.now);
                self.frame.slice(
                    Place::of(ix, self.rows.len()),
                    SourceRow::new(("source-page-row", ix), self.rows.get(ix)?.clone())
                        .busy(self.external.opening(item.source, &item.id))
                        .missing(self.external.is_missing(item.source, &item.id))
                        .playing(playing, &self.spot)
                        .on_rest(super::track_list::prefetch(&self.core, item))
                        .on_menu(cx.listener({
                            let item = item.clone();
                            move |this, event: &ClickEvent, _, cx| {
                                let links = Arc::clone(&this.external.links);
                                if let Some(menu) =
                                    this.source_menu.ask(&this.core, &item, event.position(), &links, cx)
                                {
                                    cx.emit(PageEvent::TrackMenu(Box::new(menu)));
                                }
                            }
                        }))
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            if plays(event) {
                                this.play(ix, cx);
                            }
                        })),
                )
            }
        })
    }

    /// Plays the playlist from `start`: the core imports the first track and plays it, the others follow.
    fn play(&self, start: usize, cx: &gpui::App) {
        self.core.read(cx).external(ExternalCmd::PlayPlaylist { start, video: false });
    }
}

impl Render for SourcePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The spot is marked again in this frame's paint, if the playing row is visible.
        self.spot.clear();
        self.frame.begin(window, Some(&self.list));
        let page =
            div().relative().size_full().child(self.frame.measure(cx.entity().downgrade(), Self::set_frame));
        if self.playlist.is_none() || self.body == Body::Loading {
            return page.child(skeleton_page(self.frame.frame));
        }
        page.child(
            list(
                self.list.clone(),
                cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
            )
            .size_full(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(source: SourceKind, kind: &str) -> SourcePlaylist {
        SourcePlaylist {
            source,
            id: "1".into(),
            title: "Sera".into(),
            owner: "Marea".into(),
            cover_url: None,
            kind: kind.into(),
            released_on: None,
        }
    }

    #[test]
    fn the_kicker_says_what_the_source_is() {
        let mut linked = playlist(SourceKind::Deezer, "playlist");
        linked.id = "link/spotify/37i9dQZF1DXcBWIGoYBM5M".into();
        assert_eq!(kicker(&linked), "Playlist · Spotify");
        assert!(explanation(&linked).contains("non trovati"));
        let missing = UnmatchedItem {
            position: 2,
            title: "Onde".into(),
            artist: "Marea".into(),
            duration_ms: Some(195_000),
        };
        assert_eq!(unmatched_text(&missing).as_ref(), "Onde — Marea · 3:15");
        assert_eq!(kicker(&playlist(SourceKind::Deezer, "ep")), "EP");
        assert_eq!(kicker(&playlist(SourceKind::Bandcamp, "album")), "Album · Bandcamp");
        assert_eq!(kicker(&playlist(SourceKind::YouTube, "playlist")), "Playlist · YouTube");
    }

    #[test]
    fn the_meta_line_grows_when_the_tracks_arrive() {
        let list = playlist(SourceKind::Deezer, "album");
        assert_eq!(meta(&list, None), "Marea");
        let item = |ms| SourceItem {
            source: SourceKind::Deezer,
            id: "x".into(),
            title: "T".into(),
            artist: "A".into(),
            duration_ms: ms,
            cover_url: None,
        };
        assert_eq!(meta(&list, Some(&[item(Some(120_000)), item(None)])), "Marea · 2 brani · 2 min");
        assert_eq!(meta(&list, Some(&[item(None)])), "Marea · 1 brano");
    }
}
