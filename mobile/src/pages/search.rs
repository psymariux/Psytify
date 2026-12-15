//! Cerca: the results of `CatalogView::search` in one list, in the order of the phone layout and the
//! GPUI page (`desktop/src/app/search_page.rs`): filter chips (`Tutto`, `Brani`, `Artisti`, `Album`,
//! `Playlist`, `Lossless`), «Risultato migliore» hero highlight in `Tutto`, the official catalogue
//! (artists, tracks, albums and playlists), what the server already has (tracks, artists, albums)
//! and Internet Archive. The field sends `CatalogCmd::SearchInput`: the 300 ms wait and «the last
//! search wins» are the core's. With nothing searched, clearable past searches and «Esplora» genres.

use std::collections::HashSet;
use std::sync::Arc;

use psytify_core::Command;
use psytify_core::Snapshot;
use psytify_core::api::{
    AlbumSummary, ArtistSummary, DiscoverItem, MetaArtist, SourceItem, SourceKind, SourcePlaylist, Track,
};
use psytify_core::catalog::{EXPLORE_GENRES, Load};
use psytify_core::command::{CatalogCmd, ExternalCmd, LibraryCmd};
use psytify_core::error::AppError;
use psytify_core::search::{
    BestCandidates, BestMatch, LocalPlaylist, LocalTrack, local_search, pick_best_match,
};
use psytify_core::snapshot::Importing;
use uuid::Uuid;

use super::{
    Art, Built, Chip, Mark, PageAction, PageStatus, Route, Row, RowAction, RowState, SourceRef, Target, Tone,
    Ui,
};
use crate::downloads::DownloadMark;
use crate::format;

/// Official catalogue tracks shown: the others are found by refining the search.
const OFFICIAL_TRACKS: usize = 12;
/// Artists, albums and playlists shown per section.
const CARDS: usize = 6;

/// Quick genre and mood titles for the idle Search screen («Esplora»).
pub(crate) fn explore_genres() -> Vec<String> {
    EXPLORE_GENRES.iter().map(|genre| genre.title.to_owned()).collect()
}

/// Filter chips for search results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    All,
    Songs,
    Artists,
    Albums,
    Playlists,
    Lossless,
}

impl Kind {
    const ALL: [Self; 6] =
        [Self::All, Self::Songs, Self::Artists, Self::Albums, Self::Playlists, Self::Lossless];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Tutto",
            Self::Songs => "Brani",
            Self::Artists => "Artisti",
            Self::Albums => "Album",
            Self::Playlists => "Playlist",
            Self::Lossless => "Lossless",
        }
    }

    fn empty_message(self) -> &'static str {
        match self {
            Self::All => "Nessun risultato.",
            Self::Songs => "Nessun brano trovato per questa ricerca.",
            Self::Artists => "Nessun artista trovato per questa ricerca.",
            Self::Albums => "Nessun album trovato per questa ricerca.",
            Self::Playlists => "Nessuna playlist trovata per questa ricerca.",
            Self::Lossless => "Nessun brano lossless trovato per questa ricerca.",
        }
    }
}

fn is_lossless(track: &Track) -> bool {
    matches!(track.audio_format.to_ascii_lowercase().as_str(), "flac" | "wav" | "alac" | "aiff")
}

pub(super) fn build(snapshot: &Snapshot, ui: &Ui) -> Built {
    let search = &snapshot.catalog.search;
    let mut page = Built::titled("Cerca");
    match &search.results {
        Load::Idle => {
            history(&mut page, &snapshot.library.search_history);
            if page.rows.is_empty() {
                page.status = PageStatus::Empty {
                    message: "Cerca artisti, album e brani: nel catalogo ufficiale, nel server e su Internet Archive.".into(),
                };
            } else {
                page.status = PageStatus::Ready;
            }
            return page;
        }
        Load::Loading => return page,
        Load::Ready(_) | Load::Failed(_) => {}
    }

    let filter = ui.chip.min(Kind::ALL.len() - 1);
    let kind = Kind::ALL[filter];

    let results = search.results.ready();
    let official_artists: Vec<&MetaArtist> =
        if search.sources.is_loading() { Vec::new() } else { search.artists.iter().take(CARDS).collect() };
    let official_sources = search.sources.ready().map_or(&[][..], |items| &items[..]);
    let lists = search.playlists.ready().map_or(&[][..], |lists| &lists[..]);
    let official_albums: Vec<&SourcePlaylist> =
        lists.iter().filter(|l| l.kind != "playlist").take(CARDS).collect();
    let official_playlists: Vec<&SourcePlaylist> =
        lists.iter().filter(|l| l.kind == "playlist").take(CARDS).collect();

    let server_tracks_slice = results.map_or(&[][..], |r| &r.tracks[..]);
    let server_artists_slice = results.map_or(&[][..], |r| &r.artists[..]);
    let server_albums_slice = results.map_or(&[][..], |r| &r.albums[..]);
    let server_artists: Vec<&ArtistSummary> = server_artists_slice.iter().take(CARDS).collect();
    let server_albums: Vec<&AlbumSummary> = server_albums_slice.iter().take(CARDS).collect();
    let archive_items = search.discover.ready().map_or(&[][..], |items| &items[..]);

    let extra_lib = snapshot.catalog.library.tracks.ready().map_or(&[][..], |t| t.as_slice());
    let mut local = local_search(&search.submitted, &snapshot.library, extra_lib);
    let server_ids: HashSet<Uuid> = server_tracks_slice.iter().map(|t| t.id).collect();
    local.tracks.retain(|item| !server_ids.contains(&item.track.id));

    let any_overall = !official_artists.is_empty()
        || !official_sources.is_empty()
        || !official_albums.is_empty()
        || !official_playlists.is_empty()
        || !server_tracks_slice.is_empty()
        || !server_artists.is_empty()
        || !server_albums.is_empty()
        || !local.tracks.is_empty()
        || !local.playlists.is_empty()
        || !archive_items.is_empty()
        || matches!(search.sources, Load::Loading | Load::Failed(_))
        || matches!(search.discover, Load::Loading | Load::Failed(_));

    if any_overall {
        let chips = Kind::ALL
            .iter()
            .enumerate()
            .map(|(index, item)| Chip { label: item.label().to_owned(), on: index == filter })
            .collect();
        page.push(Row::Chips { key: "chips".into(), chips }, Mark::None, Target::None);
    }

    let server_tracks: Arc<[Track]> = Arc::from(server_tracks_slice);

    if kind == Kind::All
        && let Some(best) = pick_best_match(
            &search.submitted,
            &BestCandidates {
                official_artists: &search.artists,
                server_artists: server_artists_slice,
                tracks: server_tracks_slice,
                sources: official_sources,
                official_albums: &official_albums,
                server_albums: server_albums_slice,
                official_playlists: &official_playlists,
            },
        )
    {
        push_best_match(
            &mut page,
            best,
            &search.artists,
            server_artists_slice,
            &server_tracks,
            official_sources,
            &official_albums,
            server_albums_slice,
            &official_playlists,
        );
    }

    if matches!(kind, Kind::All | Kind::Artists) && !search.sources.is_loading() {
        cards(
            &mut page,
            "official-artists",
            "Artisti",
            artists_count(official_artists.len()),
            official_artists,
            official_artist,
        );
    }

    if matches!(kind, Kind::All | Kind::Playlists) && !local.playlists.is_empty() {
        let refs: Vec<&LocalPlaylist> = local.playlists.iter().collect();
        cards(
            &mut page,
            "local-playlists",
            "Le tue playlist",
            format!("{} playlist", refs.len()),
            refs,
            local_playlist_row,
        );
    }

    if matches!(kind, Kind::All | Kind::Songs) && !local.tracks.is_empty() {
        push_local_tracks(&mut page, &local.tracks);
    } else if kind == Kind::Lossless {
        let lossless_local: Vec<LocalTrack> =
            local.tracks.iter().filter(|item| is_lossless(&item.track)).cloned().collect();
        if !lossless_local.is_empty() {
            push_local_tracks(&mut page, &lossless_local);
        }
    }

    if matches!(kind, Kind::All | Kind::Songs) {
        section(
            &mut page,
            "official",
            "Catalogo ufficiale",
            "Cerco nel catalogo ufficiale…",
            &search.sources,
            OFFICIAL_TRACKS,
            source_row,
        );
    }

    if matches!(kind, Kind::All | Kind::Albums) {
        cards(
            &mut page,
            "official-albums",
            "Album",
            format!("{} album", official_albums.len()),
            official_albums,
            release,
        );
    }

    if matches!(kind, Kind::All | Kind::Playlists) {
        cards(
            &mut page,
            "official-playlists",
            "Playlist",
            format!("{} playlist", official_playlists.len()),
            official_playlists,
            release,
        );
    }

    if matches!(kind, Kind::All | Kind::Songs) && !server_tracks.is_empty() {
        push_server_tracks(&mut page, &server_tracks);
    }

    if kind == Kind::Lossless {
        let lossless_tracks: Arc<[Track]> =
            server_tracks.iter().filter(|track| is_lossless(track)).cloned().collect();
        if !lossless_tracks.is_empty() {
            push_server_tracks(&mut page, &lossless_tracks);
        }
    }

    if matches!(kind, Kind::All | Kind::Artists) {
        cards(
            &mut page,
            "server-artists",
            "Artisti nel catalogo",
            artists_count(server_artists.len()),
            server_artists,
            server_artist,
        );
    }

    if matches!(kind, Kind::All | Kind::Albums) {
        cards(
            &mut page,
            "server-albums",
            "Album nel catalogo",
            format!("{} album", server_albums.len()),
            server_albums,
            server_album,
        );
    }

    if matches!(kind, Kind::All | Kind::Playlists) && !local.playlists.is_empty() {
        let refs: Vec<&LocalPlaylist> = local.playlists.iter().collect();
        cards(
            &mut page,
            "local-playlists",
            "Le tue playlist",
            format!("{} playlist", refs.len()),
            refs,
            local_playlist_row,
        );
    }

    if matches!(kind, Kind::All | Kind::Songs) && !local.tracks.is_empty() {
        push_local_tracks(&mut page, &local.tracks);
    } else if kind == Kind::Lossless {
        let lossless_local: Vec<LocalTrack> =
            local.tracks.iter().filter(|item| is_lossless(&item.track)).cloned().collect();
        if !lossless_local.is_empty() {
            push_local_tracks(&mut page, &lossless_local);
        }
    }

    if matches!(kind, Kind::All | Kind::Songs) {
        section(
            &mut page,
            "archive",
            "Da Internet Archive",
            "Cerco su Internet Archive…",
            &search.discover,
            usize::MAX,
            archive_row,
        );
    } else if kind == Kind::Lossless {
        archive_lossless_section(&mut page, &search.discover);
    }

    // If overall search has results, keep `PageStatus::Ready` when a specific chip filters down to nothing
    // so the chip bar stays visible and the user can switch filters or tap «Mostra tutto».
    if any_overall && page.rows.len() <= 1 && kind != Kind::All {
        page.note("empty-filter", kind.empty_message().to_owned(), Tone::Plain);
        page.push(
            Row::Action { key: "reset-filter".into(), label: "Mostra tutto".into() },
            Mark::None,
            Target::ResetFilter,
        );
    }

    page.status = match &search.results {
        Load::Failed(error) if page.rows.is_empty() => PageStatus::Failed { message: error.to_string() },
        _ if page.rows.is_empty() => PageStatus::Empty {
            message: format!(
                "Nessun risultato per «{}». Controlla l'ortografia o prova con meno parole.",
                search.submitted
            ),
        },
        _ => PageStatus::Ready,
    };
    page
}

#[allow(clippy::too_many_arguments)]
fn push_best_match(
    page: &mut Built,
    best: BestMatch,
    official_artists: &[MetaArtist],
    server_artists: &[ArtistSummary],
    server_tracks: &Arc<[Track]>,
    sources: &[SourceItem],
    official_albums: &[&SourcePlaylist],
    server_albums: &[AlbumSummary],
    official_playlists: &[&SourcePlaylist],
) {
    match best {
        BestMatch::OfficialArtist(pos) => {
            let Some(artist) = official_artists.get(pos) else { return };
            page.heading("best", "Risultato migliore", String::new());
            let detail = if artist.fans > 0 {
                format!("Artista · {}", format::fans(artist.fans))
            } else {
                "Artista".to_owned()
            };
            item(
                page,
                format!("best:meta-artist:{}", artist.id),
                Art::Round { url: artist.image_url.clone() },
                &artist.name,
                detail,
                Target::Send(Command::Catalog(CatalogCmd::OpenMetaArtist(artist.id))),
            );
        }
        BestMatch::ServerArtist(pos) => {
            let Some(artist) = server_artists.get(pos) else { return };
            page.heading("best", "Risultato migliore", String::new());
            let mut detail = vec!["Artista".to_owned(), format::tracks(artist.track_count as usize)];
            if artist.album_count > 0 {
                detail.push(format!("{} album", artist.album_count));
            }
            item(
                page,
                format!("best:artist:{}", artist.id),
                Art::Round { url: artist.cover_url.clone() },
                &artist.name,
                detail.join(" · "),
                Target::Open(Route::artist(artist.id)),
            );
        }
        BestMatch::Track(pos) => {
            let Some(track) = server_tracks.get(pos) else { return };
            page.heading("best", "Risultato migliore", String::new());
            let mut subtitle = format!("Brano · {}", track.artist.name);
            if is_lossless(track) {
                subtitle.push_str(" · Lossless");
            }
            let row = Row::Track {
                key: format!("best:track:{}", track.id),
                number: None,
                art: Some(Art::Cover { url: track.cover_url.clone() }),
                title: track.title.clone(),
                subtitle,
                duration: format::clock(track.duration_ms),
                state: RowState::Idle,
                more: false,
                download: DownloadMark::None,
            };
            page.push(row, Mark::Track(track.id), Target::Play(Arc::clone(server_tracks), pos));
        }
        BestMatch::Source(pos) => {
            let Some(item_source) = sources.get(pos) else { return };
            page.heading("best", "Risultato migliore", String::new());
            let row = Row::Track {
                key: format!("best:source:{}", item_source.id),
                number: None,
                art: Some(Art::Cover { url: item_source.cover_url.clone() }),
                title: item_source.title.clone(),
                subtitle: format!("Brano · {}", source_detail(item_source)),
                duration: item_source.duration_ms.map(format::clock).unwrap_or_default(),
                state: RowState::Idle,
                more: false,
                download: DownloadMark::None,
            };
            let command = ExternalCmd::PlaySource {
                source: item_source.source,
                id: item_source.id.clone(),
                video: false,
            };
            page.push(
                row,
                Mark::Import(Importing::Source(item_source.source, item_source.id.clone())),
                Target::Send(Command::External(command)),
            );
        }
        BestMatch::ServerAlbum(pos) => {
            let Some(album) = server_albums.get(pos) else { return };
            page.heading("best", "Risultato migliore", String::new());
            let detail =
                format!("Album · {} · {}", album.artist.name, format::tracks(album.track_count as usize));
            item(
                page,
                format!("best:album:{}", album.id),
                Art::Cover { url: album.cover_url.clone() },
                &album.title,
                detail,
                Target::Open(Route::album(album.id)),
            );
        }
        BestMatch::OfficialAlbum(pos) => {
            let Some(release_item) = official_albums.get(pos) else { return };
            page.heading("best", "Risultato migliore", String::new());
            item(
                page,
                format!("best:release:{}", release_item.id),
                Art::Cover { url: release_item.cover_url.clone() },
                &release_item.title,
                release_detail(release_item),
                Target::Open(Route::Source { source: SourceRef::of(release_item) }),
            );
        }
        BestMatch::OfficialPlaylist(pos) => {
            let Some(release_item) = official_playlists.get(pos) else { return };
            page.heading("best", "Risultato migliore", String::new());
            item(
                page,
                format!("best:release:{}", release_item.id),
                Art::Cover { url: release_item.cover_url.clone() },
                &release_item.title,
                release_detail(release_item),
                Target::Open(Route::Source { source: SourceRef::of(release_item) }),
            );
        }
    }
}

fn push_server_tracks(page: &mut Built, tracks: &Arc<[Track]>) {
    page.heading("server", "Già nel catalogo", format::tracks(tracks.len()));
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
}

fn push_local_tracks(page: &mut Built, items: &[LocalTrack]) {
    let tracks: Arc<[Track]> = items.iter().map(|item| item.track.clone()).collect();
    page.heading("local-tracks", "Nella tua libreria", format::tracks(items.len()));
    for (index, local) in items.iter().enumerate() {
        let track = &local.track;
        let row = Row::Track {
            key: format!("local:{index}:{}", track.id),
            number: None,
            art: Some(Art::Cover { url: track.cover_url.clone() }),
            title: track.title.clone(),
            subtitle: format!("{} · {}", track.artist.name, local.source.label()),
            duration: format::clock(track.duration_ms),
            state: RowState::Idle,
            more: true,
            download: DownloadMark::None,
        };
        page.push(row, Mark::Track(track.id), Target::Play(Arc::clone(&tracks), index));
    }
}

fn local_playlist_row(page: &mut Built, index: usize, local: &LocalPlaylist) {
    let playlist = &local.playlist;
    let cover = playlist.art_url().or_else(|| playlist.tracks.iter().find_map(|t| t.cover_url.clone()));
    let detail = format!("Playlist · {}", format::tracks(playlist.tracks.len()));
    item(
        page,
        format!("local-playlist:{index}:{}", playlist.id),
        Art::Cover { url: cover },
        &playlist.name,
        detail,
        Target::Open(Route::Playlist { id: playlist.id.to_string() }),
    );
}

fn archive_lossless_section(page: &mut Built, load: &Load<Arc<[DiscoverItem]>>) {
    match load {
        Load::Idle => {}
        Load::Loading => {
            page.heading("archive", "Da Internet Archive", String::new());
            page.note("archive", "Cerco su Internet Archive…".to_owned(), Tone::Waiting);
        }
        Load::Failed(error) => {
            page.heading("archive", "Da Internet Archive", String::new());
            page.note("archive", problem(error), Tone::Error);
        }
        Load::Ready(items) => {
            let lossless: Vec<(usize, &DiscoverItem)> =
                items.iter().enumerate().filter(|(_, item)| item.lossless).collect();
            if lossless.is_empty() {
                return;
            }
            page.heading("archive", "Da Internet Archive", format::tracks(lossless.len()));
            for (index, item) in lossless {
                archive_row(page, index, item);
            }
        }
    }
}

fn artists_count(count: usize) -> String {
    if count == 1 { "1 artista".to_owned() } else { format!("{count} artisti") }
}

fn history(page: &mut Built, history: &[String]) {
    if history.is_empty() {
        return;
    }
    page.heading("history", "Ricerche recenti", String::new());
    page.action(PageAction::ClearHistory, Target::Send(Command::library(LibraryCmd::ForgetSearch(None))));
    for query in history {
        let row = Row::Item {
            key: format!("history:{query}"),
            art: Art::Search,
            title: query.clone(),
            detail: String::new(),
            state: RowState::Idle,
        };
        let at = page.rows.len();
        page.push(row, Mark::None, Target::Search(query.clone()));
        page.row_action(
            at,
            RowAction::Dismiss,
            Target::Send(Command::library(LibraryCmd::ForgetSearch(Some(query.clone())))),
        );
    }
}

/// A section that comes from an external search: at most `limit` rows, or its state while it is
/// not there.
fn section<T>(
    page: &mut Built,
    key: &str,
    title: &str,
    waiting: &str,
    load: &Load<Arc<[T]>>,
    limit: usize,
    row: fn(&mut Built, usize, &T),
) {
    match load {
        Load::Idle => {}
        Load::Ready(items) if items.is_empty() => {}
        Load::Loading => {
            page.heading(key, title, String::new());
            page.note(key, waiting.to_owned(), Tone::Waiting);
        }
        Load::Failed(error) => {
            page.heading(key, title, String::new());
            page.note(key, problem(error), Tone::Error);
        }
        Load::Ready(items) => {
            page.heading(key, title, format::tracks(items.len().min(limit)));
            for (index, item) in items.iter().take(limit).enumerate() {
                row(page, index, item);
            }
        }
    }
}

fn problem(error: &AppError) -> String {
    error.to_string()
}

/// A section of artists, albums or playlists, if it has any.
fn cards<T>(
    page: &mut Built,
    key: &str,
    title: &str,
    count: String,
    items: Vec<&T>,
    row: fn(&mut Built, usize, &T),
) {
    if items.is_empty() {
        return;
    }
    page.heading(key, title, count);
    for (index, item) in items.into_iter().enumerate() {
        row(page, index, item);
    }
}

fn item(page: &mut Built, key: String, art: Art, title: &str, detail: String, target: Target) {
    let row = Row::Item { key, art, title: title.to_owned(), detail, state: RowState::Idle };
    page.push(row, Mark::None, target);
}

/// «Artista · 12.400 fan». A tap brings the artist to the server; the page opens when it is there
/// (`CatalogEvent::MetaArtistOpened`).
fn official_artist(page: &mut Built, index: usize, artist: &MetaArtist) {
    let detail = if artist.fans > 0 {
        format!("Artista · {}", format::fans(artist.fans))
    } else {
        "Artista".to_owned()
    };
    let target = Target::Send(Command::Catalog(CatalogCmd::OpenMetaArtist(artist.id)));
    let art = Art::Round { url: artist.image_url.clone() };
    item(page, format!("meta-artist:{index}:{}", artist.id), art, &artist.name, detail, target);
}

/// «Album · Autore · 2021»: opens the source page.
fn release(page: &mut Built, index: usize, release: &SourcePlaylist) {
    let target = Target::Open(Route::Source { source: SourceRef::of(release) });
    let art = Art::Cover { url: release.cover_url.clone() };
    let key = format!("release:{index}:{}", release.id);
    item(page, key, art, &release.title, release_detail(release), target);
}

pub(super) fn release_detail(release: &SourcePlaylist) -> String {
    let mut detail = vec![release.kind_label(), release.owner.as_str()];
    if let Some(year) = release.year() {
        detail.push(year);
    }
    detail.retain(|part| !part.is_empty());
    detail.join(" · ")
}

/// «Artista · 12 brani · 2 album».
fn server_artist(page: &mut Built, index: usize, artist: &ArtistSummary) {
    let mut detail = vec!["Artista".to_owned(), format::tracks(artist.track_count as usize)];
    if artist.album_count > 0 {
        detail.push(format!("{} album", artist.album_count));
    }
    let art = Art::Round { url: artist.cover_url.clone() };
    let target = Target::Open(Route::artist(artist.id));
    item(page, format!("artist:{index}:{}", artist.id), art, &artist.name, detail.join(" · "), target);
}

/// «Album · Artista · 10 brani».
fn server_album(page: &mut Built, index: usize, album: &AlbumSummary) {
    let detail = format!("Album · {} · {}", album.artist.name, format::tracks(album.track_count as usize));
    let art = Art::Cover { url: album.cover_url.clone() };
    let target = Target::Open(Route::album(album.id));
    item(page, format!("album:{index}:{}", album.id), art, &album.title, detail, target);
}

/// «Artista» for the official catalogue, «YouTube · Artista» for the other sources.
pub(super) fn source_detail(item: &SourceItem) -> String {
    if item.source == SourceKind::Deezer {
        item.artist.clone()
    } else {
        format!("{} · {}", item.source.label(), item.artist)
    }
}

/// A track of the official catalogue (or of another source): a tap imports and plays it, with one
/// command; while the server imports it the row is busy.
fn source_row(page: &mut Built, index: usize, item: &SourceItem) {
    let row = Row::Track {
        key: format!("source:{index}:{}", item.id),
        number: None,
        art: Some(Art::Cover { url: item.cover_url.clone() }),
        title: item.title.clone(),
        subtitle: source_detail(item),
        duration: item.duration_ms.map(format::clock).unwrap_or_default(),
        state: RowState::Idle,
        more: false,
        download: DownloadMark::None,
    };
    let command = ExternalCmd::PlaySource { source: item.source, id: item.id.clone(), video: false };
    page.push(
        row,
        Mark::Import(Importing::Source(item.source, item.id.clone())),
        Target::Send(Command::External(command)),
    );
}

/// «Autore · CC BY · 2019 · Lossless».
fn archive_row(page: &mut Built, index: usize, item: &DiscoverItem) {
    let mut detail: Vec<&str> = Vec::new();
    if let Some(creator) = &item.creator {
        detail.push(creator);
    }
    detail.push(format::licence_label(&item.licence));
    if let Some(year) = &item.year {
        detail.push(year);
    }
    if item.lossless {
        detail.push("Lossless");
    }
    let row = Row::Track {
        key: format!("archive:{index}:{}", item.identifier),
        number: None,
        art: Some(Art::Cover { url: item.cover_url.clone() }),
        title: item.title.clone(),
        subtitle: detail.join(" · "),
        duration: String::new(),
        state: RowState::Idle,
        more: false,
        download: DownloadMark::None,
    };
    let command = ExternalCmd::PlayArchive { identifier: item.identifier.clone() };
    page.push(
        row,
        Mark::Import(Importing::Archive(item.identifier.clone())),
        Target::Send(Command::External(command)),
    );
}
