//! «Novità»: the releases of the artists you follow.
//! The title and a line that says how many releases wait; the followed artists on a shelf; then *Da ascoltare*, the
//! releases that arrived after the last visit, as sleeves on the table with «Nuovo», and *Uscite precedenti*, a list on
//! a slab with the kind, the artist and the date. Without followed artists the page says so and offers the catalogue's;
//! with artists but no releases it says so, with «Vai alla Home».
//!
//! The catalogue does not know who follows whom: the list is the library domain's feed
//! (`LibraryView::feed.news`), made from the Home's recent tracks. Leaving the page, `Shell` sends
//! `LibraryCmd::MarkNewsSeen`.

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, IntoElement, ListState, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, list,
};
use psytify_core::api::Track;
use psytify_core::catalog::Load;
use psytify_core::command::{CatalogCmd, ExternalCmd, PlaybackCmd, Resource};
use psytify_core::feed::{ArtistCard, Opens, Release};
use psytify_core::snapshot::{LibraryView, PlaybackView};
use psytify_design::sprite;
use psytify_design::tokens::size::TILE_GAP;
use psytify_design::tokens::space::{SPACE_3, SPACE_5, SPACE_6};
use uuid::Uuid;

use super::page_frame::PageFrame;
use super::page_list::{ending, new_list, remeasure_header, set_rows, to_top};
use super::track_list::now_playing;
use super::{Page, PageEvent};
use crate::components::button::Button;
use crate::components::frame::{Frame, TileGrid};
use crate::components::icon_button::IconButton;
use crate::components::indicators::{PlayState, Skeleton};
use crate::components::list_row::{ListRow, RowArt};
use crate::components::overlay::EmptyState;
use crate::components::section::{Note, PageTitle, note_at, title_at};
use crate::components::shelf::{Shelf, ShelfPage, Wheel};
use crate::components::tile::{AlbumTile, TILE_PAD};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::theme::dp;

/// Skeleton rows while the Home arrives.
const SKELETON: usize = 6;

/// What the page shows under the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Skeleton,
    Failed,
    /// No followed artist: the page explains.
    NoFollow,
    /// The artists' shelf (followed, or those to start from).
    Artists,
    /// Followed artists, but no release.
    NoNews,
    Heading(Group),
    /// A line of sleeves: the fresh releases.
    Sleeves(usize),
    /// An earlier release, on the slab.
    Release(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Fresh,
    Earlier,
}

/// The page's rows. Pure: `loaded` is the state of the Home's recent tracks, `columns` how many sleeves are in a line.
fn plan(
    loaded: Option<bool>,
    following: usize,
    suggestions: usize,
    fresh: usize,
    earlier: usize,
    columns: usize,
) -> Vec<Row> {
    match loaded {
        None => return (0..SKELETON).map(|_| Row::Skeleton).collect(),
        Some(false) => return vec![Row::Failed],
        Some(true) => {}
    }
    if following == 0 {
        let mut rows = vec![Row::NoFollow];
        if suggestions > 0 {
            rows.push(Row::Artists);
        }
        return rows;
    }
    let mut rows = vec![Row::Artists];
    if fresh + earlier == 0 {
        rows.push(Row::NoNews);
        return rows;
    }
    if fresh > 0 {
        rows.push(Row::Heading(Group::Fresh));
        rows.extend((0..fresh.div_ceil(columns.max(1))).map(Row::Sleeves));
    }
    if earlier > 0 {
        rows.push(Row::Heading(Group::Earlier));
        rows.extend((0..earlier).map(Row::Release));
    }
    rows
}

/// «1 uscita da ascoltare».
fn subline(following: usize, unread: usize) -> String {
    match (following, unread) {
        (0, _) => "Segui gli artisti per ritrovare qui le loro uscite".to_owned(),
        (_, 0) => "Sei in pari con le uscite degli artisti che segui".to_owned(),
        (_, 1) => "1 uscita da ascoltare".to_owned(),
        (_, n) => format!("{n} uscite da ascoltare"),
    }
}

/// A release ready to show.
struct Item {
    release: Release,
    title: SharedString,
    artist: SharedString,
    detail: SharedString,
    cover: Option<SharedString>,
}

impl Item {
    fn of(release: &Release) -> Self {
        // The release date, only if the backend gave one: the catalogue's `created_at` is not a release date.
        let mut detail = format!("{} · {}", release.kind_label(), release.artist.name);
        if let Some(date) = release.released() {
            detail.push_str(&format!(" · {}", date.dotted()));
        }
        // How many tracks, when known: a release from the backend's list may not say.
        if let Some(count) = release.track_count() {
            detail.push_str(&format!(" · {}", format::tracks(count)));
        }
        Self {
            title: release.title.clone().into(),
            artist: release.artist.name.clone().into(),
            detail: detail.into(),
            cover: release.cover_url.clone().map(SharedString::from),
            release: release.clone(),
        }
    }
}

pub struct NewsPage {
    core: Entity<CoreModel>,
    loaded: Option<bool>,
    library: Arc<LibraryView>,
    subline: SharedString,
    artists: Vec<ArtistCard>,
    fresh: Vec<Item>,
    earlier: Vec<Item>,
    now: Option<(Uuid, PlayState)>,
    now_album: Option<Uuid>,
    start: usize,
    wheel: Wheel,
    rows: Vec<Row>,
    list: ListState,
    frame: PageFrame,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for NewsPage {}

fn loaded<T>(load: &Load<T>) -> Option<bool> {
    match load {
        Load::Ready(_) => Some(true),
        Load::Failed(_) => Some(false),
        Load::Idle | Load::Loading => None,
    }
}

fn now_album(view: &PlaybackView) -> Option<Uuid> {
    view.queue.current().and_then(|track| track.album.as_ref().map(|album| album.id))
}

impl NewsPage {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let mut page = Self {
            loaded: loaded(&snapshot.catalog.home.recent),
            library: Arc::clone(&snapshot.library),
            subline: SharedString::default(),
            artists: Vec::new(),
            fresh: Vec::new(),
            earlier: Vec::new(),
            now: now_playing(&snapshot.playback),
            now_album: now_album(&snapshot.playback),
            start: 0,
            wheel: Wheel::default(),
            rows: Vec::new(),
            list: new_list(0),
            frame: PageFrame::default(),
            core,
            _changes: changes,
        };
        page.rebuild();
        page
    }

    /// The page comes into view (`Shell::page_shown`).
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        cx.notify();
    }

    /// The page is in view: the releases come from the Home, which the core loads if needed. What is new is
    /// measured from here (rebuilt now, with the date of the last visit).
    pub fn show(&mut self, cx: &mut Context<Self>) {
        self.core.read(cx).catalog(CatalogCmd::Ensure(Resource::Home));
        self.rebuild();
        to_top(&self.list);
        cx.notify();
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut rebuild = false;
        let mut dirty = false;
        if changed.catalog {
            let state = loaded(&snapshot.catalog.home.recent);
            if state != self.loaded {
                self.loaded = state;
                rebuild = true;
            }
        }
        if changed.library && !Arc::ptr_eq(&snapshot.library, &self.library) {
            let before = &self.library;
            let library = &snapshot.library;
            // The «seen» mark moves on leaving: the rows stay as they were while the page is open.
            rebuild |= !Arc::ptr_eq(&library.feed, &before.feed)
                || !library.followed.same(&before.followed)
                || library.unread_news != before.unread_news;
            self.library = Arc::clone(library);
        }
        if changed.playback {
            let now = now_playing(&snapshot.playback);
            let album = now_album(&snapshot.playback);
            if now != self.now || album != self.now_album {
                self.now = now;
                self.now_album = album;
                dirty = true;
            }
        }
        if rebuild {
            self.rebuild();
        }
        if rebuild || dirty {
            cx.notify();
        }
    }

    fn rebuild(&mut self) {
        let library = Arc::clone(&self.library);
        self.subline = subline(library.followed.len(), library.unread_news).into();
        self.artists = if library.followed.is_empty() {
            library.feed.artists.clone()
        } else {
            library
                .followed
                .iter()
                .map(|a| ArtistCard {
                    artist: psytify_core::api::models::ArtistRef::new(a.id, a.name.clone()),
                    cover_url: a.cover_url.clone(),
                    tracks: 0,
                })
                .collect()
        };
        let seen = library.news_seen.as_str();
        let (fresh, earlier): (Vec<&Release>, Vec<&Release>) =
            library.feed.news.iter().partition(|r| r.is_unseen(seen));
        self.fresh = fresh.into_iter().map(Item::of).collect();
        self.earlier = earlier.into_iter().map(Item::of).collect();
        self.rows = plan(
            self.loaded,
            library.followed.len(),
            self.artists.len(),
            self.fresh.len(),
            self.earlier.len(),
            self.frame.frame.grid.columns,
        );
        set_rows(&self.list, self.rows.len());
        remeasure_header(&self.list);
    }

    /// A new width: new column counts rebuild the rows, a new tile size only redraws.
    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame == self.frame.frame {
            return;
        }
        let rebuild = frame.columns() != self.frame.frame.columns();
        self.frame.frame = frame;
        if rebuild {
            self.wheel.reset();
            self.rebuild();
        } else {
            self.list.remeasure();
        }
        cx.notify();
    }

    fn page(&self) -> ShelfPage {
        ShelfPage::new(self.start, self.frame.frame.grid.columns, self.artists.len())
    }

    fn move_to(&mut self, start: usize, cx: &mut Context<Self>) {
        if start != self.start {
            self.start = start;
            cx.notify();
        }
    }

    fn release_playing(&self, release: &Release) -> Option<PlayState> {
        let (id, state) = self.now?;
        let inside = if release.is_album {
            self.now_album == Some(release.id)
        } else {
            release.tracks.iter().any(|t| t.id == id)
        };
        inside.then_some(state)
    }

    fn play(&self, release: &Release, cx: &gpui::App) {
        let core = self.core.read(cx);
        if self.release_playing(release).is_some() {
            core.playback(PlaybackCmd::Toggle);
            return;
        }
        match release.opens() {
            Some(Opens::Album(id)) => core.playback(PlaybackCmd::PlayAlbum(id)),
            Some(Opens::Track(single)) => {
                let tracks: Arc<[Track]> = Arc::from([single.clone()]);
                core.playback(PlaybackCmd::Play { tracks, start: 0 });
            }
            // An official album of the backend's list: the official catalogue's resolve flow.
            Some(Opens::Official(playlist)) => {
                core.external(ExternalCmd::PlayRelease { playlist, video: false })
            }
            None => {}
        }
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let element = match ix.checked_sub(1) {
            None => Some(
                PageTitle::screen("Novità")
                    .meta(self.subline.clone())
                    .margin(self.frame.margin())
                    .into_any_element(),
            ),
            Some(row) => self.row(row, cx),
        };
        let element = element.unwrap_or_else(|| div().into_any_element());
        // The title, then one step per section (the shelf, each group).
        let section = ix.checked_sub(1).map_or(0, |row| {
            1 + self
                .rows
                .iter()
                .take(row + 1)
                .filter(|row| matches!(row, Row::Heading(_) | Row::Artists))
                .count()
        });
        self.frame.wrap(ending(element, ix > 0 && ix == self.rows.len()), section, window)
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let margin = self.frame.margin();
        Some(match *self.rows.get(ix)? {
            Row::Skeleton => note_at(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(SPACE_5))
                    .child(Skeleton::new(40.0, 40.0))
                    .child(Skeleton::new(240.0, 12.0)),
                margin,
            )
            .into_any_element(),
            Row::Failed => note_at(
                Note::error("Le novità non sono arrivate: riprova.").action(
                    Button::new("news-retry", "Riprova").secondary().on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.core.read(cx).catalog(CatalogCmd::Retry(Resource::Home));
                        },
                    )),
                ),
                margin,
            )
            .into_any_element(),
            Row::NoFollow => alone(EmptyState::waiting(
                "Non segui ancora nessuno",
                "Quando segui un artista, le sue nuove uscite arrivano qui e la Home le mette in primo piano.",
            )),
            Row::NoNews => alone(
                EmptyState::nothing_yet(
                    "Ancora nessuna uscita",
                    "Gli artisti che segui non hanno brani recenti nel catalogo. Appena ne esce uno, lo trovi qui.",
                )
                .action(Button::new("news-home", "Vai alla Home").on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Home))),
                )),
            ),
            Row::Artists => self.artists_shelf(cx),
            Row::Heading(group) => title_at(
                match group {
                    Group::Fresh => "Da ascoltare",
                    Group::Earlier => "Uscite precedenti",
                }
                .into(),
                margin,
            )
            .into_any_element(),
            Row::Sleeves(line) => {
                let columns = self.frame.frame.grid.columns.max(1);
                let first = line * columns;
                let sleeves =
                    (first..self.fresh.len().min(first + columns)).filter_map(|at| self.sleeve(at, cx));
                TileGrid::row(margin, sleeves.collect::<Vec<_>>()).pb(dp(SPACE_5)).into_any_element()
            }
            Row::Release(position) => {
                let release = self.release_row(position, cx)?;
                self.frame.slab_row(&self.rows, ix, |row| matches!(row, Row::Release(_)), release)
            }
        })
    }

    fn artists_shelf(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = self.page();
        let tiles =
            page.range().filter_map(|position| {
                let card = self.artists.get(position)?;
                let id = card.artist.id;
                Some(
                    AlbumTile::new(("news-artist", position), card.artist.name.clone(), "Artista")
                        .side(self.frame.frame.grid.tile)
                        .round()
                        .cover_url(card.cover_url.clone().map(SharedString::from))
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::Open(Page::Artist(id)))
                        }))
                        .into_any_element(),
                )
            });
        let title = if self.library.followed.is_empty() { "Da cui iniziare" } else { "Artisti che segui" };
        let (paged, wheeled) = (cx.entity().downgrade(), cx.entity().downgrade());
        Shelf::new("news-artists", title, page)
            .frame(self.frame.margin(), TILE_GAP)
            .bleed(TILE_PAD)
            .tiles(tiles.collect::<Vec<_>>())
            .on_page(move |start, _, cx| {
                paged.update(cx, |this, cx| this.move_to(start, cx)).ok();
            })
            .on_wheel(move |dx, _, cx| {
                wheeled
                    .update(cx, |this, cx| {
                        let steps = this.wheel.step(dx, this.frame.frame.grid.tile + TILE_GAP);
                        if steps != 0 {
                            let start = this.page().moved(steps);
                            this.move_to(start, cx);
                        }
                    })
                    .ok();
            })
            .into_any_element()
    }

    /// A press on a release opens its page; a single song has none, and plays.
    fn open(&self, release: &Release, cx: &mut Context<Self>) {
        match release.opens() {
            Some(Opens::Album(id)) => cx.emit(PageEvent::Open(Page::Album(id))),
            Some(Opens::Official(playlist)) => cx.emit(PageEvent::OpenSource(Box::new(playlist))),
            Some(Opens::Track(_)) | None => self.play(release, cx),
        }
    }

    /// A release to listen to: its sleeve.
    fn sleeve(&self, position: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let item = self.fresh.get(position)?;
        let (open, play) = (item.release.clone(), item.release.clone());
        let mut tile = AlbumTile::new(("news-fresh", position), item.title.clone(), item.artist.clone())
            .side(self.frame.frame.grid.tile)
            .cover_url(item.cover.clone())
            .badge("Nuovo")
            .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| this.play(&play, cx)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(&open, cx)));
        if let Some(state) = self.release_playing(&item.release) {
            tile = tile.playing(state);
        }
        Some(tile.into_any_element())
    }

    /// An earlier release: a row of the slab.
    fn release_row(&self, position: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let item = self.earlier.get(position)?;
        let (open, play) = (item.release.clone(), item.release.clone());
        Some(
            ListRow::new(("news-earlier", position), RowArt::Cover(item.cover.clone()), item.title.clone())
                .inset(SPACE_3)
                .soft()
                .detail(item.detail.clone())
                .hover_action(
                    IconButton::new(("news-play", position), sprite::ICON_PLAY)
                        .tooltip("Riproduci", None)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.play(&play, cx))),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(&open, cx)))
                .into_any_element(),
        )
    }
}

/// An empty state in the middle of the page.
fn alone(state: EmptyState) -> AnyElement {
    div().w_full().py(dp(SPACE_6)).flex().justify_center().child(state).into_any_element()
}

impl Render for NewsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame.begin(window, Some(&self.list));
        let measure = self.frame.measure(cx.entity().downgrade(), Self::set_frame);
        div().relative().size_full().child(measure).child(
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

    #[test]
    fn the_page_follows_what_there_is() {
        assert_eq!(plan(None, 1, 1, 1, 1, 4).len(), SKELETON);
        assert_eq!(plan(Some(false), 1, 1, 1, 1, 4), vec![Row::Failed]);
        assert_eq!(plan(Some(true), 0, 3, 0, 0, 4), vec![Row::NoFollow, Row::Artists]);
        assert_eq!(plan(Some(true), 0, 0, 0, 0, 4), vec![Row::NoFollow]);
        assert_eq!(plan(Some(true), 2, 2, 0, 0, 4), vec![Row::Artists, Row::NoNews]);
        assert_eq!(
            plan(Some(true), 2, 2, 5, 2, 4),
            vec![
                Row::Artists,
                Row::Heading(Group::Fresh),
                Row::Sleeves(0),
                Row::Sleeves(1),
                Row::Heading(Group::Earlier),
                Row::Release(0),
                Row::Release(1),
            ]
        );
        assert_eq!(plan(Some(true), 2, 2, 0, 1, 4)[1], Row::Heading(Group::Earlier));
    }

    #[test]
    fn the_subline_counts_what_is_waiting() {
        assert_eq!(subline(0, 3), "Segui gli artisti per ritrovare qui le loro uscite");
        assert_eq!(subline(2, 0), "Sei in pari con le uscite degli artisti che segui");
        assert_eq!(subline(2, 1), "1 uscita da ascoltare");
        assert_eq!(subline(2, 4), "4 uscite da ascoltare");
    }
}
