//! The Home's own pieces, drawn only here: the figures of *Il tuo ascolto*. The strings arrive ready, the
//! view only lays them out (D-017, Balanced).

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};
use psytify_design::identity::space::{S1, S2, S4, S5, S6};
use psytify_design::identity::typography::{BODY, METADATA, SECTION_TITLE};

use crate::theme::md;
use crate::theme::{IdText, dp};

/// A mono label of the identity: metadata role, upper case, `text-secondary`.
fn mono(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .id_type(METADATA)
        .text_color(md::c(md::scheme().on_surface_variant))
        .whitespace_nowrap()
        .child(SharedString::from(text.into().to_uppercase()))
}

/// *Il tuo ascolto*: three figures side by side, each a value over a mono label, with air between them (no
/// rules), and one line on where the figures live.
pub fn figures(stats: [(SharedString, SharedString); 3], note: &'static str, margin: f32) -> AnyElement {
    let scheme = md::scheme();
    let mut row = div().flex().items_stretch();
    for (ix, (value, label)) in stats.into_iter().enumerate() {
        // The figures take their own width; the last (a name) takes the rest and truncates.
        let cell = if ix == 2 { div().flex_1().min_w_0() } else { div().flex_none().pr(dp(S6)) };
        row = row.child(
            cell.flex()
                .flex_col()
                .gap(dp(S1))
                .pl(dp(if ix == 0 { 0.0 } else { S5 }))
                .pr(dp(S4))
                .child(
                    div().id_type(SECTION_TITLE).text_color(md::c(scheme.on_surface)).truncate().child(value),
                )
                .child(mono(label).truncate()),
        );
    }
    div()
        .px(dp(margin))
        .pt(dp(S2))
        .pb(dp(S6 + S4))
        .flex()
        .flex_col()
        .gap(dp(S4))
        .child(row)
        .child(div().id_type(BODY).text_color(md::c(scheme.on_surface_variant)).child(note))
        .into_any_element()
}
