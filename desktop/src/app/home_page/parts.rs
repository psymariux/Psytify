//! The Home's own pieces, drawn only here: the figures of *Il tuo ascolto*. The strings arrive ready, the view only
//! lays them out.

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};
use psytify_design::identity::lacquer::PAGE;
use psytify_design::identity::space::{S2, S4, S6, S7};
use psytify_design::identity::typography::{BODY, SECONDARY_BODY};

use crate::theme::md;
use crate::theme::{DisplayText, IdText, dp};

/// *Il tuo ascolto*: three figures printed on the table, each over what it counts, and one line on where they live.
pub fn figures(stats: [(SharedString, SharedString); 3], note: &'static str, margin: f32) -> AnyElement {
    let planes = md::planes();
    let mut row = div().flex().items_end();
    for (ix, (value, label)) in stats.into_iter().enumerate() {
        // The figures take their own width; the last (a name) takes the rest and is cut short.
        let cell = if ix == 2 { div().flex_1().min_w_0() } else { div().flex_none().pr(dp(S7)) };
        row = row.child(
            cell.flex()
                .flex_col()
                .child(div().display(PAGE.at(48.0)).text_color(md::c(planes.text)).truncate().child(value))
                .child(
                    div()
                        .id_type(BODY)
                        .text_color(md::c(planes.soft))
                        .whitespace_nowrap()
                        .truncate()
                        .child(label),
                ),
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
        .child(div().id_type(SECONDARY_BODY).text_color(md::c(planes.soft)).child(note))
        .into_any_element()
}
