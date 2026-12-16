//! A personal mix of the Home's «Creati per te» (D-037), as the GPUI mix page (`desktop/src/app/mixes_page.rs`):
//! the header with the mix's artwork, «01 · DAILY MIX», the name and the artists, Riproduci, Casuale,
//! «Scarica tutto» and «Salva come playlist»; the description; then the tracks, as the other collections. The
//! mixes are the core's (`Snapshot::mixes`): they are built from what was listened to, so this page needs no
//! server, and it asks the core for nothing when it opens.

use psytify_core::Command;
use psytify_core::Snapshot;
use psytify_core::command::LibraryCmd;
use psytify_core::config::MAX_PLAYLISTS;
use psytify_core::mixes::PersonalMix;
use uuid::Uuid;

use super::album::button;
use super::collection::collection;
use super::{Art, Built, Mark, PageAction, PageStatus, Route, Row, Target, Tone};

/// The lead picture of a mix, drawn full bleed on its card and on its page: the first of `covers` (the lead
/// artist's portrait when the library knows one, else the first cover), or the first track's cover. Pure.
pub(crate) fn lead(mix: &PersonalMix) -> Option<String> {
    mix.covers
        .iter()
        .map(String::as_str)
        .chain(mix.tracks.iter().filter_map(|track| track.cover_url.as_deref()))
        .find(|url| !url.trim().is_empty())
        .map(str::to_owned)
}

/// The mono line of a mix: its number as listed and its kind in capitals, «01 · DAILY MIX». Pure.
pub(crate) fn kicker(number: usize, kind: &str) -> String {
    format!("{number:02} · {}", kind.to_uppercase())
}

pub(super) fn build(id: &str, snapshot: &Snapshot) -> Built {
    let Some((at, mix)) = snapshot.mixes.iter().enumerate().find(|(_, mix)| mix.id == id) else {
        // The mixes were rebuilt without it, or the page came back from a saved stack before they were made.
        let mut page = Built::titled("Mix");
        page.status = PageStatus::Empty {
            message: "Questo mix non c'è più: i mix si aggiornano con i tuoi ascolti. Ritrova quelli di oggi nella Home."
                .into(),
        };
        return page;
    };
    let mut page = collection(&mix.title, Art::Cover { url: lead(mix) }, &mix.tracks, snapshot);
    page.title = "Mix".into();
    if let Some(header) = page.header.as_mut() {
        header.kicker = kicker(at + 1, mix.kind.badge());
        header.subtitle = Some(mix.subtitle.clone()).filter(|artists| !artists.is_empty());
        header.buttons.extend(save_as_playlist(&mut page.actions, mix, snapshot));
    }
    if !mix.description.is_empty() {
        let row = Row::Note { key: "n:description".into(), text: mix.description.clone(), tone: Tone::Plain };
        page.rows.insert(0, row);
        page.marks.insert(0, Mark::None);
        page.targets.insert(0, Target::None);
    }
    page
}

/// «Salva come playlist»: a new playlist of the library with the mix's name and tracks. Once there is one with
/// exactly these tracks the button says so and opens it, so a second tap does not make a twin. `None` when
/// the library cannot take another playlist.
fn save_as_playlist(
    actions: &mut Vec<(PageAction, Target)>,
    mix: &PersonalMix,
    snapshot: &Snapshot,
) -> Option<super::HeaderButton> {
    let ids = || mix.tracks.iter().map(|track| track.id);
    let saved = snapshot.library.playlists.iter().find(|playlist| {
        playlist.tracks.len() == mix.tracks.len() && playlist.tracks.iter().map(|t| t.id).eq(ids())
    });
    if let Some(playlist) = saved {
        let target = Target::Open(Route::Playlist { id: playlist.id.to_string() });
        actions.push((PageAction::SavePlaylist, target));
        return Some(button(PageAction::SavePlaylist, "Playlist salvata", false, true));
    }
    if mix.tracks.is_empty() || snapshot.library.playlists.len() >= MAX_PLAYLISTS {
        return None;
    }
    let create = LibraryCmd::CreatePlaylist {
        id: Uuid::new_v4(),
        name: mix.title.clone(),
        tracks: mix.tracks.to_vec(),
        pending: Vec::new(),
    };
    let notice = format!("Mix salvato come playlist «{}»", mix.title);
    actions.push((PageAction::SavePlaylist, Target::Notify(Command::library(create), notice)));
    Some(button(PageAction::SavePlaylist, "Salva come playlist", false, false))
}
