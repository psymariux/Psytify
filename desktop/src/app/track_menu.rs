//! A track's «Altro» / right-click menu: «Riproduci», «Riproduci subito dopo», «Aggiungi alla coda»,
//! «Avvia radio»; «Salva nei brani che ti piacciono» / «Rimuovi dai brani che ti piacciono», «Aggiungi a una
//! playlist» (the list of playlists, with «Nuova playlist…» at the top) and, in a playlist, «Togli da questa
//! playlist»; «Vai all'artista», «Vai all'album» (if the track has one), «Segui l'artista» / «Smetti di
//! seguire» and «Copia titolo e artista»; then the downloads ([`DownloadItems`]): «Scarica · qualità» and
//! «Scarica in…» (the four qualities, with the tick on the one from the settings) for a downloadable track
//! that is neither already on the device nor in progress, «Rimuovi dai download» for a track in the index.
//! The download notices are given by the core.
//!
//! The menu sits above everything and `Shell` holds it; the page says only which track and where ([`TrackMenu`]).
//! Each entry becomes a [`MenuChoice`], which `Shell` turns into a command to the core and, where the earlier client gave one,
//! into a local notice ([`choice_notice`]).

use gpui::{Pixels, Point, SharedString};
use psytify_core::api::{DownloadQuality, Track};
use psytify_core::config::Playlist;
use psytify_core::snapshot::DownloadsView;
use uuid::Uuid;

use crate::notices::Notice;

/// The open menu: the track, where (the top-left corner) and, if it comes from a playlist, which one and at
/// which position.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackMenu {
    pub track: Track,
    pub at: Point<Pixels>,
    pub from_playlist: Option<(Uuid, usize)>,
}

/// Which panel of the menu is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuLevel {
    #[default]
    Main,
    /// The list of playlists, in a side panel next to the main one (which stays open).
    Playlists,
    /// The qualities of «Scarica in…», in a side panel next to the main one.
    Qualities,
}

/// Height of a menu entry (`MenuItem`), in dp.
const ENTRY_H: f32 = 48.0;
/// Height of a separator (1 dp line with 8 dp above and below), in dp.
const SEPARATOR_H: f32 = 17.0;
/// Gap between the main panel and its side panel, in dp.
pub const SIDE_GAP: f32 = 8.0;

/// The vertical distance, from the top of the main panel, at which a side panel starts so that its first
/// entry lines up with the entry that opens it («Aggiungi a una playlist» / «Scarica in…»). `None` for
/// [`MenuLevel::Main`]. It mirrors the order of the entries in `Shell::track_menu_panel`: a panel and its
/// side panel share the same 8 dp vertical padding, so the padding cancels out.
pub fn side_panel_offset(level: MenuLevel, from_playlist: bool, has_album: bool) -> Option<f32> {
    // Riproduci, subito dopo, coda, radio | like | «Aggiungi a una playlist»
    let (mut entries, mut separators) = (5, 1);
    match level {
        MenuLevel::Main => return None,
        MenuLevel::Playlists => {}
        MenuLevel::Qualities => {
            // «Aggiungi a una playlist», «Togli da questa playlist», | artist, album, follow, taste, copy |
            // «Scarica · qualità»
            entries += 1 + usize::from(from_playlist) + 1 + usize::from(has_album) + 3 + 1;
            separators += 2;
        }
    }
    Some(entries as f32 * ENTRY_H + separators as f32 * SEPARATOR_H)
}

/// Clamps a side panel's vertical offset so it stays within a main panel capped at `max_h` dp (never pushed
/// below the main panel or off the bottom of a short window). Pure.
pub fn clamp_side_offset(offset: f32, max_h: f32, side_items: usize) -> f32 {
    let side_h = (side_items as f32 * ENTRY_H + 16.0).min(max_h);
    offset.clamp(0.0, (max_h - side_h).max(0.0))
}

/// A chosen entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuChoice {
    Play,
    PlayNext,
    Enqueue,
    ToggleLike,
    ShowPlaylists,
    NewPlaylist,
    AddTo(Uuid),
    RemoveFromPlaylist,
    Radio,
    GoToArtist,
    GoToAlbum,
    ToggleFollow,
    ToggleExcludeTaste,
    Copy,
    /// «Scarica · qualità»: at the quality of the settings.
    Download,
    /// «Scarica in…»: opens the list of qualities.
    ShowQualities,
    DownloadAs(DownloadQuality),
    RemoveDownload,
}

/// The menu's download entries, decided on opening from the state of the downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadItems {
    /// «Scarica · qualità» and «Scarica in…».
    pub offer: bool,
    /// «Rimuovi dai download».
    pub remove: bool,
    /// The quality of the settings (in the label and with the tick in the list).
    pub quality: DownloadQuality,
}

impl DownloadItems {
    /// A track already on the device with its file in place is not downloaded again, nor one
    /// in progress; one in the index (even with a lost file) can be removed.
    pub fn of(track: &Track, downloads: &DownloadsView) -> Self {
        Self {
            offer: track.can_download()
                && !downloads.is_busy(track.id)
                && !downloads.is_offline_ready(track.id),
            remove: downloads.is_saved(track.id),
            quality: downloads.quality,
        }
    }
}

/// «Scarica · Alta»: the entry that downloads at the quality of the settings.
pub fn download_label(quality: DownloadQuality) -> String {
    use psytify_core::locale::{S, t};
    format!("{} · {}", t(S::download_prefix), quality.label())
}

/// The «Scarica in…» entries: «Alta · AAC 256 kbps», one per quality, in the core's order.
pub fn quality_items() -> Vec<(DownloadQuality, SharedString)> {
    DownloadQuality::ALL
        .iter()
        .map(|quality| (*quality, SharedString::from(format!("{} · {}", quality.label(), quality.detail()))))
        .collect()
}

/// The text of «Copia titolo e artista».
pub fn copy_text(track: &Track) -> String {
    format!("{} — {}", track.title, track.artist.name)
}

/// The entry to save or remove a track from liked songs: label and icon.
pub fn like_item(liked: bool) -> (&'static str, &'static str) {
    use psytify_core::locale::{S, t};
    if liked {
        (t(S::menu_unlike), psytify_design::sprite::ICON_HEART_FILL)
    } else {
        (t(S::menu_like), psytify_design::sprite::ICON_HEART)
    }
}

/// The entry to follow the artist: label and icon according to whether you already follow them.
pub fn follow_item(following: bool) -> (&'static str, &'static str) {
    use psytify_core::locale::{S, t};
    if following {
        (t(S::menu_unfollow), psytify_design::sprite::ICON_CHECK)
    } else {
        (t(S::menu_follow), psytify_design::sprite::ICON_USER_PLUS)
    }
}

/// The entry to exclude or re-include a track or playlist in the taste profile: label and icon.
pub fn exclude_taste_item(excluded: bool) -> (&'static str, &'static str) {
    use psytify_core::locale::{S, t};
    if excluded {
        (t(S::menu_include_taste), psytify_design::sprite::ICON_CHECK)
    } else {
        (t(S::menu_exclude_taste), psytify_design::sprite::ICON_SPARKLE)
    }
}

/// The notice of an entry; `None` where none is given or the core gives it.
pub fn choice_notice(choice: MenuChoice, track: &Track, playlists: &[Playlist]) -> Option<Notice> {
    use psytify_core::locale::{S, t};
    match choice {
        MenuChoice::PlayNext => Some(Notice::info(format!("«{}» {}", track.title, t(S::play_next_notice)))),
        MenuChoice::Enqueue => Some(Notice::info(format!("«{}» {}", track.title, t(S::queue_added)))),
        MenuChoice::AddTo(id) => {
            let playlist = playlists.iter().find(|playlist| playlist.id == id)?;
            Some(Notice::info(if playlist.contains(track.id) {
                format!("«{}» {} «{}»", track.title, t(S::notice_already_in), playlist.name)
            } else {
                format!("«{}» {} «{}»", track.title, t(S::notice_added_to), playlist.name)
            }))
        }
        MenuChoice::Copy => Some(Notice::info(t(S::copied))),
        // The radio is announced by the core (`PlaybackEvent::RadioStarted`), like the downloads; follow `Shell`.
        MenuChoice::Play
        | MenuChoice::ToggleLike
        | MenuChoice::ShowPlaylists
        | MenuChoice::Download
        | MenuChoice::ShowQualities
        | MenuChoice::DownloadAs(_)
        | MenuChoice::RemoveDownload
        | MenuChoice::NewPlaylist
        | MenuChoice::RemoveFromPlaylist
        | MenuChoice::Radio
        | MenuChoice::GoToArtist
        | MenuChoice::GoToAlbum
        | MenuChoice::ToggleFollow
        | MenuChoice::ToggleExcludeTaste => None,
    }
}

/// The entries of the playlist list: id and name, already ready.
pub fn playlist_items(playlists: &[Playlist]) -> Vec<(Uuid, SharedString)> {
    playlists.iter().map(|playlist| (playlist.id, SharedString::from(playlist.name.clone()))).collect()
}

#[cfg(test)]
mod tests {
    use psytify_core::api::models::fixtures;

    use super::*;

    #[test]
    fn the_side_panel_lines_up_with_the_entry_that_opens_it() {
        assert_eq!(side_panel_offset(MenuLevel::Main, false, true), None);
        // 5 entries and 1 separator above «Aggiungi a una playlist».
        assert_eq!(side_panel_offset(MenuLevel::Playlists, false, true), Some(5.0 * 48.0 + 17.0));
        // 6 + 1 + 1 + 3 + 1 = 12 entries and 3 separators above «Scarica in…» with an album...
        let with_album = side_panel_offset(MenuLevel::Qualities, false, true);
        assert_eq!(with_album, Some(12.0 * 48.0 + 3.0 * 17.0));
        // ...one entry less without it, one more inside a playlist.
        assert_eq!(side_panel_offset(MenuLevel::Qualities, false, false), Some(11.0 * 48.0 + 3.0 * 17.0));
        assert_eq!(side_panel_offset(MenuLevel::Qualities, true, true), Some(13.0 * 48.0 + 3.0 * 17.0));
    }

    #[test]
    fn side_panel_offset_clamps_within_short_viewport_max_height() {
        // 1000x760 window: main panel max_h = 608 dp; Qualities in a playlist starts at 675 dp otherwise.
        let raw = side_panel_offset(MenuLevel::Qualities, true, true).unwrap();
        let clamped = clamp_side_offset(raw, 608.0, 4);
        assert_eq!(clamped, 608.0 - (4.0 * 48.0 + 16.0));
        assert!(clamped + 4.0 * 48.0 + 16.0 <= 608.0);
        // When there is enough room, offset is unchanged.
        assert_eq!(clamp_side_offset(257.0, 720.0, 4), 257.0);
        // A taller-than-viewport side panel pins cleanly to 0.
        assert_eq!(clamp_side_offset(257.0, 300.0, 10), 0.0);
    }

    #[test]
    fn adding_says_whether_the_track_was_already_there() {
        let track = fixtures::track(1);
        let with = Playlist::new("Sera", vec![track.clone()]);
        let without = Playlist::new("Notte", Vec::new());
        let lists = [with.clone(), without.clone()];
        let notice = |id| choice_notice(MenuChoice::AddTo(id), &track, &lists).map(|n| n.text.to_string());
        assert_eq!(notice(with.id).as_deref(), Some("«Brano 1» è già in «Sera»"));
        assert_eq!(notice(without.id).as_deref(), Some("«Brano 1» aggiunto a «Notte»"));
        assert_eq!(notice(Uuid::nil()), None, "una playlist sparita non dice niente");
    }

    #[test]
    fn the_queue_choices_say_what_happens_and_the_others_are_silent() {
        let track = fixtures::track(2);
        let text = |choice| choice_notice(choice, &track, &[]).map(|n| n.text.to_string());
        assert_eq!(text(MenuChoice::PlayNext).as_deref(), Some("«Brano 2» suonerà subito dopo"));
        assert_eq!(text(MenuChoice::Enqueue).as_deref(), Some("«Brano 2» aggiunto alla coda"));
        assert_eq!(text(MenuChoice::RemoveFromPlaylist), None);
        assert_eq!(text(MenuChoice::ShowPlaylists), None);
        assert_eq!(text(MenuChoice::Copy).as_deref(), Some("Copiato negli appunti"));
        assert_eq!(text(MenuChoice::Radio), None, "la radio la annuncia il core");
    }

    #[test]
    fn the_download_items_follow_the_state_of_the_track() {
        let track = fixtures::track(4);
        let mut downloads = DownloadsView { quality: DownloadQuality::High, ..DownloadsView::default() };
        let mut free = track.clone();
        free.downloadable = true;
        assert_eq!(
            DownloadItems::of(&free, &downloads),
            DownloadItems { offer: true, remove: false, quality: DownloadQuality::High }
        );
        let mut locked = track.clone();
        locked.downloadable = false;
        assert!(
            !DownloadItems::of(&locked, &downloads).offer,
            "una licenza che non lo consente non si scarica"
        );
        downloads.saved_ids = std::sync::Arc::new([free.id].into_iter().collect());
        let saved = DownloadItems::of(&free, &downloads);
        assert!(!saved.offer && saved.remove, "già sul dispositivo: si toglie, non si riscarica");
        assert_eq!(download_label(DownloadQuality::High), "Scarica · Alta");
        let items = quality_items();
        assert_eq!(items.len(), DownloadQuality::ALL.len());
        assert_eq!(items[1].1.as_ref(), "Alta · AAC 256 kbps");
        assert_eq!(choice_notice(MenuChoice::Download, &free, &[]), None, "l'avviso lo dà il core");
    }

    #[test]
    fn copy_and_follow_read_like_the_iced_menu() {
        let track = fixtures::track(3);
        assert_eq!(copy_text(&track), format!("Brano 3 — {}", track.artist.name));
        assert_eq!(follow_item(false).0, "Segui l'artista");
        assert_eq!(follow_item(true).0, "Smetti di seguire");
    }

    #[test]
    fn play_and_like_items_match_state() {
        let track = fixtures::track(5);
        assert_eq!(choice_notice(MenuChoice::Play, &track, &[]), None);
        assert_eq!(choice_notice(MenuChoice::ToggleLike, &track, &[]), None);
        assert_eq!(choice_notice(MenuChoice::ToggleExcludeTaste, &track, &[]), None);
        assert_eq!(
            like_item(false),
            ("Salva nei brani che ti piacciono", psytify_design::sprite::ICON_HEART)
        );
        assert_eq!(
            like_item(true),
            ("Rimuovi dai brani che ti piacciono", psytify_design::sprite::ICON_HEART_FILL)
        );
        assert_eq!(
            exclude_taste_item(false),
            ("Escludi dal profilo dei gusti", psytify_design::sprite::ICON_SPARKLE)
        );
        assert_eq!(
            exclude_taste_item(true),
            ("Includi nel profilo dei gusti", psytify_design::sprite::ICON_CHECK)
        );
    }
}
