//! «Brani che ti piacciono» or a playlist of the library, as the GPUI collection page: the header with
//! the count and the length, Riproduci and Casuale, then the tracks with their covers. A tap plays
//! the collection from there, or pauses the current track. These lists can be long: the app reads
//! them a page of rows at a time.

use std::sync::Arc;

use psytify_core::Command;
use psytify_core::Snapshot;
use psytify_core::api::Track;
use psytify_core::catalog::Load;
use psytify_core::command::{CollabCmd, LibraryCmd, PlaybackCmd, SocialCmd};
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

/// Why the visibility pill does nothing without an account.
const SIGN_IN_TO_PUBLISH: &str = "Accedi per pubblicare";

/// What the notice says after the visibility pill flips: the state the playlist is in now.
fn visibility_notice(public: bool) -> String {
    if public { "Playlist ora pubblica" } else { "Playlist ora privata" }.to_owned()
}

fn own_owner_name(snapshot: &Snapshot) -> String {
    snapshot
        .social
        .account
        .profile()
        .map(|profile| {
            if profile.display_name.trim().is_empty() {
                profile.handle.clone()
            } else {
                profile.display_name.clone()
            }
        })
        .unwrap_or_else(|| "Tu".to_owned())
}

pub(super) fn playlist(id: Uuid, snapshot: &Snapshot) -> Built {
    let Some(playlist) = snapshot.library.playlists.iter().find(|playlist| playlist.id == id) else {
        let mut page = Built::titled("Playlist");
        page.status = PageStatus::Empty { message: "Questa playlist non è più nella libreria.".into() };
        return page;
    };
    let tracks: Arc<[Track]> = Arc::from(playlist.tracks.as_slice());
    let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
    // The person's own image, else the first cover there is (`Playlist::art_url`).
    let mut page = collection(&playlist.name, Art::Cover { url: playlist.art_url() }, &tracks, snapshot);
    let working = cover_work(snapshot, playlist.id);
    let profile = snapshot.social.account.profile();
    let owner_handle = profile.map(|p| p.handle.clone());
    // A playlist is served from an account: signed out it stays private whatever the flag says, and the pill
    // only says why it does not toggle.
    let can_publish = snapshot.social.account.me().is_some();
    let public = playlist.public && can_publish;
    let handle =
        snapshot.collab.playlists.get(&playlist.id).map(|c| c.owner_handle.clone()).unwrap_or_else(|| {
            psytify_core::collab::effective_handle(
                profile.map(|p| p.handle.as_str()),
                &snapshot.collab.guest_handle,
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
        header.kicker = if public { "Playlist pubblica" } else { "Playlist privata" }.into();
        header.public_toggle = Some(public);
        header.public_hint = (!can_publish).then(|| SIGN_IN_TO_PUBLISH.to_owned());
        header.show_owner_strip = true;
        header.subtitle = Some(own_owner_name(snapshot));
        header.subtitle_opens = owner_handle.is_some();
        header.owner_avatar = profile.and_then(|p| p.avatar_url.clone());
        header.meta = format::playlist_length(tracks.len(), total);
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
        let excluded = snapshot.library.is_playlist_taste_excluded(playlist.id);
        let taste_label =
            if excluded { "Includi nel profilo dei gusti" } else { "Escludi dal profilo dei gusti" };
        header.buttons.push(button(PageAction::ToggleExcludeTaste, taste_label, false, excluded));
        header.buttons.push(button(PageAction::Delete, "Elimina", false, false));
        if let Some(info) = snapshot.collab.playlists.get(&playlist.id)
            && info.contributors.len() > 1
        {
            header.meta = format!("{} · {} collaboratori", header.meta, info.contributors.len());
        }
        header.note = working;
    }
    let (id, name) = (playlist.id, playlist.name.clone());
    if let Some(handle) = owner_handle {
        page.action(PageAction::OpenArtist, Target::Open(Route::Profile { handle }));
    }
    if can_publish {
        let command = Command::library(LibraryCmd::SetPlaylistPublic { id, public: !playlist.public });
        page.action(PageAction::TogglePublic, Target::Notify(command, visibility_notice(!playlist.public)));
    }
    page.action(PageAction::Rename, Target::Dialog(Request::Rename { id, name: name.clone() }));
    let taste_notice = if snapshot.library.is_playlist_taste_excluded(id) {
        format!("«{name}» inclusa nel profilo dei gusti")
    } else {
        format!("«{name}» esclusa dal profilo dei gusti")
    };
    page.action(
        PageAction::ToggleExcludeTaste,
        Target::Notify(Command::library(LibraryCmd::ToggleExcludePlaylist(id)), taste_notice),
    );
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
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let cover =
            open.cover_url.clone().or_else(|| tracks.iter().find_map(|track| track.cover_url.clone()));
        let mut page = collection(&open.name, Art::Cover { url: cover }, &tracks, snapshot);
        page.title = "Playlist pubblica".into();
        if let Some(header) = page.header.as_mut() {
            header.kicker = "Playlist pubblica".into();
            header.show_owner_strip = true;
            header.subtitle = Some(open.owner.display_name.clone());
            header.subtitle_opens = true;
            header.owner_avatar = open.owner.avatar_url.clone();
            header.meta = format::playlist_length(tracks.len(), total);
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
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let cover = bundle
            .playlist
            .cover_url
            .clone()
            .or_else(|| tracks.iter().find_map(|track| track.cover_url.clone()));
        let mut page = collection(&bundle.playlist.title, Art::Cover { url: cover }, &tracks, snapshot);
        page.title = "Playlist condivisa".into();
        if let Some(header) = page.header.as_mut() {
            header.kicker = "Playlist condivisa".into();
            header.show_owner_strip = true;
            header.subtitle = Some(bundle.playlist.owner_name.clone());
            header.subtitle_opens = true;
            header.meta = format::playlist_length(tracks.len(), total);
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
        public_toggle: None,
        show_owner_strip: false,
        owner_avatar: None,
        public_hint: None,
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

#[cfg(test)]
mod tests {
    use psytify_core::api::Me;
    use psytify_core::api::social::MyProfile;
    use psytify_core::config::Playlist;
    use psytify_core::snapshot::Account;

    use super::*;
    use crate::test_support::track;

    #[test]
    fn playlist_header_shows_visibility_owner_strip_and_hooks() {
        let mut t = track(1);
        t.duration_ms = 2_880_000;
        let mut list = Playlist::new("Sera", vec![t]);
        list.public = false;
        let id = list.id;
        let mut snapshot = Snapshot::default();
        let mut library = (*snapshot.library).clone();
        library.playlists = vec![list].into();
        snapshot.library = Arc::new(library);
        let mut social = (*snapshot.social).clone();
        social.account = Account::SignedIn(Me {
            user_id: "u1".into(),
            admin: false,
            profile: Some(MyProfile {
                handle: "psy".into(),
                display_name: "Psymariux".into(),
                avatar_url: Some("https://cdn.example/a.png".into()),
                share_activity: true,
            }),
        });
        snapshot.social = Arc::new(social);

        let built = playlist(id, &snapshot);
        assert!(built.header.is_some());
        if let Some(header) = built.header.as_ref() {
            assert_eq!(header.kicker, "Playlist privata");
            assert_eq!(header.public_toggle, Some(false));
            assert!(header.show_owner_strip);
            assert_eq!(header.public_hint, None);
            assert_eq!(header.subtitle.as_deref(), Some("Psymariux"));
            assert_eq!(header.owner_avatar.as_deref(), Some("https://cdn.example/a.png"));
            assert_eq!(header.meta, "1 brano, 48 min");
        }
        assert!(built.actions.iter().any(|(a, _)| *a == PageAction::TogglePublic));
        let toggle = built.actions.iter().find(|(a, _)| *a == PageAction::TogglePublic);
        assert!(matches!(
            toggle,
            Some((_, Target::Notify(_, text))) if text.as_str() == "Playlist ora pubblica"
        ));
    }

    #[test]
    fn signed_out_the_visibility_pill_is_private_and_does_not_toggle() {
        let mut list = Playlist::new("Sera", vec![track(1)]);
        list.public = true;
        let id = list.id;
        let mut snapshot = Snapshot::default();
        let mut library = (*snapshot.library).clone();
        library.playlists = vec![list].into();
        snapshot.library = Arc::new(library);

        let built = playlist(id, &snapshot);
        assert!(built.header.is_some());
        if let Some(header) = built.header.as_ref() {
            assert_eq!(header.kicker, "Playlist privata");
            assert_eq!(header.public_toggle, Some(false));
            assert_eq!(header.public_hint.as_deref(), Some("Accedi per pubblicare"));
        }
        assert!(!built.actions.iter().any(|(a, _)| *a == PageAction::TogglePublic));
    }
}
