//! Common pieces of the pages that list catalogue tracks (collections, album, artist): the texts of a
//! row already ready, the download state of a track, the label of «Scarica tutto» and the count of the
//! batch, the track playing. Pure functions on the core's views.

use std::sync::Arc;

use gpui::{
    ClickEvent, Context, Entity, EventEmitter, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div,
};
use psytify_core::api::Track;
use psytify_core::command::DownloadsCmd;
use psytify_core::snapshot::{DownloadsView, ItemState, PlaybackView};
use psytify_design::{identity, sprite};
use uuid::Uuid;

use super::{Page, PageEvent, play_state};
use crate::components::control::{Preview, wire, with_click};
use crate::components::indicators::{DownloadState, PlayState};
use crate::components::page_header::hero_button;
use crate::components::tooltip::with_tooltip;
use crate::components::track_row::TrackRow;
use crate::core_model::CoreModel;
use crate::format;
use crate::md::icons::{self, Icon};
use crate::md::shape::{focus_ring, static_ring};
use crate::theme::{IdText, dp, md, r};

/// A row's texts, ready: the view does not format or allocate strings at every draw.
#[derive(Clone, Debug)]
pub struct RowText {
    pub title: SharedString,
    pub artist: SharedString,
    pub album: SharedString,
    pub duration: SharedString,
    pub cover_url: Option<SharedString>,
}

impl RowText {
    pub fn of(track: &Track) -> Self {
        Self {
            title: track.title.clone().into(),
            artist: track.artist.name.clone().into(),
            album: track
                .album
                .as_ref()
                .map_or_else(|| SharedString::from("Singolo"), |a| a.title.clone().into()),
            duration: format::clock_ms(track.duration_ms).into(),
            cover_url: track.cover_url.clone().map(SharedString::from),
        }
    }
}

/// A track's download state, like a track cell: first the queue (queued, running,
/// failed: also a track already on the device that is being downloaded again), then the index (on the device, or
/// the lost file: to download again), then whether it can be downloaded.
pub fn download_state(downloads: &DownloadsView, track: &Track) -> DownloadState {
    if let Some(item) = downloads.item(track.id) {
        return match item.state {
            ItemState::Queued => DownloadState::Queued,
            ItemState::Failed(_) => DownloadState::Error,
            _ => DownloadState::Downloading(item.percent().map_or(0.0, |p| f32::from(p) / 100.0)),
        };
    }
    if downloads.saved_ids.contains(&track.id) {
        return if downloads.lost_reason(track.id).is_some() {
            DownloadState::Lost
        } else {
            DownloadState::Done
        };
    }
    if track.can_download() { DownloadState::Available } else { DownloadState::NotDownloadable }
}

/// The click command on the download cell:
/// - `Queued | Downloading(_)` -> `Cancel`
/// - `Done` -> `Remove`
/// - `Error` -> `Retry`
/// - `Available | Lost` -> `Download`
pub fn download_command(downloads: &DownloadsView, track: &Track) -> DownloadsCmd {
    match download_state(downloads, track) {
        DownloadState::Queued | DownloadState::Downloading(_) => DownloadsCmd::Cancel(track.id),
        DownloadState::Done => DownloadsCmd::Remove(track.id),
        DownloadState::Error => DownloadsCmd::Retry(track.id),
        DownloadState::Available | DownloadState::Lost | DownloadState::NotDownloadable => {
            DownloadsCmd::Download(Box::new(track.clone()))
        }
    }
}

/// Whether the collection/album has at least one downloadable track and every downloadable track is
/// currently saved and offline-ready on the device. Pure.
pub fn all_downloaded(downloads: &DownloadsView, tracks: &[Track]) -> bool {
    let mut any_downloadable = false;
    for track in tracks {
        if track.can_download() {
            any_downloadable = true;
            if !downloads.is_offline_ready(track.id) {
                return false;
            }
        }
    }
    any_downloadable
}

/// All track IDs in `tracks` that are currently saved in `downloads`. Pure.
pub fn saved_track_ids(downloads: &DownloadsView, tracks: &[Track]) -> Arc<[Uuid]> {
    tracks.iter().filter(|t| downloads.is_saved(t.id)).map(|t| t.id).collect()
}

/// Shared header download action for playlists and albums:
/// - Active batch: interactive Cancel Batch pill (`count` + `X` icon, `"Annulla download in corso"`).
/// - All downloadable tracks saved: Remove-All button (`ICON_DOWNLOADED` -> `ICON_TRASH` on hover, `"Rimuovi tutti i download"`).
/// - Otherwise: `Scarica tutto` / `Scarica i brani disponibili` hero button.
#[derive(IntoElement)]
pub struct HeaderDownloadAction {
    id_prefix: &'static str,
    core: Entity<CoreModel>,
    tracks: Arc<[Track]>,
    batch: Option<SharedString>,
    all_saved: bool,
    download_label: Option<&'static str>,
}

impl HeaderDownloadAction {
    pub fn new(
        id_prefix: &'static str,
        core: Entity<CoreModel>,
        tracks: Arc<[Track]>,
        downloads: &DownloadsView,
        batch: Option<SharedString>,
        download_label: Option<&'static str>,
    ) -> Option<Self> {
        let all_saved = all_downloaded(downloads, &tracks);
        if batch.is_none() && !all_saved && download_label.is_none() {
            return None;
        }
        Some(Self { id_prefix, core, tracks, batch, all_saved, download_label })
    }
}

impl RenderOnce for HeaderDownloadAction {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let scheme = md::scheme();
        if let Some(count) = self.batch {
            let id = gpui::ElementId::from(SharedString::from(format!("{}-cancel-batch", self.id_prefix)));
            let wired = wire(&id, false, Preview::Live, window, cx);
            let v = wired.visual;
            let fill = if v.pressed {
                md::c(scheme.surface_container_highest)
            } else {
                md::alpha(scheme.on_surface, 0.08 + 0.06 * v.hover_t)
            };
            let close_color =
                if v.hovered || v.pressed { md::c(scheme.error) } else { md::c(scheme.on_surface_variant) };
            let height = identity::space::CONTROL_LARGE + 4.0;
            let radius = identity::shape::PILL;
            let ring =
                if v.force_ring { static_ring(radius) } else { focus_ring(radius, wired.focus.clone()) };
            let pill = wired
                .element
                .relative()
                .flex_none()
                .h(dp(height))
                .px(dp(identity::space::S4))
                .rounded(r(radius))
                .bg(fill)
                .flex()
                .items_center()
                .gap(dp(identity::space::S2))
                .child(
                    div()
                        .id_type(identity::typography::NUMERIC)
                        .text_color(md::c(scheme.on_surface))
                        .child(count),
                )
                .child(Icon::new(icons::CLOSE, close_color).size(16.0))
                .child(ring);
            let core = self.core;
            let track_ids: Arc<[Uuid]> = self.tracks.iter().map(|t| t.id).collect();
            let clickable = with_click(
                pill,
                Some(std::rc::Rc::new(move |_: &ClickEvent, _, cx| {
                    core.read(cx).downloads(DownloadsCmd::CancelBatch(Arc::clone(&track_ids)));
                })),
            );
            return with_tooltip(clickable, "Annulla download in corso", None).into_any_element();
        }

        if self.all_saved {
            let id = gpui::ElementId::from(SharedString::from(format!("{}-remove-all", self.id_prefix)));
            let wired = wire(&id, false, Preview::Live, window, cx);
            let v = wired.visual;
            let side = identity::space::CONTROL_LARGE + 4.0;
            let radius = identity::shape::ROUND;
            let fill = if v.pressed {
                md::c(scheme.surface_container_highest)
            } else {
                md::alpha(scheme.on_surface, 0.08 + 0.06 * v.hover_t)
            };
            let glyph = if v.hovered || v.pressed {
                Icon::new(icons::DELETE, md::c(scheme.error)).size(20.0)
            } else {
                Icon::new(icons::DOWNLOAD_FOR_OFFLINE, md::c(scheme.on_surface)).size(20.0)
            };
            let ring =
                if v.force_ring { static_ring(radius) } else { focus_ring(radius, wired.focus.clone()) };
            let btn = wired
                .element
                .relative()
                .flex_none()
                .size(dp(side))
                .rounded(r(radius))
                .bg(fill)
                .flex()
                .items_center()
                .justify_center()
                .child(glyph)
                .child(ring);
            let core = self.core;
            let tracks = self.tracks;
            let clickable = with_click(
                btn,
                Some(std::rc::Rc::new(move |_: &ClickEvent, _, cx| {
                    let downloads = Arc::clone(&core.read(cx).snapshot().downloads);
                    let ids = saved_track_ids(&downloads, &tracks);
                    if !ids.is_empty() {
                        core.read(cx).downloads(DownloadsCmd::RemoveTracks(ids));
                    }
                })),
            );
            return with_tooltip(clickable, "Rimuovi tutti i download", None).into_any_element();
        }

        if let Some(label) = self.download_label {
            let id = SharedString::from(format!("{}-download", self.id_prefix));
            let core = self.core;
            let tracks = self.tracks;
            return hero_button(id, sprite::ICON_DOWNLOAD)
                .tooltip(label, None)
                .on_click(move |_: &ClickEvent, _, cx| {
                    core.read(cx).downloads(DownloadsCmd::DownloadAll(Arc::clone(&tracks)));
                })
                .into_any_element();
        }

        div().into_any_element()
    }
}

/// «Scarica tutto» or «Scarica i brani disponibili»; `None` if none can be downloaded.
pub fn download_all_label(tracks: &[Track]) -> Option<&'static str> {
    let downloadable = tracks.iter().filter(|t| t.can_download()).count();
    match downloadable {
        0 => None,
        n if n == tracks.len() => Some("Scarica tutto"),
        _ => Some("Scarica i brani disponibili"),
    }
}

/// The «Scarica tutto» count while the batch downloads («3/10»).
pub fn batch_label(view: &DownloadsView) -> Option<SharedString> {
    view.batch_progress().map(|(done, total)| format!("{done}/{total}").into())
}

/// The playing track and how to show it (the equaliser lime only while it plays).
pub fn now_playing(view: &PlaybackView) -> Option<(Uuid, PlayState)> {
    play_state(view).and_then(|state| view.queue.current().map(|track| (track.id, state)))
}

/// The artist's name and the album's title on the row open their pages (a single has no album).
pub fn with_links<T: EventEmitter<PageEvent>>(row: TrackRow, track: &Track, cx: &mut Context<T>) -> TrackRow {
    let artist = track.artist.id;
    let row = row.on_artist(
        cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Artist(artist)))),
    );
    match track.album.as_ref().map(|album| album.id) {
        Some(album) => row.on_album(
            cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Album(album)))),
        ),
        None => row,
    }
}

/// The rest handler of an external row ([`crate::components::source_row::SourceRow::on_rest`]): the core
/// resolves the result in the background, so a press then plays at once instead of waiting seconds for the
/// server to turn a catalogue track into a playable one.
pub fn prefetch(
    core: &gpui::Entity<crate::core_model::CoreModel>,
    item: &psytify_core::api::models::SourceItem,
) -> impl Fn(&mut gpui::App) + 'static {
    let (core, source, id) = (core.clone(), item.source, item.id.clone());
    move |cx| {
        core.read(cx).external(psytify_core::command::ExternalCmd::Prefetch { source, id: id.clone() });
    }
}

/// How long a right click on an external result waits for the server to resolve it before giving up.
const MENU_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// The track menu of an external result (official catalogue, other sources), opened with the right button. A
/// result is not a track until the server resolves it: if it is already resolved (pressed or prefetched: the
/// pointer rested on it on its way to the click) the menu opens at once; otherwise the page asks for it and the
/// menu opens where the right click was as soon as the track arrives ([`SourceMenu::arrived`]).
#[derive(Default)]
pub struct SourceMenu {
    waiting: Option<(psytify_core::snapshot::Importing, gpui::Point<gpui::Pixels>, std::time::Instant)>,
}

impl SourceMenu {
    /// A right click on `item` at `at`: the menu, if the track is already known.
    pub fn ask(
        &mut self,
        core: &gpui::Entity<crate::core_model::CoreModel>,
        item: &psytify_core::api::models::SourceItem,
        at: gpui::Point<gpui::Pixels>,
        links: &psytify_core::snapshot::ImportLinks,
        cx: &gpui::App,
    ) -> Option<super::TrackMenu> {
        let key = psytify_core::snapshot::Importing::Source(item.source, item.id.clone());
        if let Some(track) = links.track(&key) {
            self.waiting = None;
            return Some(super::TrackMenu { track: track.clone(), at, from_playlist: None });
        }
        core.read(cx).external(psytify_core::command::ExternalCmd::Prefetch {
            source: item.source,
            id: item.id.clone(),
        });
        self.waiting = Some((key, at, std::time::Instant::now()));
        None
    }

    /// After each change of the external view: the menu that was waiting for its track, once it is there.
    pub fn arrived(&mut self, links: &psytify_core::snapshot::ImportLinks) -> Option<super::TrackMenu> {
        let (key, at, since) = self.waiting.as_ref()?;
        if since.elapsed() > MENU_WAIT {
            self.waiting = None;
            return None;
        }
        let menu = super::TrackMenu { track: links.track(key)?.clone(), at: *at, from_playlist: None };
        self.waiting = None;
        Some(menu)
    }
}

/// A click anywhere on the row, or Enter: the gesture that plays a row (owner, 2026-12-13: «se clicco, pure se
/// non proprio preciso sul play, comunque la starta»). The second click of a double click is ignored, so a
/// habitual double click starts the track once instead of restarting it.
pub fn plays(event: &ClickEvent) -> bool {
    match event {
        ClickEvent::Keyboard(_) => true,
        _ => event.click_count() == 1,
    }
}

#[cfg(test)]
mod tests {
    use psytify_core::api::models::fixtures;

    use super::*;

    #[test]
    fn a_right_click_waits_for_its_track_then_gives_up() {
        use psytify_core::api::models::SourceKind;
        use psytify_core::snapshot::{ImportLinks, Importing};
        let key = Importing::Source(SourceKind::YouTube, "abc".to_owned());
        let at = gpui::point(gpui::px(10.0), gpui::px(20.0));
        let mut menu = SourceMenu { waiting: Some((key.clone(), at, std::time::Instant::now())) };
        // The track is not there yet: nothing opens and the menu keeps waiting.
        assert_eq!(menu.arrived(&ImportLinks::default()), None);
        assert!(menu.waiting.is_some());
        // Too late: the menu is dropped instead of popping up long after the click.
        let late = std::time::Instant::now() - MENU_WAIT - std::time::Duration::from_secs(1);
        menu.waiting = Some((key, at, late));
        assert_eq!(menu.arrived(&ImportLinks::default()), None);
        assert!(menu.waiting.is_none());
    }

    #[test]
    fn download_all_says_whether_every_track_can_be_kept() {
        let mut open = fixtures::track(1);
        open.downloadable = true;
        let closed = fixtures::track(2);
        assert_eq!(download_all_label(&[open.clone()]), Some("Scarica tutto"));
        assert_eq!(download_all_label(&[open, closed.clone()]), Some("Scarica i brani disponibili"));
        assert_eq!(download_all_label(&[closed]), None);
        assert_eq!(download_all_label(&[]), None);
    }

    #[test]
    fn the_download_cell_follows_the_queue_then_the_index() {
        use std::sync::Arc;

        use psytify_core::api::DownloadQuality;
        use psytify_core::offline::{Lost, SavedTrack};
        use psytify_core::snapshot::{Item, LostReason};

        let mut open = fixtures::track(1);
        open.downloadable = true;
        let closed = fixtures::track(2);
        let mut view = DownloadsView::default();
        assert_eq!(download_state(&view, &open), DownloadState::Available);
        assert_eq!(download_state(&view, &closed), DownloadState::NotDownloadable);
        assert!(matches!(download_command(&view, &open), DownloadsCmd::Download(_)));

        // On the device; then the file disappears: it is downloaded again.
        let saved = SavedTrack {
            track: open.clone(),
            path: "/dati/Download/a.flac".into(),
            format: "flac".into(),
            quality: Some(DownloadQuality::Lossless),
            size: 10,
            sha256: String::new(),
        };
        view.saved = vec![saved].into();
        view.saved_ids = Arc::new([open.id].into_iter().collect());
        assert_eq!(download_state(&view, &open), DownloadState::Done);
        assert!(matches!(download_command(&view, &open), DownloadsCmd::Remove(id) if id == open.id));
        assert!(all_downloaded(&view, &[open.clone(), closed.clone()]));
        view.lost = vec![Lost { id: open.id, reason: LostReason::Missing }].into();
        assert_eq!(download_state(&view, &open), DownloadState::Lost);
        assert!(matches!(download_command(&view, &open), DownloadsCmd::Download(_)));
        assert!(!all_downloaded(&view, &[open.clone(), closed]));

        // While it downloads again the queue counts; a failed download is retried.
        let item = |state| Item {
            track: Arc::new(open.clone()),
            quality: DownloadQuality::High,
            state,
            batched: false,
        };
        view.items = vec![item(ItemState::Queued)].into();
        assert_eq!(download_state(&view, &open), DownloadState::Queued);
        assert!(matches!(download_command(&view, &open), DownloadsCmd::Cancel(id) if id == open.id));
        view.items = vec![item(ItemState::Downloading { received: 5, total: Some(10) })].into();
        assert_eq!(download_state(&view, &open), DownloadState::Downloading(0.5));
        assert!(matches!(download_command(&view, &open), DownloadsCmd::Cancel(id) if id == open.id));
        view.items = vec![item(ItemState::Failed(psytify_core::error::AppError::Network))].into();
        assert_eq!(download_state(&view, &open), DownloadState::Error);
        assert!(matches!(download_command(&view, &open), DownloadsCmd::Retry(id) if id == open.id));
    }

    #[test]
    fn a_track_without_an_album_is_a_single() {
        let mut track = fixtures::track(3);
        track.album = None;
        assert_eq!(RowText::of(&track).album, SharedString::from("Singolo"));
    }
}
