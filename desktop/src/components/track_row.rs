//! TrackRow (D-013): a 52 dp row (44 without a cover; `uniform_list`-ready: fixed height, no child
//! measuring) with index | 40 dp cover | title and artist | album | actions | duration, a hairline under it.
//! States: rest, hover (the fill eases in, the index turns into the play glyph, the heart and «Altro» fade
//! in), pressed, focus (inner ring), disabled (unavailable), selected, playing.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div,
};
use psytify_design::identity;
use psytify_design::sprite;

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::icon_button::{IconButton, OnStyle};
use super::indicators::{DownloadIndicator, DownloadState, Equalizer, PlayState};
use super::playing_spot::PlayingSpot;
use super::tile::Cover;
use crate::md::icons::{self, Icon};
use crate::md::shape::inset_ring;
use crate::theme::md;
use crate::theme::{IdText, dp, hairline};

/// Data of a row: strings already ready (the view does not format, see AGENTS.md).
#[derive(Clone)]
pub struct TrackData {
    pub index: u32,
    pub title: SharedString,
    pub artist: SharedString,
    pub album: SharedString,
    pub duration: SharedString,
    pub liked: bool,
    pub download: DownloadState,
    pub available: bool,
    /// Cover address: the store asks the core for it and draws it when it arrives.
    pub cover_url: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct TrackRow {
    id: ElementId,
    data: TrackData,
    show_album: bool,
    selected: bool,
    playing: Option<PlayState>,
    /// Where `Shell` paints the equaliser in place of the row (see `playing_spot`).
    spot: Option<PlayingSpot>,
    preview: Preview,
    show_more: bool,
    cover: bool,
    on_panel: bool,
    /// The Moonlit row (D-017): no hairline, a rounded hover fill and softer cover corners.
    soft: bool,
    /// The song's shape in place of the cover, this wide ([`TrackRow::groove`]).
    groove: Option<(uuid::Uuid, f32)>,
    on_click: Option<OnClick>,
    on_like: Option<OnClick>,
    on_download: Option<OnClick>,
    on_more: Option<OnClick>,
    on_artist: Option<OnClick>,
    on_album: Option<OnClick>,
}

/// A text that opens (the artist, the album): as wide as the text, underlined on mouse hover,
/// and the click does not reach the row.
fn link(id: SharedString, text: gpui::Div, handler: Option<OnClick>) -> gpui::AnyElement {
    match handler {
        Some(handler) => div()
            .flex()
            .min_w_0()
            .child(
                text.id(id)
                    .cursor_pointer()
                    .hover(|style| style.underline())
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |event, window, cx| {
                        cx.stop_propagation();
                        handler(event, window, cx);
                    }),
            )
            .into_any_element(),
        None => text.into_any_element(),
    }
}

impl TrackRow {
    pub fn new(id: impl Into<ElementId>, data: TrackData) -> Self {
        Self {
            id: id.into(),
            data,
            show_album: true,
            selected: false,
            playing: None,
            spot: None,
            preview: Preview::Live,
            show_more: true,
            cover: true,
            on_panel: false,
            soft: false,
            groove: None,
            on_click: None,
            on_like: None,
            on_download: None,
            on_more: None,
            on_artist: None,
            on_album: None,
        }
    }

    /// Il nome dell'artista apre la sua pagina.
    pub fn on_artist(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_artist = Some(std::rc::Rc::new(handler));
        self
    }

    /// The album title (in its column) opens its page.
    pub fn on_album(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_album = Some(std::rc::Rc::new(handler));
        self
    }

    /// «Altro»: opens the track's menu (whoever shows it anchors it to `ClickEvent::position`).
    pub fn on_more(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_more = Some(std::rc::Rc::new(handler));
        self
    }

    /// The «Altro» button (track menu): it is removed where the menu is not there yet.
    pub fn show_more(mut self, show: bool) -> Self {
        self.show_more = show;
        self
    }

    /// Cuore: mette o toglie «mi piace».
    pub fn on_like(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_like = Some(std::rc::Rc::new(handler));
        self
    }

    /// Download: downloads, cancels, retries, or removes the track (any state except `NotDownloadable`).
    pub fn on_download(
        mut self,
        handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_download = Some(std::rc::Rc::new(handler));
        self
    }

    /// A compact row without a cover (44 dp): album pages, the Home feature.
    pub fn cover(mut self, cover: bool) -> Self {
        self.cover = cover;
        self
    }

    /// An album's row (D-055): no cover, which is the album's, and the shape of the song `width` dp wide before
    /// the actions, at the full row height.
    pub fn groove(mut self, track: uuid::Uuid, width: f32) -> Self {
        self.cover = false;
        self.groove = Some((track, width));
        self
    }

    /// The row sits on a `surface` panel (queue, side panel): its hover fill is one step lighter.
    pub fn on_panel(mut self) -> Self {
        self.on_panel = true;
        self
    }

    /// The Moonlit row (D-017): no hairline under it; spacing and a rounded (`SOFT`) hover fill separate the
    /// rows, and the cover takes `SOFT` corners. Same height, columns, states and focus ring.
    pub fn soft(mut self) -> Self {
        self.soft = true;
        self
    }

    /// Colonna album (visibile da 1100 dp in su).
    pub fn show_album(mut self, show: bool) -> Self {
        self.show_album = show;
        self
    }

    /// Multiple selection: the index becomes a tick.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The row's track is the one playing/paused/loading.
    pub fn playing(mut self, state: PlayState) -> Self {
        self.playing = Some(state);
        self
    }

    /// Come [`TrackRow::playing`], ma l'equalizzatore lo dipinge `Shell` sopra la vista: la riga segna
    /// only the place. For rows inside a `.cached()` view, so that it does not redo at every frame.
    pub fn playing_at(mut self, state: PlayState, spot: &PlayingSpot) -> Self {
        self.playing = Some(state);
        self.spot = Some(spot.clone());
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The row's hover fill: one step above the page (D-055), one more on a `surface` backing (a menu), where it would
/// not show.
pub fn row_hover_fill(on_panel: bool) -> psytify_design::tokens::color::Rgba {
    if on_panel { md::scheme().surface_container_high } else { identity::palette::RAISED }
}

/// The hairline under a row, across its content (from the index to the duration), not the hover fill.
pub fn row_rule(window: &Window, inset: f32) -> gpui::Div {
    div()
        .absolute()
        .bottom_0()
        .left(dp(inset))
        .right(dp(inset))
        .h(hairline(window))
        .bg(md::c(md::scheme().outline_variant))
}

impl RenderOnce for TrackRow {
    /// The identity track row (D-013): 52 dp with a 40 dp `XS` cover, 44 dp without. Columns: index (28 dp,
    /// right-aligned, mono, zero-padded) | cover | title over artist | album | actions | duration (mono).
    /// Radius 0 and a hairline under the content. Hover: `surface` fill, the index becomes the play glyph,
    /// heart, download and more fade in. Pressed `surface-elevated`. Selected `surface-elevated` with a
    /// check. Playing: accent bars in the index slot (the title stays `text-primary`; the bars are the
    /// signal, and paused they stand still). Focus: inset ring. Unavailable: 38 %.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let available = self.data.available;
        let wired = wire(&self.id, !available, self.preview, window, cx);
        let v = wired.visual;
        let fill = if v.pressed || self.selected {
            Some(md::c(scheme.surface_container_highest))
        } else if v.hover_t > 0.0 && available {
            Some(md::alpha(row_hover_fill(self.on_panel), v.hover_t))
        } else {
            None
        };
        let hot = v.hovered && available;
        let shown = v.hover_t > 0.0 && available;
        let fade_in = |element: gpui::AnyElement| div().opacity(v.hover_t).child(element).into_any_element();
        let dim = |token| if available { md::c(token) } else { md::alpha(scheme.on_surface, 0.38) };
        let title_color = dim(scheme.on_surface);
        let body_color = dim(scheme.on_surface_variant);
        let row_h = if self.cover || self.groove.is_some() {
            identity::space::ROW
        } else {
            identity::space::ROW_COMPACT
        };
        let slot = identity::space::ICON_SMALL;

        let index: gpui::AnyElement = if self.selected {
            Icon::new(icons::CHECK, md::c(scheme.primary)).size(slot).into_any_element()
        } else if let Some(state) = self.playing {
            match &self.spot {
                Some(spot) => spot.marker(state).into_any_element(),
                None => Equalizer::new(state).into_any_element(),
            }
        } else if hot {
            Icon::new(icons::PLAY_ARROW, md::c(scheme.on_surface)).size(slot).into_any_element()
        } else {
            div()
                .id_type(identity::typography::NUMERIC)
                .text_color(body_color)
                .child(SharedString::from(self.data.index.to_string()))
                .into_any_element()
        };

        let id = format!("{:?}", self.id);
        let action = identity::space::CONTROL - 4.0;
        let heart = if self.data.liked || shown {
            let mut heart = IconButton::new(SharedString::from(format!("{id}-heart")), sprite::ICON_HEART)
                .icon_on(sprite::ICON_HEART_FILL)
                .on_style(OnStyle::Active)
                .selected(self.data.liked)
                .size(action)
                .tooltip(
                    if self.data.liked { "Rimuovi dai preferiti" } else { "Aggiungi ai preferiti" },
                    None,
                );
            if let Some(handler) = self.on_like.clone() {
                heart = heart.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx);
                });
            }
            if self.data.liked { heart.into_any_element() } else { fade_in(heart.into_any_element()) }
        } else {
            div().size(dp(action)).into_any_element()
        };
        let more = if shown && self.show_more {
            let mut more = IconButton::new(SharedString::from(format!("{id}-more")), sprite::ICON_MORE)
                .size(action)
                .tooltip("Altro", None);
            if let Some(handler) = self.on_more.clone() {
                more = more.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx);
                });
            }
            fade_in(more.into_any_element())
        } else {
            div().size(dp(action)).into_any_element()
        };
        // The download shows on hover; a state (queued, running, done, failed, lost file) is seen
        // always. If it cannot be downloaded, the space stays.
        let download_visible = hot || !matches!(self.data.download, DownloadState::Available);
        let download = if download_visible {
            let clickable = !matches!(self.data.download, DownloadState::NotDownloadable);
            let indicator =
                DownloadIndicator::new(SharedString::from(format!("{id}-dl")), self.data.download);
            let slot = div().w(dp(action)).flex().justify_center();
            match self.on_download.clone().filter(|_| clickable) {
                Some(handler) => slot
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-dl-hit")))
                            .cursor_pointer()
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |event, window, cx| {
                                cx.stop_propagation();
                                handler(event, window, cx);
                            })
                            .child(indicator),
                    )
                    .into_any_element(),
                None => slot.child(indicator).into_any_element(),
            }
        } else {
            div().w(dp(action)).into_any_element()
        };

        let mut row = wired
            .element
            .relative()
            .h(dp(row_h))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(12.0))
            .px(dp(ROW_PAD))
            .child(div().w(dp(INDEX_W)).flex_none().flex().items_center().justify_end().child(index));
        if self.cover {
            let corner = if self.soft { identity::shape::SOFT } else { identity::shape::XS };
            row = row.child(
                Cover::new(ROW_THUMB).url(self.data.cover_url.clone()).radius(corner).unavailable(!available),
            );
        }
        row = row.child(
            div()
                .flex_1()
                .flex_grow(3.0)
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id_type(identity::typography::TRACK_TITLE)
                        .text_color(title_color)
                        .truncate()
                        .child(self.data.title),
                )
                .child(link(
                    SharedString::from(format!("{id}-artist")),
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(body_color)
                        .truncate()
                        .child(if available {
                            self.data.artist
                        } else {
                            SharedString::from("Non disponibile")
                        }),
                    self.on_artist.filter(|_| available),
                )),
        );
        if self.show_album {
            row = row.child(
                div().flex_1().flex_grow(2.0).min_w_0().child(link(
                    SharedString::from(format!("{id}-album")),
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(body_color)
                        .truncate()
                        .child(self.data.album),
                    self.on_album.filter(|_| available),
                )),
            );
        }
        if let Some((track, width)) = self.groove {
            row = row.child(super::groove::Groove::new(track, width));
        }
        row = row
            .child(div().flex().items_center().flex_none().child(heart).child(download).child(more))
            .child(
                div()
                    .w(dp(DURATION_W))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .id_type(identity::typography::NUMERIC)
                    .text_color(body_color)
                    .child(self.data.duration),
            )
            .when(!self.soft, |row| row.child(row_rule(window, ROW_PAD)))
            .child(inset_ring(corner_of(self.soft), wired.focus.clone(), v.force_ring));
        if self.soft {
            row = row.rounded(crate::theme::r(identity::shape::SOFT));
        }
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        let row = with_secondary_click(row, self.on_more);
        with_click(row, if available { self.on_click } else { None })
    }
}

/// The corner of a row's fill and focus ring: square, or `SOFT` for the Moonlit rows (D-017).
pub fn corner_of(soft: bool) -> f32 {
    if soft { identity::shape::SOFT } else { identity::shape::NONE }
}

/// The row's side padding: the hover fill reaches this far past the content and the hairline.
pub const ROW_PAD: f32 = 8.0;
/// The index column.
pub const INDEX_W: f32 = 28.0;
/// The duration column.
pub const DURATION_W: f32 = 48.0;

/// The cover of a track row: 40 dp, `XS` corners.
pub const ROW_THUMB: f32 = 40.0;

/// Deterministic sample row for the gallery and the load tests (no real data).
pub fn sample(ix: usize) -> TrackData {
    const TITLES: [&str; 8] = [
        "Neon Harbour",
        "Paper Lanterns",
        "Static Bloom",
        "Low Tide Radio",
        "Glass Orchard",
        "Night Ferry",
        "Copper Skies",
        "Slow Machines",
    ];
    const ARTISTS: [&str; 5] = ["Ada Vale", "The Quiet Engines", "Mio Kanda", "Orbit Choir", "Sol Ferro"];
    let secs = 120 + (ix * 37) % 240;
    TrackData {
        index: (ix + 1) as u32,
        title: SharedString::from(format!("{} {}", TITLES[ix % TITLES.len()], ix / TITLES.len() + 1)),
        artist: SharedString::from(ARTISTS[ix % ARTISTS.len()]),
        album: SharedString::from(format!("Album {}", ix / 12 + 1)),
        duration: SharedString::from(format!("{}:{:02}", secs / 60, secs % 60)),
        liked: ix.is_multiple_of(7),
        download: match ix % 9 {
            0 => DownloadState::Done,
            1 => DownloadState::NotDownloadable,
            _ => DownloadState::Available,
        },
        available: ix % 13 != 5,
        cover_url: None,
    }
}
