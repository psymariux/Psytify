//! The Home's own pieces, drawn only here: the date of the hero's kicker, the hero title cut in two lines and
//! the figures of *Il tuo ascolto*. Pure where they can be: the strings arrive ready, the view only lays them
//! out (D-017, Balanced).

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};
use psytify_design::identity::space::{S1, S2, S4, S5, S6};
use psytify_design::identity::typography::{BODY, METADATA, SECTION_TITLE};

use crate::theme::md;
use crate::theme::{IdText, dp};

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

/// The hero title in two lines: cut at the space nearest the middle (by characters), so «Yoru no Naviglio»
/// becomes «Yoru no» over «Naviglio». One word stays one line. Pure.
pub fn split_title(title: &str) -> (String, Option<String>) {
    let title = title.trim();
    let middle = title.chars().count() / 2;
    let cut = title
        .char_indices()
        .filter(|(_, c)| *c == ' ')
        .map(|(at, _)| (at, title[..at].chars().count().abs_diff(middle)))
        .min_by_key(|(_, distance)| *distance)
        .map(|(at, _)| at);
    match cut {
        Some(at) => (title[..at].trim_end().to_owned(), Some(title[at..].trim_start().to_owned())),
        None => (title.to_owned(), None),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hero_title_is_cut_near_its_middle() {
        assert_eq!(split_title("Yoru no Naviglio"), ("Yoru no".to_owned(), Some("Naviglio".to_owned())));
        assert_eq!(split_title("Mizu"), ("Mizu".to_owned(), None));
        assert_eq!(split_title("Sera ai Navigli"), ("Sera ai".to_owned(), Some("Navigli".to_owned())));
    }

    #[test]
    fn dates_are_dotted_for_the_register_and_the_kicker() {
        assert_eq!(dotted_date("2026-12-07T10:00:00Z"), Some(("07.12".to_owned(), "07.12.2026".to_owned())));
        assert_eq!(dotted_date("2026-1"), None);
        assert_eq!(dotted_date("abcd-ef-ghT"), None);
    }
}
