//! «Mix per te» (`Page::Mixes`, Balanced intensity): editorial grid of all personalized
//! `PersonalMix` collections (Daily Mix 1-3, Scoperta, Energia, Notturno, I Tuoi Classici,
//! Artist Mixes) with 2x2 cover mosaics & kind badges, plus a full detail view (`show_mix(ix)`)
//! with tracklist, Play, Shuffle, «Scarica tutto» (with CancelBatch / RemoveTracks),
//! «Salva come Playlist», and «Rigenera».

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ListState,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, list,
};
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::mixes::PersonalMix;
use psytify_core::snapshot::{DownloadsView, PlaybackView};
use psytify_design::identity::space::{S4, S5, S6};
use psytify_design::identity::typography::BODY;
use psytify_design::sprite;
use uuid::Uuid;

use super::page_frame::PageFrame;
use super::page_list::{new_list, remeasure_header, set_rows, to_top};
use super::track_list::{
    HeaderDownloadAction, RowText, batch_label, download_all_label, download_command, download_state,
    now_playing, plays, with_links,
};
use super::track_menu::TrackMenu;
use super::{Page, PageEvent};
use crate::components::button::Button;
use crate::components::frame::{Frame, TileGrid};
use crate::components::indicators::PlayState;
use crate::components::overlay::EmptyState;
use crate::components::page_header::{HeaderArt, PageHeader, hero_button, mosaic_urls};
use crate::components::playing_spot::PlayingSpot;
use crate::components::section::{PageTitle, note_at};
use crate::components::tile::{AlbumTile, TILE_PAD};
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::notices::Notice;
use crate::theme::{IdText, dp, md};

/// Minimum inner width (dp) to show the album column in the Mix detail tracklist.
const ALBUM_COLUMN_MIN: f32 = 640.0;

/// Resolves up to 4 distinct cover URLs for a mix's 2x2 mosaic. Pure.
pub fn mix_mosaic(mix: &PersonalMix) -> Vec<SharedString> {
    if !mix.covers.is_empty() {
        mix.covers.iter().take(4).cloned().map(SharedString::from).collect()
    } else {
        mosaic_urls(mix.tracks.iter().map(|t| t.cover_url.as_deref()))
    }
}

/// Formats the metadata line for the Mix detail header (`"20 brani · 1 h 12 min"`). Pure.
pub fn mix_meta(mix: &PersonalMix) -> SharedString {
    let total_ms: u64 = mix.tracks.iter().map(|t| t.duration_ms).sum();
    format!("{} · {}", format::tracks(mix.tracks.len()), format::total(total_ms)).into()
}

/// Formats the summary metadata line for the grid header (`"8 mix personalizzati"`). Pure.
pub fn mixes_summary(count: usize) -> SharedString {
    if count == 1 { "1 mix personalizzato".into() } else { format!("{count} mix personalizzati").into() }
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
    mosaics: Vec<Vec<SharedString>>,
    detail_texts: Vec<RowText>,
    detail_meta: SharedString,
    detail_download_label: Option<&'static str>,
    list: ListState,
    frame: PageFrame,
    spot: PlayingSpot,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for MixesPage {}

impl MixesPage {
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let mixes = Arc::clone(&snapshot.mixes);
        let mosaics = mixes.iter().map(mix_mosaic).collect();
        let mut page = Self {
            now: now_playing(&snapshot.playback),
            batch: batch_label(&snapshot.downloads),
            playback: Arc::clone(&snapshot.playback),
            downloads: Arc::clone(&snapshot.downloads),
            liked: core.read(cx).liked(),
            mixes,
            selected: None,
            selected_id: None,
            mosaics,
            detail_texts: Vec::new(),
            detail_meta: SharedString::default(),
            detail_download_label: None,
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
        let Some(mix) = self.mixes.get(ix) else {
            return;
        };
        self.selected = Some(ix);
        self.selected_id = Some(mix.id.clone());
        self.rebuild_detail();
        to_top(&self.list);
        cx.notify();
    }

    /// Returns from the Mix detail view to the editorial Mix grid.
    pub fn show_grid(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_some() {
            self.selected = None;
            self.selected_id = None;
            self.rebuild_detail();
            cx.notify();
        }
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
            self.mosaics = self.mixes.iter().map(mix_mosaic).collect();
            self.selected = resolve_selection(&self.mixes, self.selected_id.as_deref(), self.selected);
            self.selected_id = self.selected.and_then(|ix| self.mixes.get(ix)).map(|m| m.id.clone());
            self.rebuild_detail();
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
        let note_offset = usize::from(!mix.description.is_empty());
        set_rows(&self.list, note_offset + mix.tracks.len());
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

    fn render_grid(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let margin = self.frame.margin();
        let grid = self.frame.frame.grid;
        let columns = grid.columns.max(1);

        let title = PageTitle::screen("Mix per te")
            .plain()
            .margin(margin)
            .meta(mixes_summary(self.mixes.len()))
            .detail("Daily Mix, scoperte, energia, atmosfere notturne, classici e selezioni dedicate ai tuoi artisti.")
            .action(
                Button::new("mixes-regen-all", "Rigenera")
                    .secondary()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.regenerate(cx);
                    })),
            );

        if self.mixes.is_empty() {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .child(self.frame.wrap(title.into_any_element(), 0, window))
                .child(
                    div().flex_1().flex().justify_center().pt(dp(64.0 + S5)).child(
                        EmptyState::crate_(
                            "Nessun mix disponibile",
                            "Ascolta qualche brano o salva i tuoi artisti preferiti per generare i tuoi mix.",
                        )
                        .action(
                            Button::new("mixes-empty-home", "Vai alla Home").primary().on_click(cx.listener(
                                |_, _: &ClickEvent, _, cx| {
                                    cx.emit(PageEvent::Open(Page::Home));
                                },
                            )),
                        ),
                    ),
                )
                .into_any_element();
        }

        let mut rows = Vec::new();
        for start in (0..self.mixes.len()).step_by(columns) {
            let end = (start + columns).min(self.mixes.len());
            let mut tiles: Vec<AnyElement> = Vec::with_capacity(columns);
            for ix in start..end {
                let mix = &self.mixes[ix];
                let mosaic = self.mosaics.get(ix).cloned().unwrap_or_default();
                let tracks = Arc::clone(&mix.tracks);
                let tile = AlbumTile::new(("mix-card", ix), mix.title.clone(), mix.subtitle.clone())
                    .side(grid.tile)
                    .mosaic(mosaic)
                    .badge(mix.kind.badge())
                    .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.core
                            .read(cx)
                            .playback(PlaybackCmd::Play { tracks: Arc::clone(&tracks), start: 0 });
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_mix(ix, cx);
                    }));
                tiles.push(tile.into_any_element());
            }
            while tiles.len() < columns {
                tiles.push(div().w(dp(grid.tile + 2.0 * TILE_PAD)).flex_none().into_any_element());
            }
            let row_el = TileGrid::row((margin - TILE_PAD).max(0.0), tiles);
            rows.push(self.frame.wrap(row_el.into_any_element(), 1 + rows.len(), window));
        }

        div()
            .id("mixes-grid-scroll")
            .size_full()
            .overflow_y_scroll()
            .pb(dp(S6))
            .flex()
            .flex_col()
            .gap(dp(S4))
            .child(self.frame.wrap(title.into_any_element(), 0, window))
            .children(rows)
            .into_any_element()
    }

    fn detail_header(&self, mix: &PersonalMix, cx: &mut Context<Self>) -> AnyElement {
        let ix = self.selected.unwrap_or(0);
        let mosaic = self.mosaics.get(ix).cloned().unwrap_or_default();
        let mut header = PageHeader::new(HeaderArt::Mosaic(mosaic), mix.kind.badge(), mix.title.clone())
            .margin(self.frame.margin())
            .hero()
            .room(self.frame.frame.inner)
            .meta(self.detail_meta.clone());

        if !mix.tracks.is_empty() {
            header = header
                .play(
                    "mix-detail-play",
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        if let Some(mix) = this.selected_mix() {
                            this.core
                                .read(cx)
                                .playback(PlaybackCmd::Play { tracks: Arc::clone(&mix.tracks), start: 0 });
                        }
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
            if let Some(dl) = HeaderDownloadAction::new(
                "mix-detail-dl",
                self.core.clone(),
                Arc::clone(&mix.tracks),
                &self.downloads,
                self.batch.clone(),
                self.detail_download_label,
            ) {
                header = header.action(dl);
            }
            header = header.action(
                Button::new("mix-save-playlist", "Salva come Playlist")
                    .secondary()
                    .icon(sprite::ICON_PLUS)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.save_selected_as_playlist(cx);
                    })),
            );
        }

        header = header.action(Button::new("mix-detail-regen", "Rigenera").ghost().on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                this.regenerate(cx);
            },
        )));

        let back_row = div().w_full().px(dp(self.frame.margin())).pt(dp(S4)).flex().items_center().child(
            Button::new("mix-back-grid", "Tutti i mix").ghost().icon(sprite::ICON_CHEVRON_LEFT).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.show_grid(cx);
                }),
            ),
        );

        div().w_full().flex().flex_col().child(back_row).child(header).into_any_element()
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
        let has_desc = !mix.description.is_empty();
        if has_desc && row_ix == 0 {
            return Some(
                note_at(
                    div()
                        .id_type(BODY)
                        .text_color(md::c(md::scheme().on_surface_variant))
                        .child(mix.description.clone()),
                    self.frame.margin(),
                )
                .into_any_element(),
            );
        }
        let pos = row_ix.saturating_sub(usize::from(has_desc));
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
        Some(self.frame.row(row))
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
            .bg(md::window())
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame));

        if self.selected.is_some() {
            let list_el = list(
                self.list.clone(),
                cx.processor(|this: &mut Self, ix: usize, window, cx| this.detail_item(ix, window, cx)),
            )
            .size_full();
            page.child(div().flex_1().min_h_0().child(list_el))
        } else {
            page.child(div().flex_1().min_h_0().child(self.render_grid(window, cx)))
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
    fn mix_mosaic_prefers_explicit_covers_and_falls_back_to_tracks() {
        let with_covers = sample_mix("daily-1", MixKind::Daily, vec!["a", "b", "c", "d", "e"]);
        assert_eq!(mix_mosaic(&with_covers).len(), 4);

        let without_covers = sample_mix("energy", MixKind::Energy, vec![]);
        assert_eq!(
            mix_mosaic(&without_covers),
            vec![
                SharedString::from("https://example.com/1.jpg"),
                SharedString::from("https://example.com/2.jpg"),
            ]
        );
    }

    #[test]
    fn mix_meta_and_summary_format_correctly() {
        let mix = sample_mix("night", MixKind::Night, vec![]);
        assert_eq!(mix_meta(&mix).as_ref(), "2 brani · 5 min");
        assert_eq!(mixes_summary(1).as_ref(), "1 mix personalizzato");
        assert_eq!(mixes_summary(6).as_ref(), "6 mix personalizzati");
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
