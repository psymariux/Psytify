//! The queue panel (320 dp on the right): header with count and duration, then the entries
//! in listening order. A list of the official catalogue comes in a few songs ahead of the one that plays: the header says
//! how many are still to come. The playing track has the equaliser in place of its number (lime only while it
//! plays, `STONE` when paused, the loader while loading); a click on an entry plays it, «Rimuovi» removes
//! it. The list is a `uniform_list`: only the visible rows are built, and the texts of each entry
//! are rebuilt once when the queue changes, not at every draw.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    ClickEvent, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, ScrollStrategy,
    SharedString, Styled, Subscription, UniformListScrollHandle, Window, div, uniform_list,
};
use psytify_core::command::PlaybackCmd;
use psytify_core::player::{PlaybackState, Queue};
use psytify_design::tokens::color::{TEXT_PRIMARY, TEXT_TERTIARY};
use psytify_design::tokens::motion::MOTION_BASE;
use psytify_design::tokens::space::{SPACE_3, SPACE_4, SPACE_5};
use psytify_design::tokens::type_::{TYPE_HEADING, TYPE_META};
use uuid::Uuid;

use super::track_menu::TrackMenu;
use crate::components::button::Button;
use crate::components::indicators::PlayState;
use crate::components::overlay::EmptyState;
use crate::components::playing_spot::PlayingSpot;
use crate::components::queue_row::{QueueRow, QueueRowData};
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::motion;
use crate::theme::{Ap, TypeStyle, col, dp};

/// A row added to the queue slides in from the right by this many AP while it fades in (`MOTION_BASE`).
const ADD_SLIDE_AP: u32 = 4;
/// At most this many stagger steps between rows added together (an album added to the queue).
const ADD_STAGGER_STEPS: u32 = 3;

/// The positions (in listening order) of the tracks that are in `new` and not in `old`, when the queue was
/// added to: an empty old queue or one with nothing in common is a replacement (a new play), which does not
/// animate, and neither does a reorder (nothing new). Pure.
pub fn added_positions(old: &[Uuid], new: &[Uuid]) -> Vec<usize> {
    let before: HashSet<&Uuid> = old.iter().collect();
    if before.is_empty() || !new.iter().any(|id| before.contains(id)) {
        return Vec::new();
    }
    new.iter().enumerate().filter(|(_, id)| !before.contains(id)).map(|(position, _)| position).collect()
}

/// The line under the title: how many songs, how long, and how many more are to come. Pure.
fn summary(tracks: usize, time: &str, coming: usize) -> String {
    let line = format!("{} · {time}", format::tracks(tracks));
    match coming {
        0 => line,
        1 => format!("{line} · un altro in arrivo"),
        n => format!("{line} · altri {n} in arrivo"),
    }
}

/// Rows just added: when, and which (in listening order).
struct Added {
    start: Instant,
    positions: Vec<usize>,
}

/// What the queue panel asks of `Shell`.
pub enum QueueEvent {
    Menu(Box<TrackMenu>),
}

impl EventEmitter<QueueEvent> for QueuePanel {}

pub struct QueuePanel {
    core: Entity<CoreModel>,
    queue: Arc<Queue>,
    /// Position of the playing track in listening order, and how to show it.
    current: Option<(usize, PlayState)>,
    /// The text «N brani · duration» and the texts of each entry, rebuilt only when the queue changes.
    summary: SharedString,
    /// Songs of the list one is listening to that are not in the queue yet.
    coming: usize,
    rows: Vec<QueueRowData>,
    scroll: UniformListScrollHandle,
    /// The rows added to the queue and still sliding in.
    added: Option<Added>,
    /// The tracks' ids in listening order, to tell what an update added.
    ids: Vec<Uuid>,
    /// The last track the list was brought to: it scrolls only when the track changes.
    scrolled_to: Option<usize>,
    /// The equaliser spot of the playing track: `Shell` paints it (BACKLOG 23).
    spot: PlayingSpot,
    _changes: Subscription,
}

impl QueuePanel {
    /// This view's equaliser spot, for `Shell`'s layer.
    pub fn spot(&self) -> PlayingSpot {
        self.spot.clone()
    }

    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes = cx.subscribe(&core, |this, core, changed: &Changed, cx| {
            if changed.playback || changed.external {
                this.refresh(&core, cx);
            }
        });
        let mut panel = Self {
            queue: Arc::default(),
            current: None,
            summary: SharedString::default(),
            coming: 0,
            rows: Vec::new(),
            added: None,
            ids: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            scrolled_to: None,
            core: core.clone(),
            spot: PlayingSpot::new(),
            _changes: changes,
        };
        panel.refresh(&core, cx);
        panel
    }

    /// Reads the playback domain again: new queue, new playing track or new state.
    fn refresh(&mut self, core: &Entity<CoreModel>, cx: &mut Context<Self>) {
        let snapshot = core.read(cx).snapshot();
        let view = &snapshot.playback;
        let mut dirty = false;
        if !Arc::ptr_eq(&view.queue, &self.queue) {
            self.queue = Arc::clone(&view.queue);
            let ids: Vec<Uuid> = self.queue.entries().map(|(_, track)| track.id).collect();
            let positions = added_positions(&self.ids, &ids);
            self.added = (!positions.is_empty() && !motion::reduced(cx))
                .then(|| Added { start: Instant::now(), positions });
            self.ids = ids;
            self.rows = self
                .queue
                .entries()
                .map(|(position, track)| QueueRowData {
                    index: u32::try_from(position + 1).unwrap_or(u32::MAX),
                    title: track.title.clone().into(),
                    artist: track.artist.name.clone().into(),
                    duration: format::clock_ms(track.duration_ms).into(),
                    cover_url: track.cover_url.clone().map(SharedString::from),
                })
                .collect();
            dirty = true;
        }
        let coming = snapshot.external.queued();
        if dirty || coming != self.coming {
            self.coming = coming;
            let time = format::clock_ms(self.queue.total_duration_ms());
            self.summary = summary(self.queue.len(), &time, coming).into();
            dirty = true;
        }
        let state = match view.state {
            PlaybackState::Playing => Some(PlayState::Playing),
            PlaybackState::Paused => Some(PlayState::Paused),
            PlaybackState::Loading { .. } => Some(PlayState::Buffering),
            PlaybackState::Stopped | PlaybackState::Error(_) => None,
        };
        let current = self.queue.position().zip(state);
        if current != self.current {
            self.current = current;
            dirty = true;
        }
        let position = self.queue.position();
        if position != self.scrolled_to {
            if let Some(position) = position {
                self.scroll.scroll_to_item(position, ScrollStrategy::Nearest);
            }
            self.scrolled_to = position;
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    fn play_at(&self, position: usize, cx: &gpui::App) {
        self.core.read(cx).playback(PlaybackCmd::PlayAt(position));
    }

    fn remove(&self, position: usize, cx: &gpui::App) {
        self.core.read(cx).playback(PlaybackCmd::Remove(position));
    }

    fn menu(&self, position: usize, event: &ClickEvent, cx: &mut Context<Self>) {
        if let Some((_, track)) = self.queue.entries().find(|&(pos, _)| pos == position) {
            cx.emit(QueueEvent::Menu(Box::new(TrackMenu {
                track: track.clone(),
                at: event.position(),
                from_playlist: None,
            })));
        }
    }
}

impl Render for QueuePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The spot is marked again in this frame's paint, if the playing row is visible.
        self.spot.clear();
        let now = Instant::now();
        if self
            .added
            .as_ref()
            .is_some_and(|added| !motion::land_running(added.start, now, MOTION_BASE, ADD_STAGGER_STEPS))
        {
            self.added = None;
        }
        motion::keep_running(window, self.added.is_some());
        let len = self.queue.len();
        let clear = {
            let core = self.core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                core.read(cx).playback(PlaybackCmd::Clear)
            }
        };
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(dp(SPACE_3))
            .px(dp(SPACE_5))
            .py(dp(SPACE_4))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().type_role(TYPE_HEADING).text_color(col(TEXT_PRIMARY)).child("Coda"))
                    .child(
                        div().type_role(TYPE_META).text_color(col(TEXT_TERTIARY)).child(self.summary.clone()),
                    ),
            )
            .child(Button::new("queue-clear", "Svuota").ghost().disabled(len == 0).on_click(clear));

        let body: gpui::AnyElement = if len == 0 {
            div()
                .flex_1()
                .flex()
                .justify_center()
                .pt(dp(48.0))
                .child(EmptyState::nothing_yet(
                    "La coda è vuota",
                    "Cerca un brano e premi invio per ascoltarlo.",
                ))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .child(
                    uniform_list(
                        "queue-list",
                        len,
                        cx.processor(|this: &mut Self, range: std::ops::Range<usize>, window, cx| {
                            let ap = Ap::of(window);
                            let now = Instant::now();
                            range
                                .filter_map(|position| {
                                    let data = this.rows.get(position)?.clone();
                                    let mut row = QueueRow::new(("queue-row", position), data)
                                        .on_play(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                            this.play_at(position, cx)
                                        }))
                                        .on_remove(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                            this.remove(position, cx)
                                        }))
                                        .on_menu(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                            this.menu(position, event, cx)
                                        }));
                                    if let Some((current, state)) = this.current
                                        && current == position
                                    {
                                        row = row.current_at(state, &this.spot);
                                    }
                                    // A row just added slides in (the others are untouched).
                                    let order = this.added.as_ref().and_then(|added| {
                                        let ix = added.positions.iter().position(|&p| p == position)?;
                                        Some((added.start, ix))
                                    });
                                    let row = match order {
                                        Some((start, ix)) => {
                                            let (off, opacity) = motion::land(
                                                start,
                                                ix,
                                                now,
                                                MOTION_BASE,
                                                ADD_SLIDE_AP,
                                                ADD_STAGGER_STEPS,
                                            );
                                            div()
                                                .relative()
                                                .left(ap.n(off))
                                                .opacity(opacity)
                                                .child(row)
                                                .into_any_element()
                                        }
                                        None => row.into_any_element(),
                                    };
                                    // A little air between the rows, so the rounded covers do not touch.
                                    Some(
                                        div()
                                            .h(dp(crate::md::ROW_H + ROW_AIR))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .child(row)
                                            .into_any_element(),
                                    )
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&self.scroll)
                    .size_full(),
                )
                .into_any_element()
        };

        // No rule under the head (D-017): space separates it from the list.
        div().size_full().flex().flex_col().child(header.pb(dp(SPACE_5))).child(body)
    }
}

/// The air between two queue rows (dp).
const ROW_AIR: f32 = 4.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<Uuid> {
        (0..n).map(|i| Uuid::from_u128(i as u128 + 1)).collect()
    }

    #[test]
    fn the_header_says_how_many_are_still_to_come() {
        assert_eq!(summary(5, "18:20", 0), "5 brani · 18:20");
        assert_eq!(summary(1, "3:20", 1), "1 brano · 3:20 · un altro in arrivo");
        assert_eq!(summary(5, "18:20", 24), "5 brani · 18:20 · altri 24 in arrivo");
    }

    #[test]
    fn only_tracks_added_to_a_queue_that_stays_are_new_rows() {
        let old = ids(3);
        // Two tracks added at the end, one played next in the middle.
        let mut grown = old.clone();
        grown.insert(1, Uuid::from_u128(100));
        grown.push(Uuid::from_u128(101));
        assert_eq!(added_positions(&old, &grown), vec![1, 4]);
        // Shuffled or shortened: nothing new.
        assert!(added_positions(&old, &[old[2], old[0], old[1]]).is_empty());
        assert!(added_positions(&old, &old[..2]).is_empty());
        // The first fill and a whole new play are replacements, not additions.
        assert!(added_positions(&[], &old).is_empty());
        assert!(added_positions(&old, &ids(8)[5..]).is_empty());
    }
}
