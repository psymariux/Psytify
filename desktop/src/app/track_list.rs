//! Common pieces of the pages that list catalogue tracks (collections, album, artist): the texts of a
//! row already ready, the download state of a track, the label of «Scarica tutto» and the count of the
//! batch, the track playing. Pure functions on the core's views.

use gpui::{ClickEvent, Context, EventEmitter, SharedString};
use psytify_core::api::Track;
use psytify_core::command::DownloadsCmd;
use psytify_core::snapshot::{DownloadsView, ItemState, PlaybackView};
use uuid::Uuid;

use super::{Page, PageEvent, play_state};
use crate::components::indicators::{DownloadState, PlayState};
use crate::components::track_row::TrackRow;
use crate::format;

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

/// The click command on the download cell: «Riprova» for a failed download (with the quality it
/// had), otherwise «Scarica» (also a lost file, which the core replaces).
pub fn download_command(downloads: &DownloadsView, track: &Track) -> DownloadsCmd {
    match download_state(downloads, track) {
        DownloadState::Error => DownloadsCmd::Retry(track.id),
        _ => DownloadsCmd::Download(Box::new(track.clone())),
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
        view.lost = vec![Lost { id: open.id, reason: LostReason::Missing }].into();
        assert_eq!(download_state(&view, &open), DownloadState::Lost);
        assert!(matches!(download_command(&view, &open), DownloadsCmd::Download(_)));

        // While it downloads again the queue counts; a failed download is retried.
        let item = |state| Item {
            track: Arc::new(open.clone()),
            quality: DownloadQuality::High,
            state,
            batched: false,
        };
        view.items = vec![item(ItemState::Queued)].into();
        assert_eq!(download_state(&view, &open), DownloadState::Queued);
        view.items = vec![item(ItemState::Downloading { received: 5, total: Some(10) })].into();
        assert_eq!(download_state(&view, &open), DownloadState::Downloading(0.5));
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
