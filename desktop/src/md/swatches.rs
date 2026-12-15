//! The colour of a cover, held for as many covers as a screen shows at once: the Home's personal mixes and the
//! Wrapped story each take one *field* (a deep colour that text reads on) and one *bright* (a lively colour
//! for a statement) per cover (D-042). Where [`super::tint::Tinted`] follows one cover and fades, a
//! [`Swatches`] answers «what colour is this cover?» for many, each asked of the core once.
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

/// The two colours taken from a cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatch {
    /// A deep ground: `text-primary` reads on it at [`FIELD_CONTRAST`].
    pub field: Rgba,
    /// A lively colour for a statement or a number: [`BRIGHT_CONTRAST`] on `field`.
    pub bright: Rgba,
}

impl Swatch {
    /// The legible colours of a cover's theme.
    pub fn of(theme: &ArtworkTheme) -> Self {
        let tint = Tint::of(theme);
        Self::from_colours(tint.immersive, tint.light)
    }

    /// The field and the bright of two raw colours. Pure.
    pub fn from_colours(field: Rgba, bright: Rgba) -> Self {
        let field = legible_field(field);
        Self { field, bright: legible_bright(bright, field) }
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
