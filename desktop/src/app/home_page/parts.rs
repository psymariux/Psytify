//! The Home's own pieces, drawn only here: the masthead, the register of releases (the Home's gesture: a
//! printed release ledger, dated in a mono column, ruled by day) and the figures of *Il tuo ascolto*.
//! Pure where they can be: the strings arrive ready, the view only lays them out (D-013, Balanced).

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce,
    SharedString, Styled, Window, div,
};
use psytify_design::identity;
use psytify_design::identity::space::{ROW_COMPACT, S1, S2, S3, S4, S5, S6};
use psytify_design::identity::typography::{
    BODY, METADATA, PAGE_TITLE, SECONDARY_BODY, SECTION_TITLE, TRACK_TITLE,
};

use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::icon_button::IconButton;
use crate::components::indicators::{Equalizer, PlayState};
use crate::components::playing_spot::PlayingSpot;
use crate::components::separator::Separator;
use crate::components::tile::Cover;
use crate::components::track_row::{ROW_PAD, row_hover_fill};
use crate::md::shape::inset_ring;
use crate::theme::md;
use crate::theme::{IdText, dp, hairline};

/// The date column of the register: «07.12», mono, as wide as a short date plus air.
pub const DATE_W: f32 = 64.0;
/// The art of a register row (as a list row).
const ART: f32 = 32.0;
/// The kind column («ALBUM», «SINGOLO»).
const KIND_W: f32 = 72.0;
/// The count column («04»).
const COUNT_W: f32 = 40.0;
/// The slot of the play action (or the bars while it plays).
const ACTION_W: f32 = 32.0;

/// «07.12» and «07.12.2026» from an ISO 8601 date: the register's column and the feature's kicker.
pub fn dotted_date(iso: &str) -> Option<(String, String)> {
    let year = iso.get(0..4)?;
    let month = iso.get(5..7)?;
    let day = iso.get(8..10)?;
    if ![year, month, day].iter().all(|part| part.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some((format!("{day}.{month}"), format!("{day}.{month}.{year}")))
}

/// A mono label of the identity: metadata role, upper case, `text-secondary`.
fn mono(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .id_type(METADATA)
        .text_color(md::c(md::scheme().on_surface_variant))
        .whitespace_nowrap()
        .child(SharedString::from(text.into().to_uppercase()))
}

/// The masthead (row 0): the numbered mono label and the hint at the right, the title, a mono line of
/// counts, and a hairline across the content.
pub fn masthead(title: SharedString, meta: SharedString, hint: &'static str, margin: f32) -> AnyElement {
    let scheme = md::scheme();
    let mut text = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(dp(S2))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(dp(S4))
                .child(mono(crate::components::section::numbered(1, "Home")))
                .child(mono(hint)),
        )
        .child(div().id_type(PAGE_TITLE).text_color(md::c(scheme.on_surface)).truncate().child(title));
    if !meta.is_empty() {
        text = text.child(mono(meta).truncate());
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(dp(S4))
        .px(dp(margin))
        .pt(dp(S5))
        .child(text)
        .child(Separator::horizontal())
        .into_any_element()
}

/// The column heads of the register, mono, with the rule under them.
pub fn ledger_columns(margin: f32) -> AnyElement {
    div()
        .px(dp(margin - ROW_PAD))
        .child(
            div()
                .relative()
                .h(dp(S5 + S2))
                .flex()
                .items_center()
                .px(dp(ROW_PAD))
                .child(mono("Data").w(dp(DATE_W)).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .gap(dp(S3))
                        .child(div().w(dp(ART)).flex_none())
                        .child(mono("Uscita")),
                )
                .child(mono("Artista").flex_1().min_w_0().pl(dp(S3)))
                .child(mono("Tipo").w(dp(KIND_W)).flex_none())
                .child(mono("Brani").w(dp(COUNT_W)).flex_none().flex().justify_end())
                .child(div().w(dp(ACTION_W)).flex_none())
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left(dp(ROW_PAD))
                        .right(dp(ROW_PAD))
                        .child(Separator::horizontal()),
                ),
        )
        .into_any_element()
}

/// A line of the register: the day's date (only on its first release), the cover, title, artist, kind and
/// count in columns, the play action on hover. The rule under the last release of a day runs across the
/// whole register, the others start after the date column: the days read as blocks, like a ledger.
#[derive(IntoElement)]
pub struct LedgerRow {
    id: ElementId,
    date: Option<SharedString>,
    cover: Option<SharedString>,
    title: SharedString,
    artist: SharedString,
    kind: SharedString,
    count: SharedString,
    new: bool,
    end_of_day: bool,
    playing: Option<PlayState>,
    spot: Option<PlayingSpot>,
    play: Option<IconButton>,
    on_click: Option<OnClick>,
    preview: Preview,
}

impl LedgerRow {
    pub fn new(id: impl Into<ElementId>, title: SharedString, artist: SharedString) -> Self {
        Self {
            id: id.into(),
            date: None,
            cover: None,
            title,
            artist,
            kind: SharedString::default(),
            count: SharedString::default(),
            new: false,
            end_of_day: true,
            playing: None,
            spot: None,
            play: None,
            on_click: None,
            preview: Preview::Live,
        }
    }

    /// The date, on the first release of a day.
    pub fn date(mut self, date: Option<SharedString>) -> Self {
        self.date = date;
        self
    }

    pub fn cover(mut self, url: Option<SharedString>) -> Self {
        self.cover = url;
        self
    }

    /// «ALBUM» and «04»: already upper case and padded.
    pub fn kind(mut self, kind: SharedString, count: SharedString) -> Self {
        self.kind = kind;
        self.count = count;
        self
    }

    /// Not yet heard from the news of your artists: a mono «NUOVO» after the title (a word, not a colour).
    pub fn new_release(mut self, new: bool) -> Self {
        self.new = new;
        self
    }

    /// The next line is another day (or the register ends): the rule spans the date column too.
    pub fn end_of_day(mut self, end: bool) -> Self {
        self.end_of_day = end;
        self
    }

    pub fn playing_at(mut self, state: PlayState, spot: &PlayingSpot) -> Self {
        self.playing = Some(state);
        self.spot = Some(spot.clone());
        self
    }

    pub fn play(mut self, button: IconButton) -> Self {
        self.play = Some(button);
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for LedgerRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        let fill = if v.pressed {
            Some(md::c(scheme.surface_container_highest))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(row_hover_fill(false), v.hover_t))
        } else {
            None
        };
        let date = match self.date {
            Some(date) => div().id_type(METADATA).text_color(md::c(scheme.on_surface)).child(date),
            None => div(),
        };
        let mut title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(dp(S3))
            .child(Cover::new(ART).url(self.cover))
            .child(
                div()
                    .min_w_0()
                    .id_type(TRACK_TITLE)
                    .text_color(md::c(scheme.on_surface))
                    .truncate()
                    .child(self.title),
            );
        if self.new {
            title = title.child(mono("Nuovo").flex_none().text_color(md::c(scheme.on_surface)));
        }
        let action: AnyElement = match (self.playing, v.hovered, self.play) {
            (Some(state), false, _) => match &self.spot {
                Some(spot) => spot.marker(state).into_any_element(),
                None => Equalizer::new(state).into_any_element(),
            },
            (_, true, Some(play)) => div()
                .opacity(v.hover_t)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(play)
                .into_any_element(),
            _ => div().into_any_element(),
        };
        let rule_left = ROW_PAD + if self.end_of_day { 0.0 } else { DATE_W };
        let mut row = wired
            .element
            .relative()
            .h(dp(ROW_COMPACT))
            .w_full()
            .flex()
            .items_center()
            .px(dp(ROW_PAD))
            .child(div().w(dp(DATE_W)).flex_none().child(date))
            .child(title)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(dp(S3))
                    .id_type(SECONDARY_BODY)
                    .text_color(md::c(scheme.on_surface_variant))
                    .truncate()
                    .child(self.artist),
            )
            .child(mono(self.kind).w(dp(KIND_W)).flex_none())
            .child(mono(self.count).w(dp(COUNT_W)).flex_none().flex().justify_end())
            .child(div().w(dp(ACTION_W)).flex_none().flex().justify_end().child(action))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(dp(rule_left))
                    .right(dp(ROW_PAD))
                    .h(hairline(window))
                    .bg(md::c(scheme.outline_variant)),
            )
            .child(inset_ring(identity::shape::NONE, wired.focus.clone(), v.force_ring));
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        with_click(row, self.on_click)
    }
}

/// A waiting line of the register, on its columns.
pub fn ledger_skeleton(margin: f32) -> AnyElement {
    use crate::components::indicators::Skeleton;
    div()
        .px(dp(margin - ROW_PAD))
        .child(
            div()
                .h(dp(ROW_COMPACT))
                .px(dp(ROW_PAD))
                .flex()
                .items_center()
                .child(div().w(dp(DATE_W)).flex_none().child(Skeleton::new(36.0, 10.0)))
                .child(Skeleton::new(ART, ART))
                .child(div().pl(dp(S3)).child(Skeleton::new(220.0, 12.0))),
        )
        .into_any_element()
}

/// *Il tuo ascolto*: three figures side by side, each a value over a mono label, divided by hairlines, and
/// one line on where the figures live.
pub fn figures(stats: [(SharedString, SharedString); 3], note: &'static str, margin: f32) -> AnyElement {
    let scheme = md::scheme();
    let mut row = div().flex().items_stretch();
    for (ix, (value, label)) in stats.into_iter().enumerate() {
        if ix > 0 {
            row = row.child(Separator::vertical());
        }
        // The figures take their own width; the last (a name) takes the rest and truncates.
        let cell = if ix == 2 { div().flex_1().min_w_0() } else { div().flex_none().pr(dp(S6)) };
        row = row.child(
            cell.flex()
                .flex_col()
                .gap(dp(S1))
                .pl(dp(if ix == 0 { 0.0 } else { S5 }))
                .child(
                    div().id_type(SECTION_TITLE).text_color(md::c(scheme.on_surface)).truncate().child(value),
                )
                .child(mono(label).truncate()),
        );
    }
    div()
        .px(dp(margin))
        .pt(dp(S2))
        .pb(dp(S5))
        .flex()
        .flex_col()
        .gap(dp(S4))
        .child(row)
        .child(div().id_type(BODY).text_color(md::c(scheme.on_surface_variant)).child(note))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_dotted_for_the_register_and_the_kicker() {
        assert_eq!(dotted_date("2026-12-07T10:00:00Z"), Some(("07.12".to_owned(), "07.12.2026".to_owned())));
        assert_eq!(dotted_date("2026-1"), None);
        assert_eq!(dotted_date("abcd-ef-ghT"), None);
    }
}
