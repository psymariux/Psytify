//! «Libreria»: what is yours, in one list, like the phone Library. At the top the title with «Nuova playlist»; then «Brani che ti
//! piacciono» (and above it the DJ, whose only door is here) and the playlists (a click opens them; rename and delete on hover, through `Shell`'s dialog),
//! the saved albums and the followed artists. Each section's rows flow into columns (desktop v2 §2) and the
//! page enters with the page-enter move.
//!
//! Everything comes from `LibraryView`; the page sends no command itself, it asks `Shell` to open a page or a
//! dialog ([`PageEvent`]). Row texts are rebuilt only when one of the four lists changes.

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, ElementId, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, UniformListScrollHandle, Window, div, uniform_list,
};
use psytify_core::api::Track;
use psytify_core::command::PlaybackCmd;
use psytify_core::snapshot::LibraryView;
use psytify_design::sprite;
use psytify_design::tokens::size::{GRID_GAP, tile_grid};
use psytify_design::tokens::space::SPACE_3;

use super::page_frame::PageFrame;
use super::playlist_dialog::DialogRequest;
use super::{ContextMenu, ContextMenuKind, Page, PageEvent};
use crate::components::button::Button;
use crate::components::frame::{Frame, Line, TileGrid, flow_lines, grid_lines};
use crate::components::icon_button::IconButton;
use crate::components::list_row::{ListRow, RowArt};
use crate::components::section::{Note, PageTitle, note_at, plain_heading_at};
use crate::components::tile::{AlbumTile, TILE_PAD};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::icons;
use crate::md::tap::Tap;
use crate::theme::dp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Playlists,
    Albums,
    Artists,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::Playlists => "Playlist",
            Self::Albums => "Album salvati",
            Self::Artists => "Artisti seguiti",
        }
    }
}

/// A list row, in drawing order. Indices are into the core's lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Heading(Section),
    /// «Psytify DJ»: the interactive DJ, opened from here (it has no sidebar entry).
    Dj,
    Liked,
    Playlist(usize),
    /// No playlist: a line on how to make one.
    NoPlaylists,
    Album(usize),
    Artist(usize),
}

/// Which rows to show. The liked songs are always there; albums and artists only if any. Pure.
fn plan(playlists: usize, albums: usize, artists: usize) -> Vec<Row> {
    let mut rows = Vec::with_capacity(playlists + albums + artists + 5);
    rows.push(Row::Heading(Section::Playlists));
    rows.push(Row::Dj);
    rows.push(Row::Liked);
    rows.extend((0..playlists).map(Row::Playlist));
    if playlists == 0 {
        rows.push(Row::NoPlaylists);
    }
    if albums > 0 {
        rows.push(Row::Heading(Section::Albums));
        rows.extend((0..albums).map(Row::Album));
    }
    if artists > 0 {
        rows.push(Row::Heading(Section::Artists));
        rows.extend((0..artists).map(Row::Artist));
    }
    rows
}

/// «3 playlist · 300 brani piaciuti · 2 album · 3 artisti»: zero parts stay out, playlists do not.
fn summary(playlists: usize, liked: usize, albums: usize, artists: usize) -> String {
    let mut parts = vec![format!("{playlists} playlist")];
    if liked > 0 {
        parts.push(if liked == 1 {
            "1 brano piaciuto".to_owned()
        } else {
            format!("{liked} brani piaciuti")
        });
    }
    if albums > 0 {
        parts.push(format!("{albums} album"));
    }
    if artists > 0 {
        parts.push(if artists == 1 { "1 artista".to_owned() } else { format!("{artists} artisti") });
    }
    parts.join(" · ")
}

/// The section a row's run flows in (headings and notes stay across the width).
fn run(row: &Row) -> Option<Section> {
    match row {
        Row::Dj | Row::Liked | Row::Playlist(_) => Some(Section::Playlists),
        Row::Album(_) => Some(Section::Albums),
        Row::Artist(_) => Some(Section::Artists),
        Row::Heading(_) | Row::NoPlaylists => None,
    }
}
/// The texts of an entry, ready.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    title: SharedString,
    detail: SharedString,
    cover_url: Option<SharedString>,
}

pub struct LibraryPage {
    core: Entity<CoreModel>,
    view: Arc<LibraryView>,
    rows: Vec<Row>,
    /// `rows` flowed into the page's columns.
    lines: Vec<Line<Row>>,
    summary: SharedString,
    liked: SharedString,
    playlists: Vec<Entry>,
    albums: Vec<Entry>,
    artists: Vec<Entry>,
    scroll: UniformListScrollHandle,
    frame: PageFrame,
    /// The reference design's grid / list toggle: grid shows cards in columns (a `list`, rows of different heights).
    grid: bool,
    grid_list: gpui::ListState,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for LibraryPage {}

impl LibraryPage {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes = cx.subscribe(&core, |this, core, changed: &Changed, cx| {
            if changed.library {
                let view = Arc::clone(&core.read(cx).snapshot().library);
                if this.take(view) {
                    cx.notify();
                }
            }
        });
        let mut page = Self {
            core,
            view: Arc::default(),
            rows: Vec::new(),
            lines: Vec::new(),
            summary: SharedString::default(),
            liked: SharedString::default(),
            playlists: Vec::new(),
            albums: Vec::new(),
            artists: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            frame: PageFrame::default(),
            // Covers first (D-050); the list is one click away.
            grid: true,
            grid_list: gpui::ListState::new(0, gpui::ListAlignment::Top, dp(400.0)),
            _changes: changes,
        };
        page.rebuild(Arc::clone(&page.core.read(cx).snapshot().library));
        page
    }

    /// The page comes into view (`Shell::page_shown`).
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        cx.notify();
    }

    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame == self.frame.frame {
            return;
        }
        // The two views break their lines differently: the list by `flow`, the covers by the grid's columns.
        let old = &self.frame.frame;
        let reflow = frame.flow != old.flow || covers(&frame).columns != covers(old).columns;
        self.frame.frame = frame;
        if reflow {
            self.flow();
        } else {
            self.grid_list.remeasure();
        }
        cx.notify();
    }

    fn flow(&mut self) {
        let frame = &self.frame.frame;
        self.lines = if self.grid {
            grid_lines(self.rows.iter().copied(), covers(frame).columns, run)
        } else {
            flow_lines(self.rows.iter().copied(), frame.flow, run)
        };
        if self.grid {
            self.grid_list.reset(self.lines.len());
        }
    }

    /// A row as a card of the grid view (headings and notes stay rows).
    fn tile(&self, row: Row, cx: &mut Context<Self>) -> Option<AnyElement> {
        let side = covers(&self.frame.frame).tile;
        if row == Row::Dj {
            return Some(
                AlbumTile::new("lib-tile-dj", "Psytify DJ", "Chiedigli cosa mettere")
                    .side(side)
                    .art(RowArt::Dj)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Dj))))
                    .into_any_element(),
            );
        }
        let (id, entry, round, page, menu_kind): (ElementId, Option<&Entry>, bool, Page, ContextMenuKind) =
            match row {
                Row::Liked => {
                    ("lib-tile-liked".into(), None, false, Page::Liked, ContextMenuKind::LikedPlaylist)
                }
                Row::Playlist(ix) => {
                    let playlist = self.view.playlists.get(ix)?;
                    (
                        ("lib-tile-playlist", ix).into(),
                        self.playlists.get(ix),
                        false,
                        Page::Playlist(playlist.id),
                        ContextMenuKind::LibraryPlaylist { id: playlist.id, name: playlist.name.clone() },
                    )
                }
                Row::Album(ix) => {
                    let album = self.view.saved_albums.get(ix)?;
                    (
                        ("lib-tile-album", ix).into(),
                        self.albums.get(ix),
                        false,
                        Page::Album(album.id),
                        ContextMenuKind::ServerAlbum { album: album.clone() },
                    )
                }
                Row::Artist(ix) => {
                    let artist = self.view.followed.get(ix)?;
                    (
                        ("lib-tile-artist", ix).into(),
                        self.artists.get(ix),
                        true,
                        Page::Artist(artist.id),
                        ContextMenuKind::ServerArtist {
                            id: artist.id,
                            name: artist.name.clone(),
                            cover_url: artist.cover_url.clone(),
                        },
                    )
                }
                _ => return self.row(row, cx),
            };
        let (title, detail, cover) = match entry {
            Some(entry) => (entry.title.clone(), entry.detail.clone(), entry.cover_url.clone()),
            None => ("Brani che ti piacciono".into(), self.liked.clone(), None),
        };
        let mut tile = AlbumTile::new(id, title, detail)
            .side(side)
            .cover_url(cover)
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(page))))
            .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                    kind: menu_kind.clone(),
                    at: event.position(),
                })));
            }));
        if round {
            tile = tile.round();
        }
        let plays: Option<PlaybackCmd> = match row {
            Row::Liked => play_all(&self.view.liked),
            Row::Playlist(ix) => self.view.playlists.get(ix).and_then(|playlist| play_all(&playlist.tracks)),
            Row::Album(ix) => self.view.saved_albums.get(ix).map(|album| PlaybackCmd::PlayAlbum(album.id)),
            _ => None,
        };
        if let Some(command) = plays {
            tile =
                tile.on_play(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).playback(command.clone())
                }));
        }
        if row == Row::Liked {
            tile = tile.art(RowArt::Accent(sprite::ICON_HEART_FILL));
        }
        Some(tile.into_any_element())
    }

    /// Line `ix` of the grid view.
    fn grid_line(&self, ix: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let margin = self.frame.margin();
        let element = match self.lines.get(ix) {
            Some(Line::One(row)) => self.row(*row, cx).map(|row| {
                div().h(dp(crate::md::ROW_AIRY_H)).w_full().flex().items_end().child(row).into_any_element()
            }),
            Some(Line::Cells(cells)) => Some(
                // The covers on the margin and the grid's gap: the tiles keep `TILE_PAD` around them.
                div()
                    .w_full()
                    .flex()
                    .gap(dp(GRID_GAP - 2.0 * TILE_PAD))
                    .px(dp(margin - TILE_PAD))
                    .children(cells.iter().filter_map(|row| self.tile(*row, cx)))
                    .pb(dp(8.0))
                    .into_any_element(),
            ),
            None => None,
        };
        let element = element.unwrap_or_else(|| div().into_any_element());
        let section =
            self.lines.iter().take(ix + 1).filter(|line| matches!(line, Line::One(Row::Heading(_)))).count();
        self.frame.wrap(element, section, window)
    }

    /// Takes the new view; `true` if a shown list changed (and the texts are rebuilt).
    fn take(&mut self, view: Arc<LibraryView>) -> bool {
        let old = &self.view;
        let same = view.playlists.same(&old.playlists)
            && view.liked.same(&old.liked)
            && view.saved_albums.same(&old.saved_albums)
            && view.followed.same(&old.followed);
        if same {
            self.view = view;
            return false;
        }
        self.rebuild(view);
        true
    }

    fn rebuild(&mut self, view: Arc<LibraryView>) {
        self.rows = plan(view.playlists.len(), view.saved_albums.len(), view.followed.len());
        self.flow();
        self.summary =
            summary(view.playlists.len(), view.liked.len(), view.saved_albums.len(), view.followed.len())
                .into();
        self.liked = format!("Playlist · {}", format::tracks(view.liked.len())).into();
        self.playlists = view
            .playlists
            .iter()
            .map(|playlist| Entry {
                title: playlist.name.clone().into(),
                detail: format!("Playlist · {}", format::tracks(playlist.tracks.len())).into(),
                // The playlist's own image, else the first track's cover (`Playlist::art_url`).
                cover_url: playlist.art_url().map(SharedString::from),
            })
            .collect();
        self.albums = view
            .saved_albums
            .iter()
            .map(|album| Entry {
                title: album.title.clone().into(),
                detail: format!("Album · {}", album.artist.name).into(),
                cover_url: album.cover_url.clone().map(SharedString::from),
            })
            .collect();
        self.artists = view
            .followed
            .iter()
            .map(|artist| Entry {
                title: artist.name.clone().into(),
                detail: "Artista".into(),
                cover_url: artist.cover_url.clone().map(SharedString::from),
            })
            .collect();
        self.view = view;
    }

    /// List line `ix`, in its enter move: one step per section.
    fn line(&self, ix: usize, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let margin = self.frame.margin();
        let element = match self.lines.get(ix)? {
            Line::One(row) => self.row(*row, cx)?,
            Line::Cells(cells) => {
                let flow = self.frame.frame.flow;
                flow.row(margin - SPACE_3, cells.iter().filter_map(|row| self.row(*row, cx)))
                    .into_any_element()
            }
        };
        let section =
            self.lines.iter().take(ix + 1).filter(|line| matches!(line, Line::One(Row::Heading(_)))).count();
        let element =
            div().h(dp(crate::md::ROW_AIRY_H)).w_full().flex().items_end().child(element).into_any_element();
        Some(self.frame.wrap(element, section, window))
    }

    fn row(&self, row: Row, cx: &mut Context<Self>) -> Option<AnyElement> {
        let margin = self.frame.margin();
        Some(match row {
            Row::Heading(section) => {
                let count = match section {
                    // As the title: the liked songs are not a playlist that is counted.
                    Section::Playlists => self.playlists.len(),
                    Section::Albums => self.albums.len(),
                    Section::Artists => self.artists.len(),
                };
                plain_heading_at(section.title().into(), count.to_string().into(), margin).into_any_element()
            }
            Row::Dj => ListRow::new("lib-dj", RowArt::Dj, "Psytify DJ")
                .inset(SPACE_3)
                .soft()
                .detail("Chiedigli cosa mettere")
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Dj))))
                .into_any_element(),
            Row::Liked => {
                ListRow::new("lib-liked", RowArt::Accent(sprite::ICON_HEART_FILL), "Brani che ti piacciono")
                    .inset(SPACE_3)
                    .soft()
                    .detail(self.liked.clone())
                    .on_menu(cx.listener(|_, event: &ClickEvent, _, cx| {
                        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                            kind: ContextMenuKind::LikedPlaylist,
                            at: event.position(),
                        })));
                    }))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Liked))))
                    .into_any_element()
            }
            Row::NoPlaylists => {
                note_at(Note::empty("Nessuna playlist, per ora: creane una con «Nuova playlist»."), margin)
                    .into_any_element()
            }
            Row::Playlist(position) => {
                let entry = self.playlists.get(position)?;
                let playlist = self.view.playlists.get(position)?;
                let (id, name) = (playlist.id, playlist.name.clone());
                let rename = name.clone();
                let menu_name = name.clone();
                ListRow::new(
                    ("lib-playlist", position),
                    RowArt::Cover(entry.cover_url.clone()),
                    entry.title.clone(),
                )
                .inset(SPACE_3)
                .soft()
                .detail(entry.detail.clone())
                .hover_action(
                    IconButton::new(("lib-rename", position), sprite::ICON_EDIT)
                        .tooltip("Rinomina", None)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::Dialog(DialogRequest::Rename { id, name: rename.clone() }))
                        })),
                )
                .hover_action(
                    IconButton::new(("lib-delete", position), sprite::ICON_TRASH)
                        .tooltip("Elimina la playlist", None)
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PageEvent::Dialog(DialogRequest::Delete { id, name: name.clone() }))
                        })),
                )
                .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                        kind: ContextMenuKind::LibraryPlaylist { id, name: menu_name.clone() },
                        at: event.position(),
                    })));
                }))
                .on_click(
                    cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Playlist(id)))),
                )
                .into_any_element()
            }
            Row::Album(position) => {
                let entry = self.albums.get(position)?;
                let album = self.view.saved_albums.get(position)?.clone();
                let id = album.id;
                ListRow::new(
                    ("lib-album", position),
                    RowArt::Cover(entry.cover_url.clone()),
                    entry.title.clone(),
                )
                .inset(SPACE_3)
                .soft()
                .detail(entry.detail.clone())
                .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                        kind: ContextMenuKind::ServerAlbum { album: album.clone() },
                        at: event.position(),
                    })));
                }))
                .on_click(
                    cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Album(id)))),
                )
                .into_any_element()
            }
            Row::Artist(position) => {
                let entry = self.artists.get(position)?;
                let artist = self.view.followed.get(position)?;
                let id = artist.id;
                let artist_name = artist.name.clone();
                let artist_cover = artist.cover_url.clone();
                ListRow::new(
                    ("lib-artist", position),
                    RowArt::Round(entry.cover_url.clone()),
                    entry.title.clone(),
                )
                .inset(SPACE_3)
                .soft()
                .detail(entry.detail.clone())
                .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
                        kind: ContextMenuKind::ServerArtist {
                            id,
                            name: artist_name.clone(),
                            cover_url: artist_cover.clone(),
                        },
                        at: event.position(),
                    })));
                }))
                .on_click(
                    cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Artist(id)))),
                )
                .into_any_element()
            }
        })
    }
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame.begin(window, None);
        let title = PageTitle::screen("Libreria")
            .plain()
            .beside()
            .margin(self.frame.margin())
            .meta(self.summary.clone())
            .action(Button::new("lib-new", "Nuova playlist").secondary().icon(sprite::ICON_PLUS).on_click(
                cx.listener(|_, _: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::Dialog(DialogRequest::NewPlaylist { seed: Vec::new() }))
                }),
            ))
            .action(Button::new("lib-import", "Importa").secondary().icon(sprite::ICON_LIST).on_click(
                cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Dialog(DialogRequest::ImportLink))),
            ));
        let toggle = Tap::new(
            "lib-view",
            if self.grid { icons::FORMAT_LIST_BULLETED } else { icons::GRID_VIEW },
            crate::theme::md::on_surface(),
        )
        .tip(if self.grid { "Vista elenco" } else { "Vista griglia" })
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.grid = !this.grid;
            this.flow();
            cx.notify();
        }));
        let title = title.action(toggle);
        let list: AnyElement = if self.grid {
            gpui::list(
                self.grid_list.clone(),
                cx.processor(|this: &mut Self, ix: usize, window, cx| this.grid_line(ix, window, cx)),
            )
            .size_full()
            .into_any_element()
        } else {
            uniform_list(
                "library-list",
                self.lines.len(),
                cx.processor(|this: &mut Self, range: std::ops::Range<usize>, window, cx| {
                    range.filter_map(|ix| this.line(ix, window, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .size_full()
            .into_any_element()
        };
        let title = self.frame.wrap(title.into_any_element(), 0, window);
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(crate::theme::md::window())
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame))
            .child(title)
            .child(div().flex_1().min_h_0().pt(dp(SPACE_3)).child(list))
    }
}

/// The library's own grid (D-055): covers of at least `COVER_MIN` dp, closer than the shelves'. Pure.
fn covers(frame: &Frame) -> TileGrid {
    const COVER_MIN: f32 = 168.0;
    let (columns, tile) = tile_grid(frame.inner, COVER_MIN, GRID_GAP);
    TileGrid { columns, tile }
}

/// Plays `tracks` from the first, if there is one.
fn play_all(tracks: &[Track]) -> Option<PlaybackCmd> {
    (!tracks.is_empty()).then(|| PlaybackCmd::Play { tracks: Arc::from(tracks), start: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dj_and_the_liked_songs_and_playlists_come_first_then_albums_and_artists() {
        assert_eq!(
            plan(2, 1, 1),
            vec![
                Row::Heading(Section::Playlists),
                Row::Dj,
                Row::Liked,
                Row::Playlist(0),
                Row::Playlist(1),
                Row::Heading(Section::Albums),
                Row::Album(0),
                Row::Heading(Section::Artists),
                Row::Artist(0),
            ]
        );
    }

    #[test]
    fn an_empty_library_still_has_the_liked_songs_and_says_how_to_make_a_playlist() {
        assert_eq!(
            plan(0, 0, 0),
            vec![Row::Heading(Section::Playlists), Row::Dj, Row::Liked, Row::NoPlaylists]
        );
    }

    #[test]
    fn the_summary_leaves_out_what_is_empty() {
        assert_eq!(summary(0, 0, 0, 0), "0 playlist");
        assert_eq!(summary(3, 300, 2, 3), "3 playlist · 300 brani piaciuti · 2 album · 3 artisti");
        assert_eq!(summary(1, 1, 0, 1), "1 playlist · 1 brano piaciuto · 1 artista");
    }
}
