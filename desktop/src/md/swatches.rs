//! The colour of a cover, held for as many covers as a screen shows at once: the Home's personal mixes and the
//! Wrapped story each take one *field* (a deep colour that text reads on) and one *bright* (a lively colour
//! for a statement) per cover (D-042). A [`Swatches`] answers «what colour is this cover?» for many, each asked of the core once.
//!
//! The colours come from the cover's theme (`ArtworkTheme`, computed off the UI thread and cached by the
//! core) and are made legible here: the field is darkened until `text-primary` has at least
//! [`FIELD_CONTRAST`] on it, the bright is lifted until it has [`BRIGHT_CONTRAST`] on the field. Artwork colour
//! stays inside artwork regions and listening surfaces (D-015, D-017) and, by an explicit owner decision, the
//! «Esplora generi e mood» tiles of Search, whose field is the colour of the genre's cover; nothing here is for
//! Settings or forms.

use std::collections::{HashMap, HashSet};

use gpui::{Context, Entity};
use psytify_core::artwork::ArtworkTheme;
use psytify_design::contrast::contrast_ratio;
use psytify_design::identity::palette;
use psytify_design::tokens::color::Rgba;

use super::tint::Tint;
use crate::core_model::CoreModel;
use crate::theme::md;

/// The contrast `text-primary` has on a field at the least.
pub const FIELD_CONTRAST: f64 = 6.5;
/// The contrast a bright statement has on its field at the least (large type needs 3, this is for small text too).
pub const BRIGHT_CONTRAST: f64 = 4.5;

/// The contrast `text-primary` has on a [`card`] at the least: its secondary text ([`md::soft`]) then stays over 4.5.
pub const CARD_CONTRAST: f64 = 10.0;
/// The contrast `text-primary` has on a tile's field at the least.
const TILE_CONTRAST: f64 = 8.0;

/// The two colours taken from a cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatch {
    /// A deep ground: `text-primary` reads on it at [`FIELD_CONTRAST`].
    pub field: Rgba,
    /// A lively colour for a statement or a number: [`BRIGHT_CONTRAST`] on `field`.
    pub bright: Rgba,
    /// The livelier ground of a large panel (the Home's hero, D-049): the cover's own vivid colour, only as deep
    /// as the text needs ([`FIELD_CONTRAST`]).
    pub stage: Rgba,
}

impl Swatch {
    /// The legible colours of a cover's theme.
    pub fn of(theme: &ArtworkTheme) -> Self {
        let tint = Tint::of(theme);
        let ground = ground_of(tint.player, tint.light);
        let field = vivid(ground, TILE_CONTRAST);
        Self { field, bright: legible_bright(tint.light, field), stage: vivid(ground, FIELD_CONTRAST + 0.5) }
    }

    /// The field and the bright of two raw colours. Pure.
    pub fn from_colours(field: Rgba, bright: Rgba) -> Self {
        let field = legible_field(field);
        Self { field, bright: legible_bright(bright, field), stage: field }
    }

    /// The ground of a page with no cover of its own (*Brani che ti piacciono*): the accent's deep container.
    pub fn accent() -> Self {
        let scheme = md::scheme();
        Self { field: scheme.primary_container, bright: scheme.primary, stage: scheme.primary_container }
    }

    /// The field with `t` of `towards` mixed in (`t` in 0..=1), for a second plane over the first.
    pub fn field_towards(self, towards: Rgba, t: f32) -> Rgba {
        md::lerp(self.field, towards, t)
    }
}

/// `color` darkened (towards black) until `text-primary` has [`FIELD_CONTRAST`] on it. Pure.
pub fn legible_field(color: Rgba) -> Rgba {
    let text = palette::TEXT_PRIMARY;
    let color = color.with_alpha(255);
    for step in 0..=20u8 {
        let candidate = md::lerp(color, Rgba::rgb(0, 0, 0), f32::from(step) * 0.05);
        if contrast_ratio(text, candidate) >= FIELD_CONTRAST {
            return candidate;
        }
    }
    Rgba::rgb(0, 0, 0)
}

/// The liveliest shade of `color` that `text-primary` still reads on at `contrast`: its chroma raised, then as
/// light as the text allows (D-050). A cover's average is often a muddy brown; this is the same hue, awake. Pure.
pub fn vivid(color: Rgba, contrast: f64) -> Rgba {
    shade(color, contrast, 1.35)
}

/// The lightest shade of `color`, its chroma times `chroma`, on which `text-primary` has `contrast`. Pure.
fn shade(color: Rgba, contrast: f64, chroma: f32) -> Rgba {
    const LIGHTEST: u8 = 38;
    let [r, g, b] = [color.r(), color.g(), color.b()].map(f32::from);
    let grey = 0.299 * r + 0.587 * g + 0.114 * b;
    for step in (0..=LIGHTEST).rev() {
        let scale = f32::from(step) * 0.05;
        let channel = |c: f32| {
            // Clamped to a byte first.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let byte = ((grey + (c - grey) * chroma) * scale).round().clamp(0.0, 255.0) as u8;
            byte
        };
        let candidate = Rgba::rgb(channel(r), channel(g), channel(b));
        if contrast_ratio(palette::TEXT_PRIMARY, candidate) >= contrast {
            return candidate;
        }
    }
    Rgba::rgb(0, 0, 0)
}

/// A quiet, deep shade of a cover's colour for a whole card of text (the lyrics beside the page, the Home's feature):
/// `text-primary` and [`md::soft`] both read on it. Pure.
pub fn card(color: Rgba) -> Rgba {
    shade(color, CARD_CONTRAST, 1.1)
}

/// Dark yellow is mud: a cover whose colour is an olive or an ochre gives its other lively colour instead. Pure.
pub fn ground_of(player: Rgba, light: Rgba) -> Rgba {
    let muddy = |color: Rgba| {
        let [r, g, b] = [color.r(), color.g(), color.b()].map(f32::from);
        let (top, low) = (r.max(g), b.min(r.min(g)));
        // Red and green close together, both well over blue.
        top - b > 24.0 && low >= b && (r - g).abs() < 0.32 * (top - b)
    };
    if muddy(player) && !muddy(light) { light } else { player }
}

/// `color` lifted (towards white) until it has [`BRIGHT_CONTRAST`] on `field`; `text-primary` if it never does. Pure.
pub fn legible_bright(color: Rgba, field: Rgba) -> Rgba {
    let color = color.with_alpha(255);
    for step in 0..=10u8 {
        let candidate = md::lerp(color, Rgba::rgb(255, 255, 255), f32::from(step) * 0.08);
        if contrast_ratio(candidate, field) >= BRIGHT_CONTRAST {
            return candidate;
        }
    }
    palette::TEXT_PRIMARY
}

/// What a screen knows of its covers' colours.
#[derive(Default)]
pub struct Swatches {
    colours: HashMap<String, Swatch>,
    asked: HashSet<String>,
}

impl Swatches {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the core for the colour of the cover `url` once; the view `V` is updated through `slot` when it
    /// arrives and redraws.
    pub fn follow<V: 'static>(
        &mut self,
        url: &str,
        core: &Entity<CoreModel>,
        slot: fn(&mut V) -> &mut Swatches,
        cx: &mut Context<V>,
    ) {
        if url.trim().is_empty() || !self.asked.insert(url.to_owned()) {
            return;
        }
        let Some(answer) = core.read(cx).artwork_theme(url.to_owned()) else {
            return;
        };
        let url = url.to_owned();
        cx.spawn(async move |this, cx| {
            let Some(theme) = answer.await.ok().flatten() else {
                return;
            };
            let swatch = Swatch::of(&theme);
            this.update(cx, |view, cx| {
                slot(view).colours.insert(url, swatch);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The colours of the cover `url`, once they have arrived.
    pub fn get(&self, url: &str) -> Option<Swatch> {
        self.colours.get(url).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_dark_enough_for_text_whatever_the_cover() {
        for colour in
            [Rgba::rgb(255, 255, 255), Rgba::rgb(240, 200, 40), Rgba::rgb(20, 60, 160), Rgba::rgb(0, 0, 0)]
        {
            let field = legible_field(colour);
            assert!(
                contrast_ratio(palette::TEXT_PRIMARY, field) >= FIELD_CONTRAST,
                "{colour:?} -> {field:?}"
            );
        }
    }

    #[test]
    fn a_vivid_shade_reads_and_keeps_its_hue() {
        for colour in [Rgba::rgb(250, 90, 60), Rgba::rgb(40, 60, 30), Rgba::rgb(90, 90, 220)] {
            for contrast in [FIELD_CONTRAST, TILE_CONTRAST, CARD_CONTRAST] {
                let shade = vivid(colour, contrast);
                assert!(contrast_ratio(palette::TEXT_PRIMARY, shade) >= contrast, "{colour:?} -> {shade:?}");
                let top = |c: Rgba| (0..3).max_by_key(|ix| [c.r(), c.g(), c.b()][*ix]);
                assert_eq!(top(shade), top(colour));
            }
            // A card's secondary text (`md::soft`) keeps AA.
            let card = card(colour);
            let soft = md::lerp(card, palette::TEXT_PRIMARY, md::SOFT);
            assert!(contrast_ratio(soft, card) >= 4.5, "{colour:?} -> {card:?}");
        }
    }

    #[test]
    fn an_olive_cover_gives_its_other_colour() {
        let (olive, blue, brown) = (Rgba::rgb(90, 80, 20), Rgba::rgb(147, 179, 230), Rgba::rgb(120, 60, 30));
        assert_eq!(ground_of(olive, blue), blue);
        assert_eq!(ground_of(olive, Rgba::rgb(230, 220, 90)), olive, "a yellow cover stays yellow");
        assert_eq!(ground_of(brown, blue), brown);
        assert_eq!(ground_of(Rgba::rgb(60, 60, 62), blue), Rgba::rgb(60, 60, 62));
    }

    #[test]
    fn a_dark_colour_is_left_as_it_is() {
        let deep = Rgba::rgb(20, 40, 30);
        assert_eq!(legible_field(deep), deep);
    }

    #[test]
    fn a_bright_is_lifted_until_it_reads_on_its_field() {
        let field = legible_field(Rgba::rgb(20, 60, 160));
        for colour in [Rgba::rgb(30, 30, 90), Rgba::rgb(60, 120, 200), Rgba::rgb(250, 240, 120)] {
            let bright = legible_bright(colour, field);
            assert!(contrast_ratio(bright, field) >= BRIGHT_CONTRAST, "{colour:?} -> {bright:?}");
        }
        // A bright that is already enough is not touched.
        let light = Rgba::rgb(250, 240, 120);
        assert_eq!(legible_bright(light, field), light);
    }
}
