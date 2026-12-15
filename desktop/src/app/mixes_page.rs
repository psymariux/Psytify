//! A personal mix's page (`Page::Mix(ix)`, Balanced intensity), opened from a card of the Home's *Creati per
//! te* shelf (D-037, header redone in D-042): a header laid on the mix's own colour (the `field` of its lead
//! picture, fading into the page), the mix's artwork large, the kicker, the name in display type, the
//! description, «Creato per <nome> · 20 brani · 1 h 21 min» and who is in it, then the action row (Play,
//! Shuffle, «Scarica tutto» with CancelBatch / RemoveTracks, «Salva come Playlist», «Rigenera») and the
//! tracklist. There is no page of all the mixes: the Home is where they live, and Back returns to it.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FontWeight, IntoElement, ListState,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, list,
};
use psytify_core::command::{LibraryCmd, PlaybackCmd};
use psytify_core::mixes::PersonalMix;
use psytify_core::snapshot::{DownloadsView, PlaybackView};
use psytify_design::identity;
use psytify_design::identity::space::{S1, S2, S3, S5, S6, S7};
use psytify_design::identity::typography::{BODY, METADATA, SECONDARY_BODY};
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
use crate::components::frame::Frame;
use crate::components::indicators::PlayState;
use crate::components::mix_card::{mix_art, usable_covers};
use crate::components::overlay::EmptyState;
use crate::components::page_header::hero_button;
use crate::components::playing_spot::PlayingSpot;
use crate::components::section::PageTitle;
use crate::components::track_row::{TrackData, TrackRow};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::moonlit;
use crate::md::paint::smooth_vertical;
use crate::md::swatches::Swatches;
use crate::notices::Notice;
use crate::theme::{IdText, dp, md, r};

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

/// «Creato per Luca» for a signed-in listener, «Creato per te» otherwise. Pure.
pub fn made_for(name: Option<&str>) -> String {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => format!("Creato per {name}"),
        None => "Creato per te".to_owned(),
    }
}

/// The art's side in the mix page's header.
const ART: f32 = 280.0;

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
    /// The colour of each mix's lead picture (the header's field).
    swatches: Swatches,
    /// Who the mixes are made for (the signed-in profile's name).
    listener: Option<SharedString>,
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
            swatches: Swatches::new(),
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
        self.follow_lead(cx);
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
            self.follow_lead(cx);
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

    /// Asks for the colour of the selected mix's lead picture (once per picture).
    fn follow_lead(&mut self, cx: &mut Context<Self>) {
        let Some(lead) = self.selected_mix().and_then(|mix| mix_covers(mix).into_iter().next()) else {
            return;
        };
        let core = self.core.clone();
        self.swatches.follow(&lead, &core, |this: &mut Self| &mut this.swatches, cx);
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
        let title = PageTitle::screen("Mix").plain().margin(self.frame.margin());
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.frame.wrap(title.into_any_element(), 0, window))
            .child(
                div().flex_1().flex().justify_center().pt(dp(64.0 + S5)).child(
                    EmptyState::crate_(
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
        let scheme = md::scheme();
        let ix = self.selected.unwrap_or(0);
        let covers = mix_covers(mix);
        let swatch = covers.first().and_then(|lead| self.swatches.get(lead));
        let margin = self.frame.margin();
        let inner = self.frame.frame.inner;

        // The text beside the art: kicker in the picture's bright, the name in display type, the description,
        // «Creato per …» with the data, and who is in it.
        let kicker_colour = swatch.map_or(md::c(scheme.primary), |swatch| md::c(swatch.bright));
        let room = (inner - ART - S7).max(300.0);
        let (title_size, title_line) = moonlit::title_step(&mix.title, room, moonlit::OBJECT_STEPS);
        let muted = md::c(scheme.on_surface_variant);
        let mut text = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id_type(METADATA)
                    .text_color(kicker_colour)
                    .truncate()
                    .child(format!("MIX PERSONALE · {}", mix.kind.badge().to_uppercase())),
            )
            .child(
                div()
                    .w_full()
                    .pt(dp(S2))
                    .id_type(identity::typography::DISPLAY)
                    .font_weight(FontWeight::BOLD)
                    .text_size(dp(title_size))
                    .line_height(dp(title_line))
                    .text_color(md::c(scheme.on_surface))
                    .line_clamp(moonlit::TITLE_MAX_LINES)
                    .text_ellipsis()
                    .child(mix.title.clone()),
            );
        if !mix.description.is_empty() {
            text = text.child(
                div()
                    .max_w(dp(560.0))
                    .pt(dp(S3))
                    .id_type(BODY)
                    .text_color(muted)
                    .line_clamp(2)
                    .child(mix.description.clone()),
            );
        }
        text = text
            .child(
                div()
                    .pt(dp(S3))
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap_x(dp(S2))
                    .child(
                        div()
                            .id_type(identity::typography::TRACK_TITLE)
                            .text_color(md::c(scheme.on_surface))
                            .child(made_for(self.listener.as_deref())),
                    )
                    .child(
                        div()
                            .id_type(METADATA)
                            .text_color(muted)
                            .child(SharedString::from(format!("· {}", self.detail_meta.to_uppercase()))),
                    ),
            )
            .child(
                div()
                    .pt(dp(S1))
                    .id_type(SECONDARY_BODY)
                    .text_color(muted)
                    .line_clamp(2)
                    .child(format!("Con {}", mix.subtitle)),
            );

        // The action row: the labelled Play leads, the round actions follow.
        let mut actions = div().pt(dp(S5)).flex().flex_wrap().items_center().gap(dp(S3));
        if !mix.tracks.is_empty() {
            actions = actions
                .child(
                    Button::new("mix-detail-play", "Riproduci")
                        .primary()
                        .icon(sprite::ICON_PLAY)
                        .large()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if let Some(mix) = this.selected_mix() {
                                this.core.read(cx).playback(PlaybackCmd::Play {
                                    tracks: Arc::clone(&mix.tracks),
                                    start: 0,
                                });
                            }
                        })),
                )
                .child(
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
                actions = actions.child(dl);
            }
            actions = actions.child(
                Button::new("mix-save-playlist", "Salva come Playlist")
                    .secondary()
                    .icon(sprite::ICON_PLUS)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.save_selected_as_playlist(cx);
                    })),
            );
        }
        actions = actions.child(Button::new("mix-detail-regen", "Rigenera").ghost().on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                this.regenerate(cx);
            },
        )));

        let art =
            mix_art(ART, ix + 1, mix.kind.badge(), &SharedString::from(mix.title.clone()), &covers, swatch);
        let content = div()
            .relative()
            .w_full()
            .px(dp(margin))
            .pt(dp(S7))
            .pb(dp(S6))
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_x(dp(S7))
                    .gap_y(dp(S5))
                    .child(div().flex_none().rounded(r(identity::shape::HERO)).child(art))
                    .child(div().flex_1().min_w(dp(300.0)).child(text)),
            )
            .child(actions);

        // The colour of the mix lies under the head and fades into the page: a surface for the artwork's own
        // colour (D-015); nothing else of the page takes it.
        let mut header = div().relative().w_full().flex().flex_col();
        if let Some(swatch) = swatch {
            header = header.child(div().absolute().top_0().left_0().size_full().child(smooth_vertical(
                md::c(swatch.field),
                md::window(),
                14,
            )));
        }
        header.child(content).into_any_element()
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
