//! The obi of the desktop player (D-016): the paper strip that wraps the spine of a Japanese CD, reread as the
//! player's one gesture. A narrow vertical band on the cover's left edge, the catalogue number stacked in
//! Geist Mono, one character per line (the strip is read top to bottom, as an obi is); a mono catalogue line
//! (`PSY-0007 · 03/12`); a double hairline rule as the frame. Shared by the floating capsule and the Now deck.
//!
//! The band is the accent only while the track plays (the one warm thing on the player); paused or stopped it
//! is paper grey on `surface-elevated`. The state is also said in words (the kicker) and by the play disc's
//! glyph, so it is never colour alone. No Japanese glyphs: Noto Sans JP is not bundled, so their rendering
//! would depend on the system's fallback fonts.

use gpui::{ParentElement, SharedString, Styled, div};
use psytify_design::identity;
use uuid::Uuid;

use crate::theme::md;
use crate::theme::{IdText, dp, r};

/// The catalogue number of a track: `PSY-` and four digits, stable for the track. Pure.
pub fn catalogue_no(id: Uuid) -> SharedString {
    let n = id.as_u128() % 10_000;
    SharedString::from(format!("PSY-{n:04}"))
}

/// The place in the queue, `03/12` (zero-padded to two digits). Pure.
pub fn place(position: Option<usize>, len: usize) -> Option<SharedString> {
    let position = position?;
    (len > 0).then(|| SharedString::from(format!("{:02}/{:02}", position + 1, len)))
}

/// The catalogue line: `PSY-0007 · 03/12`. Pure.
pub fn catalogue_line(id: Uuid, position: Option<usize>, len: usize) -> SharedString {
    match place(position, len) {
        Some(place) => SharedString::from(format!("{} · {place}", catalogue_no(id))),
        None => catalogue_no(id),
    }
}

/// The band: `width` dp wide, as tall as its parent, the text stacked one character per line from the top
/// (a hyphen becomes a short level rule with room around it, so it never reads as an I). Lit is the accent with `background` text; unlit is
/// `surface-elevated` with `text-secondary` text.
pub fn band(text: &str, lit: bool, width: f32) -> gpui::Div {
    let scheme = md::scheme();
    let (fill, ink) = if lit {
        (md::c(scheme.primary), md::c(scheme.background))
    } else {
        (md::c(scheme.surface_container_highest), md::c(scheme.on_surface_variant))
    };
    let glyphs = text.chars().map(move |ch| {
        if ch == '-' {
            div().flex_none().h(dp(12.0)).flex().items_center().child(div().w(dp(5.0)).h(dp(1.0)).bg(ink))
        } else {
            div()
                .flex_none()
                .h(dp(12.0))
                .flex()
                .items_center()
                .id_type(identity::typography::METADATA)
                .line_height(dp(12.0))
                .text_color(ink)
                .child(SharedString::from(ch.to_string()))
        }
    });
    div()
        .flex_none()
        .w(dp(width))
        .h_full()
        .bg(fill)
        .flex()
        .flex_col()
        .items_center()
        .pt(dp(identity::space::S2))
        .overflow_hidden()
        .children(glyphs)
}

/// The inner rule of the double frame: a hairline `inset` dp inside its parent (which draws the outer one).
pub fn inner_rule(inset: f32, line: gpui::Pixels) -> gpui::Div {
    div()
        .absolute()
        .top(dp(inset))
        .left(dp(inset))
        .right(dp(inset))
        .bottom(dp(inset))
        .border(line)
        .border_color(md::c(md::scheme().outline_variant))
        .rounded(r(identity::shape::NONE))
}

/// A mono line of the obi's register (`text-secondary`, metadata role, upper case).
pub fn mono(text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .min_w_0()
        .id_type(identity::typography::METADATA)
        .text_color(md::c(md::scheme().on_surface_variant))
        .truncate()
        .child(SharedString::from(text.to_uppercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_number_is_stable_and_four_digits() {
        let id = Uuid::from_u128(1_234_567);
        assert_eq!(catalogue_no(id), catalogue_no(id));
        assert_eq!(catalogue_no(Uuid::from_u128(7)).as_ref(), "PSY-0007");
        assert_eq!(catalogue_no(Uuid::from_u128(20_007)).as_ref(), "PSY-0007");
    }

    #[test]
    fn the_place_is_padded_and_absent_without_a_track() {
        assert_eq!(place(Some(2), 12).as_deref(), Some("03/12"));
        assert_eq!(place(None, 12), None);
        assert_eq!(place(Some(0), 0), None);
        assert_eq!(catalogue_line(Uuid::from_u128(7), Some(2), 12).as_ref(), "PSY-0007 · 03/12");
        assert_eq!(catalogue_line(Uuid::from_u128(7), None, 0).as_ref(), "PSY-0007");
    }
}
