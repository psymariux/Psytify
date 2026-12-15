//! «Brani che ti piacciono» or a playlist of the library, as the GPUI collection page: the header with
//! the count and the length, Riproduci and Casuale, then the tracks with their covers. A tap plays
//! the collection from there, or pauses the current track. These lists can be long: the app reads
//! them a page of rows at a time.

use std::sync::Arc;

use psytify_core::Command;
use psytify_core::Snapshot;
use psytify_core::api::Track;
use psytify_core::catalog::Load;
use psytify_core::command::{CollabCmd, PlaybackCmd, SocialCmd};
use psytify_core::snapshot::CoverPhase;
use uuid::Uuid;

use super::album::{button, download_all};
use super::{
    Art, Built, Header, HeaderButton, Mark, PageAction, PageStatus, Route, Row, RowState, Target, Tone,
};
use crate::dialog::Request;
use crate::downloads::DownloadMark;
use crate::format;

pub(super) fn liked(snapshot: &Snapshot) -> Built {
    let tracks: Arc<[Track]> = Arc::from(&snapshot.library.liked[..]);
    let mut page = collection("Brani che ti piacciono", Art::Liked, &tracks, snapshot);
    if tracks.is_empty() {
        page.status =
            PageStatus::Empty { message: "Metti il cuore a un brano dal player: lo ritrovi qui.".into() };
    }
    page
}

pub(super) fn playlist(id: Uuid, snapshot: &Snapshot) -> Built {
    let Some(playlist) = snapshot.library.playlists.iter().find(|playlist| playlist.id == id) else {
        let mut page = Built::titled("Playlist");
        page.status = PageStatus::Empty { message: "Questa playlist non è più nella libreria.".into() };
        return page;
    };
    let tracks: Arc<[Track]> = Arc::from(playlist.tracks.as_slice());
    // The person's own image, else the first cover there is (`Playlist::art_url`).
    let mut page = collection(&playlist.name, Art::Cover { url: playlist.art_url() }, &tracks, snapshot);
    let working = cover_work(snapshot, playlist.id);
    let handle =
        snapshot.collab.playlists.get(&playlist.id).map(|c| c.owner_handle.clone()).unwrap_or_else(|| {
            psytify_core::collab::effective_handle(
                snapshot.social.account.profile().map(|p| p.handle.as_str()),
            )
        });
    let remote_id = snapshot.collab.playlists.get(&playlist.id).map_or(playlist.id, |c| c.remote_playlist_id);
    let share_url =
        psytify_core::collab::playlist_share_url(&snapshot.collab.share_base_url, &handle, remote_id);
    page.action(PageAction::Share, Target::SharePlaylist(share_url, playlist.id));
    page.action(
        PageAction::Collaborate,
        Target::Dialog(Request::Collab { id: playlist.id, name: playlist.name.clone() }),
    );
    if let Some(header) = page.header.as_mut() {
        header.buttons.push(button(PageAction::Share, "Condividi", false, false));
        header.buttons.push(button(PageAction::Collaborate, "Invita collaboratori", false, false));
        header.buttons.push(HeaderButton {
            enabled: working.is_none(),
            ..button(PageAction::ChangeImage, "Cambia immagine", false, false)
        });
        if playlist.cover.is_some() {
            header.buttons.push(HeaderButton {
                enabled: working.is_none(),
                ..button(PageAction::RemoveImage, "Rimuovi immagine", false, false)
            });
        }
        header.buttons.push(button(PageAction::Rename, "Rinomina", false, false));
        header.buttons.push(button(PageAction::Delete, "Elimina", false, false));
        if let Some(info) = snapshot.collab.playlists.get(&playlist.id)
            && info.contributors.len() > 1
        {
            header.meta = format!("{} · {} collaboratori", header.meta, info.contributors.len());
        }
        header.note = working;
    }
    let (id, name) = (playlist.id, playlist.name.clone());
    page.action(PageAction::Rename, Target::Dialog(Request::Rename { id, name: name.clone() }));
    page.action(PageAction::RemoveImage, Target::Dialog(Request::RemoveCover { id, name: name.clone() }));
    page.action(PageAction::Delete, Target::Dialog(Request::Delete { id, name }));
    if !playlist.pending.is_empty() {
        let text = format!("{} in arrivo: entrano uno alla volta.", format::tracks(playlist.pending.len()));
        page.note("pending", text, Tone::Waiting);
    }
    if tracks.is_empty() && playlist.pending.is_empty() {
        page.status = PageStatus::Empty { message: "Questa playlist è vuota.".into() };
    }
    page
}

/// What the page says while the server takes or drops the playlist's image.
fn cover_work(snapshot: &Snapshot, playlist: Uuid) -> Option<String> {
    let work = snapshot.social.cover.as_ref().filter(|work| work.playlist == playlist)?;
    match work.phase {
        CoverPhase::Uploading => Some("Carico l'immagine…".to_owned()),
        CoverPhase::Removing => Some("Tolgo l'immagine…".to_owned()),
        CoverPhase::Failed(_) => None,
    }
}

/// A friend's public playlist (from their profile): «Playlist pubblica», the owner (who opens their
/// profile), Riproduci, Casuale and «Scarica tutto»; the core keeps one open (`SocialView::playlist`).
pub(super) fn public(handle: &str, id: Uuid, snapshot: &Snapshot) -> Built {
    if let Some(Load::Ready(open)) = &snapshot.social.playlist
        && open.id == id
    {
        let tracks = Arc::clone(&open.tracks);
        let cover =
            open.cover_url.clone().or_else(|| tracks.iter().find_map(|track| track.cover_url.clone()));
        let mut page = collection(&open.name, Art::Cover { url: cover }, &tracks, snapshot);
        page.title = "Playlist pubblica".into();
        if let Some(header) = page.header.as_mut() {
            header.kicker = "Playlist pubblica".into();
            header.subtitle = Some(format!("di {}", open.owner.display_name));
            header.subtitle_opens = true;
            let share_url = psytify_core::collab::playlist_share_url(
                &snapshot.collab.share_base_url,
                &open.owner.handle,
                open.id,
            );
            header.buttons.push(button(PageAction::Share, "Condividi", false, false));
            page.action(
                PageAction::Share,
                Target::CopyNotify(share_url, "Link della playlist copiato".to_owned()),
            );
        }
        let owner = Route::Profile { handle: open.owner.handle.clone() };
        page.action(PageAction::OpenArtist, Target::Open(owner));
        if tracks.is_empty() {
            page.status = PageStatus::Empty { message: "Questa playlist è vuota.".into() };
        }
        return page;
    }
    if let Some(Load::Ready(bundle)) = &snapshot.collab.opened_shared
        && bundle.playlist.id == id
    {
        let tracks: Arc<[Track]> =
            Arc::from(bundle.tracks.iter().cloned().map(Track::from).collect::<Vec<_>>());
        let cover = bundle
            .playlist
            .cover_url
            .clone()
            .or_else(|| tracks.iter().find_map(|track| track.cover_url.clone()));
        let mut page = collection(&bundle.playlist.title, Art::Cover { url: cover }, &tracks, snapshot);
        page.title = "Playlist condivisa".into();
        if let Some(header) = page.header.as_mut() {
            header.kicker = "Playlist condivisa".into();
            header.subtitle = Some(format!("di {}", bundle.playlist.owner_name));
            header.subtitle_opens = true;
            let share_url = psytify_core::collab::playlist_share_url(
                &snapshot.collab.share_base_url,
                &bundle.playlist.owner_handle,
                bundle.playlist.id,
            );
            header.buttons.push(button(PageAction::Share, "Condividi", false, false));
            page.action(
                PageAction::Share,
                Target::CopyNotify(share_url, "Link della playlist copiato".to_owned()),
            );
        }
        let owner = Route::Profile { handle: bundle.playlist.owner_handle.clone() };
        page.action(PageAction::OpenArtist, Target::Open(owner));
        if tracks.is_empty() {
            page.status = PageStatus::Empty { message: "Questa playlist è vuota.".into() };
        }
        return page;
    }
    let failed = match (&snapshot.social.playlist, &snapshot.collab.opened_shared) {
        (Some(Load::Failed(error)), Some(Load::Failed(_)) | None) | (None, Some(Load::Failed(error))) => {
            Some(error.to_string())
        }
        _ => None,
    };
    if let Some(message) = failed {
        let mut page = Built::titled("Playlist pubblica");
        if snapshot.social.account.me().is_some() {
            let reload = SocialCmd::OpenFriendPlaylist { handle: handle.to_owned(), id };
            page.action(PageAction::Retry, Target::Send(Command::Social(reload)));
        } else {
            let reload = CollabCmd::OpenShared { handle: handle.to_owned(), id };
            page.action(PageAction::Retry, Target::Send(Command::Collab(reload)));
        }
        page.status = PageStatus::Failed { message };
        return page;
    }
    Built::titled("Playlist pubblica")
}

pub(super) fn collection(title: &str, art: Art, tracks: &Arc<[Track]>, snapshot: &Snapshot) -> Built {
    let mut page = Built::titled("Playlist");
    let total = tracks.iter().map(|t| t.duration_ms).sum();
    let mut buttons = Vec::new();
    if !tracks.is_empty() {
        buttons.push(button(PageAction::Play, "Riproduci", true, false));
        buttons.push(button(PageAction::Shuffle, "Casuale", false, false));
        page.action(PageAction::Play, Target::Play(Arc::clone(tracks), 0));
        let shuffle = Command::Playback(PlaybackCmd::ShufflePlay(Arc::clone(tracks)));
        page.action(PageAction::Shuffle, Target::Send(shuffle));
    }
    buttons.extend(download_all(&mut page, tracks, &snapshot.downloads));
    page.header = Some(Header {
        kicker: "Playlist".into(),
        title: title.to_owned(),
        subtitle: None,
        subtitle_opens: false,
        meta: format::length(tracks.len(), total),
        art,
        buttons,
        note: None,
    });
    page.status = PageStatus::Ready;
    for (index, track) in tracks.iter().enumerate() {
        let row = Row::Track {
            key: format!("track:{index}:{}", track.id),
            number: None,
            art: Some(Art::Cover { url: track.cover_url.clone() }),
            title: track.title.clone(),
            subtitle: track.artist.name.clone(),
            duration: format::clock(track.duration_ms),
            state: RowState::Idle,
            more: false,
            download: DownloadMark::None,
        };
        page.push(row, Mark::Track(track.id), Target::Play(Arc::clone(tracks), index));
    }
    page
}
