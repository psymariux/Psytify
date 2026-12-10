//! Badge: etichetta di 16 dp di altezza (`TYPE_LABEL`, tacca 1). Sei varianti, nessun hover.

use crate::theme::dp;
use crate::theme::md::{self, MdText};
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
}

impl Badge {
    pub fn new(text: impl Into<SharedString>, kind: BadgeKind) -> Self {
        Self { text: text.into(), kind, disabled: false }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Badge {
    /// A small Material label: a 4 dp outlined tag (`LOSSLESS`, licences), a filled count, the live dot
    /// (`primary`) or an error tag.
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        if self.kind == BadgeKind::New {
            return new_mark(self.text, self.disabled);
        }
        let (fill, border, text) = match self.kind {
            BadgeKind::Neutral => (None, Some(scheme.outline_variant), scheme.on_surface_variant),
            BadgeKind::Quality => (None, Some(scheme.outline), scheme.on_surface),
            BadgeKind::Count => (Some(scheme.primary), None, scheme.on_primary),
            BadgeKind::New => (None, None, scheme.on_surface_variant),
            BadgeKind::Live => (Some(scheme.primary_container), None, scheme.on_primary_container),
            BadgeKind::Error => (None, Some(scheme.error), scheme.error),
        };
        let text = if self.disabled { scheme.on_surface.with_alpha(97) } else { text };
        let mut row = div()
            .relative()
            .h(dp(18.0))
            .min_w(dp(18.0))
            .px(dp(6.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(dp(4.0))
            .flex_none()
            .rounded(dp(4.0))
            .text_color(md::c(text))
            .md_sized(md::type_::LABEL_SMALL, 10.0)
            .whitespace_nowrap();
        if self.kind == BadgeKind::Count {
            row = row.rounded_full();
        }
        if let Some(fill) = fill {
            row = row.bg(md::c(fill));
        }
        if let Some(border) = border {
            row = row.border_1().border_color(md::c(border));
        }
        if self.kind == BadgeKind::Live {
            row = row.child(div().size(dp(6.0)).rounded_full().bg(md::c(scheme.primary)).flex_none());
        }
        row.child(self.text)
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
        .child(SharedString::from(text.to_uppercase()))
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
                .bg(crate::theme::col(psytify_design::tokens::color::LIME))
        }))
        .child(SharedString::from(label.to_uppercase()))
}
