//! A personal mix's page (`Page::Mix(ix)`, Balanced intensity), opened from a card of the Home's *Creati per
//! te* shelf (D-037): the cover head every collection has (D-055) with the mix's lead picture, its description,
//! «Creato per <nome> · 20 brani · 1 h 21 min», then the action row (Play, Shuffle, «Scarica tutto» with
//! CancelBatch / RemoveTracks, «Salva come Playlist», «Rigenera») and the tracklist. There is no page of all the
//! mixes: the Home is where they live, and Back returns to it.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, IntoElement, ListState, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, list,
};
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::mixes::PersonalMix;
use psytify_core::snapshot::{DownloadsView, PlaybackView};
use psytify_design::identity::space::S5;
use psytify_design::identity::world::WORLDS;
use psytify_design::sprite;
use uuid::Uuid;

use super::page_frame::PageFrame;
use super::page_list::{new_list, remeasure_header, set_rows, to_top};
use super::track_list::{
    HeaderDownloadAction, RowText, batch_label, download_all_label, download_command, download_state,
    now_playing, on_air, plays, with_links,
};
use super::track_menu::TrackMenu;
use super::{Page, PageEvent};
use crate::components::button::Button;
use crate::components::collage::usable_covers;
use crate::components::frame::Frame;
use crate::components::indicators::PlayState;
use crate::components::overlay::EmptyState;
use crate::components::page_header::{HeaderArt, PageHeader, head_button, hero_button};
use crate::components::playing_spot::PlayingSpot;
use crate::components::section::PageTitle;
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::lacquer::Place;
use crate::notices::Notice;
use crate::theme::dp;

/// Minimum inner width (dp) to show the album column in the Mix detail tracklist.
const ALBUM_COLUMN_MIN: f32 = 640.0;

/// The pictures of a mix, best first: its `covers` (the lead artist's portrait when the library knows one, then
/// the tracks' covers, without repeats), else the tracks' own covers without repeats; at most four. Blank
/// addresses are no picture. Pure.
pub fn mix_covers(mix: &PersonalMix) -> Vec<SharedString> {
    let own: Vec<SharedString> = mix.covers.iter().map(|url| SharedString::from(url.clone())).collect();
    let mut found = usable_covers(&own);
    if found.is_empty() {
        for url in mix.tracks.iter().filter_map(|track| track.cover_url.as_deref()) {
            if !url.trim().is_empty() && !found.iter().any(|known| known.as_ref() == url) {
                found.push(SharedString::from(url.to_owned()));
            }
        }
    }
    found.truncate(4);
    found
}

/// How many sleeves in a row never share a world.
const APART: usize = 5;

/// The worlds of a row of sleeves printed in one colour each: the one each asks for, or the nearest round the wheel
/// that none of those before it has. None is in `table`, the world they lie on. Pure.
fn side_by_side(asked: &[Option<usize>], table: usize) -> Vec<usize> {
    let mut given: Vec<usize> = Vec::with_capacity(asked.len());
    for (ix, asked) in asked.iter().enumerate() {
        // Until its picture is here a sleeve takes the next one.
        let first = asked.unwrap_or(ix) % WORLDS.len();
        let near = &given[given.len().saturating_sub(APART)..];
        let free = |world: &usize| *world != table && !near.contains(world);
        given.push(round_the_wheel(first).find(free).unwrap_or(first));
    }
    given
}

/// Every world from `first` on, the nearest round the wheel before the farther ones. Pure.
pub fn round_the_wheel(first: usize) -> impl Iterator<Item = usize> {
    let all = WORLDS.len();
    (0..all).map(move |step| {
        let away = step.div_ceil(2);
        if step % 2 == 1 { (first + away) % all } else { (first + all - away) % all }
    })
}

/// The world of every mix: its sleeve on the Home is printed in it, and its page is in it.
pub fn mix_worlds(mixes: &[PersonalMix], cx: &mut gpui::App) -> Vec<usize> {
    let asked: Vec<Option<usize>> = mixes
        .iter()
        .map(|mix| mix_covers(mix).first().and_then(|url| crate::covers::Covers::world(url, cx)))
        .collect();
    side_by_side(&asked, crate::world::house_ix())
}

/// «Creato per Luca» for a signed-in listener, «Creato per te» otherwise. Pure.
pub fn made_for(name: Option<&str>) -> String {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => format!("Creato per {name}"),
        None => "Creato per te".to_owned(),
    }
}

/// Formats the metadata line for the Mix detail header (`"20 brani · 1 h 12 min"`). Pure.
pub fn mix_meta(mix: &PersonalMix) -> SharedString {
    let total_ms: u64 = mix.tracks.iter().map(|t| t.duration_ms).sum();
    format!("{} · {}", format::tracks(mix.tracks.len()), format::total(total_ms)).into()
}

/// Resolves the selected index after `mixes` changes, preserving the selected mix ID if present. Pure.
pub fn resolve_selection(
    mixes: &[PersonalMix],
    selected_id: Option<&str>,
    selected: Option<usize>,
) -> Option<usize> {
    if mixes.is_empty() {
        return None;
    }
    if let Some(id) = selected_id
        && let Some(ix) = mixes.iter().position(|m| m.id == id)
    {
        return Some(ix);
    }
    selected.filter(|&ix| ix < mixes.len())
}

pub struct MixesPage {
    core: Entity<CoreModel>,
    mixes: Arc<[PersonalMix]>,
    playback: Arc<PlaybackView>,
    downloads: Arc<DownloadsView>,
    liked: Arc<HashSet<Uuid>>,
    now: Option<(Uuid, PlayState)>,
    batch: Option<SharedString>,
    selected: Option<usize>,
    selected_id: Option<String>,
    /// The mix a launch or a link asked for before the mixes were there.
    wanted: Option<usize>,
    detail_texts: Vec<RowText>,
    detail_meta: SharedString,
    detail_download_label: Option<&'static str>,
    /// Who the mixes are made for (the signed-in profile's name).
    listener: Option<SharedString>,
    list: ListState,
    frame: PageFrame,
    spot: PlayingSpot,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for MixesPage {}

impl MixesPage {
    /// The mixes, and which one is on the page.
    pub fn on_page(&self) -> (Arc<[PersonalMix]>, Option<usize>) {
        (Arc::clone(&self.mixes), self.selected)
    }

    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let mixes = Arc::clone(&snapshot.mixes);
        let mut page = Self {
            now: now_playing(&snapshot.playback),
            batch: batch_label(&snapshot.downloads),
            playback: Arc::clone(&snapshot.playback),
            downloads: Arc::clone(&snapshot.downloads),
            liked: core.read(cx).liked(),
            mixes,
            selected: None,
            selected_id: None,
            wanted: None,
            detail_texts: Vec::new(),
            detail_meta: SharedString::default(),
            detail_download_label: None,
            listener: snapshot.social.account.profile().map(|profile| profile.display_name.clone().into()),
            list: new_list(0),
            frame: PageFrame::default(),
            spot: PlayingSpot::new(),
            core,
            _changes: changes,
        };
        page.rebuild_detail();
        page
    }

    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        cx.notify();
    }

    /// Opens the detail view for mix index `ix` (if valid).
    pub fn show_mix(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.wanted = Some(ix);
        let Some(mix) = self.mixes.get(ix) else {
            self.selected = None;
            self.selected_id = None;
            self.rebuild_detail();
            cx.notify();
            return;
        };
        self.selected = Some(ix);
        self.selected_id = Some(mix.id.clone());
        self.rebuild_detail();
        to_top(&self.list);
        cx.notify();
    }

    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame != self.frame.frame {
            self.frame.frame = frame;
            cx.notify();
        }
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let mut dirty = false;

        if !Arc::ptr_eq(&snapshot.mixes, &self.mixes) {
            self.mixes = Arc::clone(&snapshot.mixes);
            self.selected = resolve_selection(&self.mixes, self.selected_id.as_deref(), self.selected)
                .or_else(|| self.wanted.filter(|&ix| ix < self.mixes.len()));
            self.selected_id = self.selected.and_then(|ix| self.mixes.get(ix)).map(|m| m.id.clone());
            self.rebuild_detail();
            dirty = true;
        }
        let listener =
            snapshot.social.account.profile().map(|profile| SharedString::from(profile.display_name.clone()));
        if listener != self.listener {
            self.listener = listener;
            dirty = true;
        }
        if changed.downloads && !Arc::ptr_eq(&snapshot.downloads, &self.downloads) {
            self.downloads = Arc::clone(&snapshot.downloads);
            self.batch = batch_label(&self.downloads);
            if self.selected.is_some() {
                remeasure_header(&self.list);
            }
            dirty = true;
        }
        if changed.playback && !Arc::ptr_eq(&snapshot.playback, &self.playback) {
            self.playback = Arc::clone(&snapshot.playback);
            let now = now_playing(&self.playback);
            if now != self.now {
                self.now = now;
                dirty = true;
            }
        }
        if changed.library {
            let liked = core.read(cx).liked();
            if !Arc::ptr_eq(&liked, &self.liked) {
                self.liked = liked;
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    fn selected_mix(&self) -> Option<&PersonalMix> {
        self.selected.and_then(|ix| self.mixes.get(ix))
    }

    fn rebuild_detail(&mut self) {
        let Some(mix) = self.selected.and_then(|ix| self.mixes.get(ix)) else {
            self.detail_texts.clear();
            self.detail_meta = SharedString::default();
            self.detail_download_label = None;
            set_rows(&self.list, 0);
            return;
        };
        self.detail_texts = mix.tracks.iter().map(RowText::of).collect();
        self.detail_meta = mix_meta(mix);
        self.detail_download_label = download_all_label(&mix.tracks);
        set_rows(&self.list, mix.tracks.len());
        remeasure_header(&self.list);
    }

    fn play_mix_at(&self, start: usize, cx: &App) {
        let Some(mix) = self.selected_mix() else {
            return;
        };
        let Some(track) = mix.tracks.get(start) else {
            return;
        };
        if let Some((id, _)) = self.now
            && id == track.id
        {
            self.core.read(cx).playback(PlaybackCmd::Toggle);
        } else {
            self.core.read(cx).playback(PlaybackCmd::Play { tracks: Arc::clone(&mix.tracks), start });
        }
    }

    fn save_selected_as_playlist(&self, cx: &mut Context<Self>) {
        let Some(mix) = self.selected_mix() else {
            return;
        };
        if mix.tracks.is_empty() {
            cx.emit(PageEvent::Notice(Notice::error("Questo mix non contiene brani.")));
            return;
        }
        let name = mix.title.clone();
        self.core.read(cx).library(LibraryCmd::CreatePlaylist {
            id: Uuid::new_v4(),
            name: name.clone(),
            tracks: mix.tracks.to_vec(),
            pending: Vec::new(),
        });
        cx.emit(PageEvent::Notice(Notice::info(format!("Mix salvato come playlist «{name}»."))));
    }

    fn regenerate(&self, cx: &mut Context<Self>) {
        self.core.read(cx).library(LibraryCmd::RegenerateMixes);
        cx.emit(PageEvent::Notice(Notice::info("Mix personalizzati rigenerati.")));
    }

    /// The page of a mix that is not there (the mixes regenerated or not built yet).
    fn missing(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let title = PageTitle::screen("Mix").margin(self.frame.margin());
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.frame.wrap(title.into_any_element(), 0, window))
            .child(
                div().flex_1().flex().justify_center().pt(dp(64.0 + S5)).child(
                    EmptyState::lost(
                        "Questo mix non c'è più",
                        "I mix si aggiornano con i tuoi ascolti: ritrova quelli di oggi nella Home.",
                    )
                    .action(
                        Button::new("mix-missing-home", "Vai alla Home").primary().on_click(
                            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Home))),
                        ),
                    ),
                ),
            )
            .into_any_element()
    }

    fn detail_header(&self, mix: &PersonalMix, cx: &mut Context<Self>) -> AnyElement {
        let made = made_for(self.listener.as_deref());
        let mut header = PageHeader::new(
            HeaderArt::Mosaic(mix_covers(mix)),
            format!("Mix personale · {}", mix.kind.badge()),
            mix.title.clone(),
        )
        .room(self.frame.frame.inner)
        .margin(self.frame.margin())
        .caption(mix.description.clone())
        .meta(format!("{made} · {}", self.detail_meta));
        if !mix.tracks.is_empty() {
            header = header
                .playing(on_air(&mix.tracks, self.now) == Some(PlayState::Playing))
                .play(
                    "mix-detail-play",
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        let Some(mix) = this.selected_mix() else { return };
                        let command = match on_air(&mix.tracks, this.now) {
                            Some(_) => PlaybackCmd::Toggle,
                            None => PlaybackCmd::Play { tracks: Arc::clone(&mix.tracks), start: 0 },
                        };
                        this.core.read(cx).playback(command);
                    }),
                )
                .action(
                    hero_button("mix-detail-shuffle", sprite::ICON_SHUFFLE)
                        .tooltip("Riproduci in ordine casuale", None)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if let Some(mix) = this.selected_mix() {
                                this.core
                                    .read(cx)
                                    .playback(PlaybackCmd::ShufflePlay(Arc::clone(&mix.tracks)));
                            }
                        })),
                );
            if let Some(download) = HeaderDownloadAction::new(
                "mix-detail-dl",
                self.core.clone(),
                Arc::clone(&mix.tracks),
                &self.downloads,
                self.batch.clone(),
                self.detail_download_label,
            ) {
                header = header.action(download);
            }
            header = header.action(
                hero_button("mix-save-playlist", sprite::ICON_PLUS)
                    .tooltip("Salva come playlist", None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_selected_as_playlist(cx))),
            );
        }
        header
            .action(
                head_button("mix-detail-regen", "Rigenera")
                    .icon(crate::md::icons::ICON_RESTART)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.regenerate(cx))),
            )
            .into_any_element()
    }

    fn detail_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(mix) = self.selected.and_then(|s| self.mixes.get(s)).cloned() else {
            return div().into_any_element();
        };
        let element = match ix.checked_sub(1) {
            None => self.detail_header(&mix, cx),
            Some(row_ix) => self.detail_row(&mix, row_ix, cx).unwrap_or_else(|| div().into_any_element()),
        };
        let element = self.frame.wrap(element, usize::from(ix > 0), window);
        self.frame.fade(element, ix)
    }

    fn detail_row(&self, mix: &PersonalMix, row_ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pos = row_ix;
        let track = mix.tracks.get(pos)?;
        let text = self.detail_texts.get(pos)?;
        let wide = self.frame.frame.inner >= ALBUM_COLUMN_MIN;
        let data = TrackData {
            index: u32::try_from(pos + 1).unwrap_or(u32::MAX),
            title: text.title.clone(),
            artist: text.artist.clone(),
            album: text.album.clone(),
            duration: text.duration.clone(),
            liked: self.liked.contains(&track.id),
            download: download_state(&self.downloads, track),
            available: true,
            cover_url: text.cover_url.clone(),
        };
        let liked_track = track.clone();
        let dl_track = track.clone();
        let menu_track = track.clone();
        let mut row = TrackRow::new(("mix-track-row", pos), data)
            .soft()
            .show_album(wide)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if plays(event) {
                    this.play_mix_at(pos, cx);
                }
            }))
            .on_like(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).library(LibraryCmd::ToggleLike(liked_track.clone()));
            }))
            .on_download(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.core.read(cx).downloads(download_command(&this.downloads, &dl_track));
            }))
            .on_more(cx.listener(move |_, event: &ClickEvent, _, cx| {
                cx.emit(PageEvent::TrackMenu(Box::new(TrackMenu {
                    track: menu_track.clone(),
                    at: event.position(),
                    from_playlist: None,
                })));
            }));
        row = with_links(row, track, cx);
        if let Some((id, state)) = self.now
            && id == track.id
        {
            row = row.playing_at(state, &self.spot);
        }
        Some(self.frame.slice(Place::of(pos, mix.tracks.len()), row))
    }
}

impl Render for MixesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.spot.clear();
        self.frame.begin(window, self.selected.map(|_| &self.list));

        let page = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame));

        if self.selected.is_some() {
            let list_el = list(
                self.list.clone(),
                cx.processor(|this: &mut Self, ix: usize, window, cx| this.detail_item(ix, window, cx)),
            )
            .size_full();
            page.child(div().flex_1().min_h_0().child(list_el))
        } else {
            page.child(div().flex_1().min_h_0().child(self.missing(window, cx)))
        }
    }
}

#[cfg(test)]
mod tests {
    use psytify_core::api::models::fixtures;
    use psytify_core::mixes::MixKind;

    use super::*;

    fn sample_mix(id: &str, kind: MixKind, covers: Vec<&str>) -> PersonalMix {
        let mut t1 = fixtures::track(1);
        t1.duration_ms = 180_000;
        t1.cover_url = Some("https://example.com/1.jpg".to_owned());
        let mut t2 = fixtures::track(2);
        t2.duration_ms = 120_000;
        t2.cover_url = Some("https://example.com/2.jpg".to_owned());
        PersonalMix {
            id: id.to_owned(),
            kind,
            title: format!("Mix {id}"),
            subtitle: "Artista A, Artista B".to_owned(),
            description: "Descrizione".to_owned(),
            tracks: Arc::from(vec![t1, t2]),
            covers: covers.into_iter().map(str::to_owned).collect(),
        }
    }

    #[test]
    fn a_row_of_mixes_is_never_of_one_colour() {
        // Five pictures that all ask for the same world, one unknown, one that asks for the table's.
        let table = 0;
        let given = side_by_side(&[Some(4), Some(4), Some(4), Some(4), Some(4), None, Some(table)], table);
        assert_eq!(given[0], 4, "the first has what it asks for");
        for (ix, world) in given.iter().enumerate() {
            assert_ne!(*world, table);
            assert!(!given[ix.saturating_sub(APART)..ix].contains(world), "{given:?}");
        }
        // Different pictures keep their own.
        assert_eq!(side_by_side(&[Some(3), Some(7), Some(1)], table), [3, 7, 1]);
    }

    #[test]
    fn the_lead_is_the_first_cover_then_the_first_track_cover() {
        let with_covers = sample_mix("daily-1", MixKind::Daily, vec!["portrait", "b"]);
        let found = mix_covers(&with_covers);
        assert_eq!(found.iter().map(AsRef::as_ref).collect::<Vec<&str>>(), ["portrait", "b"]);

        let without_covers = sample_mix("energy", MixKind::Energy, vec![]);
        let found = mix_covers(&without_covers);
        assert_eq!(found[0].as_ref(), "https://example.com/1.jpg");
        assert_eq!(found.len(), 2, "the two different covers of the tracks");

        let mut bare = sample_mix("night", MixKind::Night, vec![" "]);
        bare.tracks = Arc::from(
            bare.tracks
                .iter()
                .cloned()
                .map(|mut t| {
                    t.cover_url = None;
                    t
                })
                .collect::<Vec<_>>(),
        );
        assert!(mix_covers(&bare).is_empty(), "a blank address is no picture: the typographic card");
    }

    #[test]
    fn the_header_says_who_the_mix_is_made_for() {
        assert_eq!(made_for(Some("Luca")), "Creato per Luca");
        assert_eq!(made_for(Some("  ")), "Creato per te");
        assert_eq!(made_for(None), "Creato per te");
    }

    #[test]
    fn mix_meta_formats_the_count_and_the_time() {
        let mix = sample_mix("night", MixKind::Night, vec![]);
        assert_eq!(mix_meta(&mix).as_ref(), "2 brani · 5 min");
    }

    #[test]
    fn resolve_selection_preserves_mix_id_across_regeneration() {
        let mixes = vec![
            sample_mix("daily-1", MixKind::Daily, vec![]),
            sample_mix("energy", MixKind::Energy, vec![]),
            sample_mix("night", MixKind::Night, vec![]),
        ];
        assert_eq!(resolve_selection(&mixes, Some("night"), Some(0)), Some(2));
        assert_eq!(resolve_selection(&mixes, Some("missing"), Some(1)), Some(1));
        assert_eq!(resolve_selection(&mixes, Some("missing"), Some(9)), None);
        assert_eq!(resolve_selection(&[], Some("night"), Some(0)), None);
    }
}
