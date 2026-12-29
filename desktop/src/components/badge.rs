//! Badge: a small label that is not a control. Six kinds, no hover.

use crate::theme::dp;
use crate::theme::md::{self, MdText};
use crate::world::Look;
use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
    /// `MP3 320`, licenza.
    Neutral,
    /// `LOSSLESS`, `FLAC 24/96`: not lime, quality is not a state.
    Quality,
    /// Unread count: light fill.
    Count,
    /// «Nuovo» on a row (D-017, quiet): a 6 dp accent dot and the word in mono `text-secondary`, no plate, so
    /// the accent stays a point and the state is a word, not the colour alone.
    New,
    /// 2 x 2 AP lime square plus text.
    Live,
    Error,
}

#[derive(IntoElement)]
pub struct Badge {
    text: SharedString,
    kind: BadgeKind,
    disabled: bool,
    look: &'static Look,
}

impl Badge {
    pub fn new(text: impl Into<SharedString>, kind: BadgeKind) -> Self {
        Self { text: text.into(), kind, disabled: false, look: crate::world::look() }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Painted in another world (a badge on the lit head of a page).
    pub fn look(mut self, look: &'static Look) -> Self {
        self.look = look;
        self
    }
}

impl RenderOnce for Badge {
    /// A tint of the text with the words on it; a count is filled with the action colour, what is live has a dot.
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Look { scheme, planes } = self.look;
        if self.kind == BadgeKind::New {
            return new_mark(self.text, self.disabled);
        }
        let (fill, text) = match self.kind {
            BadgeKind::Neutral | BadgeKind::Quality | BadgeKind::New => {
                (md::c(scheme.surface_container_high), scheme.on_surface)
            }
            BadgeKind::Count => (md::c(planes.mark), planes.on_mark),
            BadgeKind::Live => (md::c(planes.chosen), scheme.on_surface),
            BadgeKind::Error => (md::alpha(scheme.error, 0.14), scheme.error),
        };
        let text = if self.disabled { md::alpha(scheme.on_surface, 0.45) } else { md::c(text) };
        let row = div()
            .relative()
            .h(dp(20.0))
            .min_w(dp(20.0))
            .px(dp(if self.kind == BadgeKind::Count { 5.0 } else { 8.0 }))
            .flex()
            .items_center()
            .justify_center()
            .gap(dp(5.0))
            .flex_none()
            .rounded_full()
            .bg(fill)
            .text_color(text)
            .md_sized(md::type_::LABEL_SMALL, 11.5)
            .font_weight(crate::theme::geist_weight(600))
            .whitespace_nowrap();
        let dot = (self.kind == BadgeKind::Live)
            .then(|| div().size(dp(7.0)).rounded_full().bg(md::c(planes.mark)).flex_none());
        row.children(dot).child(self.text)
    }
}

/// [`BadgeKind::New`]: the accent dot and the mono word in `text-secondary` (dimmed when disabled).
fn new_mark(text: SharedString, disabled: bool) -> gpui::Div {
    use crate::theme::IdText;
    use psytify_design::identity;
    let scheme = md::scheme();
    let ink = if disabled { scheme.on_surface.with_alpha(97) } else { scheme.on_surface_variant };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(dp(identity::space::S2))
        .id_type(identity::typography::METADATA)
        .text_color(md::c(ink))
        .whitespace_nowrap()
        .child(
            div()
                .flex_none()
                .size(dp(6.0))
                .rounded(crate::theme::r(identity::shape::ROUND))
                .bg(md::c(scheme.primary)),
        )
        .child(text)
}

/// The Moonlit live kicker (D-017): a mono label in `text-secondary` («STA ASCOLTANDO», «LIVE»), led by a round
/// 6 dp lime dot while something is live (a shape and a word, never the colour alone); no plate.
pub fn live_kicker(label: impl Into<SharedString>, live: bool) -> gpui::Div {
    use crate::theme::IdText;
    use psytify_design::identity;
    let label: SharedString = label.into();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(dp(identity::space::S2))
        .id_type(identity::typography::METADATA)
        .text_color(md::c(md::scheme().on_surface_variant))
        .whitespace_nowrap()
        .children(live.then(|| {
            div()
                .flex_none()
                .size(dp(6.0))
                .rounded(crate::theme::r(identity::shape::ROUND))
                .bg(md::c(md::scheme().primary))
        }))
        .child(label)
}
