//! The accent colour (Impostazioni › Aspetto › Colore): «Dalla copertina» (the default, the cover tints the
//! player and the panels) or one of the fixed colours of `psytify_design::m3::accent`, from which the whole
//! app scheme is generated, the artwork tinting nothing.
//!
//! A frontend preference in `config.json` (`SettingsCmd::SaveUiPrefs`, key [`ACCENT_KEY`]) applied live by
//! [`follow_accent`]: a change redraws every window once. The schemes of every accent and style are built
//! once, on first use, never per draw.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{App, Entity};
use psytify_design::m3::accent::{ACCENTS, Accent, by_key};
use psytify_design::m3::{self, Scheme, glass};
use serde_json::{Map, Value};

use crate::core_model::{Changed, CoreModel};
use crate::style::Style;

/// The key in `config.json` (among the frontends' keys).
pub const ACCENT_KEY: &str = "accent";
/// The value of «Dalla copertina».
const COVER_KEY: &str = "cover";

/// «Colore»: the cover, or the fixed colour at an index of [`ACCENTS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    Cover,
    Fixed(u8),
}

impl Choice {
    /// In the swatch order: the cover first, then the fixed colours.
    pub fn all() -> impl Iterator<Item = Self> {
        std::iter::once(Self::Cover).chain((0..ACCENTS.len() as u8).map(Self::Fixed))
    }

    pub fn accent(self) -> Option<Accent> {
        match self {
            Self::Cover => None,
            Self::Fixed(i) => ACCENTS.get(usize::from(i)).copied(),
        }
    }

    /// The index into [`ACCENTS`] of a fixed colour.
    pub fn accent_index(self) -> Option<u8> {
        match self {
            Self::Cover => None,
            Self::Fixed(i) => Some(i),
        }
    }

    pub fn label(self) -> &'static str {
        self.accent().map_or("Dalla copertina", |accent| accent.label)
    }

    fn key(self) -> &'static str {
        self.accent().map_or(COVER_KEY, |accent| accent.key)
    }

    /// The saved choice, «Dalla copertina» when missing or unknown.
    pub fn read(ui: &Map<String, Value>) -> Self {
        let Some(key) = ui.get(ACCENT_KEY).and_then(Value::as_str) else { return Self::Cover };
        by_key(key)
            .and_then(|found| ACCENTS.iter().position(|a| a.key == found.key))
            .map_or(Self::Cover, |i| Self::Fixed(i as u8))
    }

    /// The keys to save for this choice.
    pub fn prefs(self) -> Map<String, Value> {
        let mut prefs = Map::new();
        prefs.insert(ACCENT_KEY.to_owned(), Value::String(self.key().to_owned()));
        prefs
    }

    fn index(self) -> u8 {
        match self {
            Self::Cover => 0,
            Self::Fixed(i) => i.saturating_add(1),
        }
    }
}

#[cfg(not(test))]
static CURRENT: AtomicU8 = AtomicU8::new(0);

// Tests run in parallel threads: each keeps its own choice, so one test changing it cannot repaint another's
// expectations.
#[cfg(test)]
thread_local! {
    static CURRENT: AtomicU8 = const { AtomicU8::new(0) };
}

#[cfg(not(test))]
fn current_load() -> u8 {
    CURRENT.load(Ordering::Relaxed)
}

#[cfg(test)]
fn current_load() -> u8 {
    CURRENT.with(|cell| cell.load(Ordering::Relaxed))
}

#[cfg(not(test))]
fn current_swap(value: u8) -> u8 {
    CURRENT.swap(value, Ordering::Relaxed)
}

#[cfg(test)]
fn current_swap(value: u8) -> u8 {
    CURRENT.with(|cell| cell.swap(value, Ordering::Relaxed))
}

/// The choice in effect.
pub fn current() -> Choice {
    match current_load() {
        0 => Choice::Cover,
        n => Choice::Fixed(n - 1),
    }
}

/// The fixed colour in effect; `None` while the cover colours the app.
pub fn fixed() -> Option<Accent> {
    current().accent()
}

/// Sets the choice; `true` if it changed.
pub fn set(choice: Choice) -> bool {
    current_swap(choice.index()) != choice.index()
}

/// Applies `choice` to the whole app: every window redraws once, the cached views included.
pub fn apply(choice: Choice, cx: &mut App) {
    if set(choice) {
        cx.refresh_windows();
    }
}

/// The dark, AMOLED and glass schemes of one accent.
struct Schemes {
    dark: Scheme,
    amoled: Scheme,
    glass: Scheme,
}

fn table() -> &'static [Schemes] {
    static TABLE: OnceLock<Vec<Schemes>> = OnceLock::new();
    TABLE.get_or_init(|| {
        ACCENTS
            .iter()
            .map(|accent| {
                let dark = accent.dark();
                Schemes { amoled: dark.amoled(), glass: glass::scheme_over(dark), dark }
            })
            .collect()
    })
}

/// The colour a swatch shows for the fixed accent `i`: its scheme's primary, as the app will draw it.
pub fn swatch(i: u8) -> Option<psytify_design::tokens::color::Rgba> {
    table().get(usize::from(i)).map(|schemes| schemes.dark.primary)
}

/// The app scheme for `style`: the accent's when a fixed colour is chosen, else the reference one.
pub fn scheme(style: Style) -> &'static Scheme {
    let fixed = match current() {
        Choice::Fixed(i) => table().get(usize::from(i)),
        Choice::Cover => None,
    };
    match (fixed, style) {
        (Some(s), Style::Material) => &s.dark,
        (Some(s), Style::Glass) => &s.glass,
        (Some(s), Style::Amoled) => &s.amoled,
        (None, Style::Material) => &m3::DARK,
        (None, Style::Glass) => &glass::SCHEME,
        (None, Style::Amoled) => &m3::AMOLED,
    }
}

/// The saved choice before the first draw, then live at every publication of the settings.
pub fn follow_accent(core: &Entity<CoreModel>, cx: &mut App) {
    set(Choice::read(&core.read(cx).snapshot().settings.ui));
    cx.subscribe(core, |core, changed: &Changed, cx| {
        if changed.settings {
            apply(Choice::read(&core.read(cx).snapshot().settings.ui), cx);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_round_trips_and_the_cover_is_the_default() {
        let mut ui = Map::new();
        assert_eq!(Choice::read(&ui), Choice::Cover);
        ui.insert(ACCENT_KEY.into(), Value::String("magenta".into()));
        assert_eq!(Choice::read(&ui), Choice::Cover, "an unknown value");
        assert_eq!(Choice::all().count(), ACCENTS.len() + 1);
        for choice in Choice::all() {
            assert_eq!(Choice::read(&choice.prefs()), choice, "{choice:?}");
            set(choice);
            assert_eq!(current(), choice);
        }
        assert_eq!(Choice::Cover.label(), "Dalla copertina");
        assert_eq!(Choice::Fixed(1).prefs().get(ACCENT_KEY), Some(&Value::String("violet".into())));
    }

    #[test]
    fn amoled_keeps_black_surfaces_and_changes_only_the_accent() {
        for (i, schemes) in table().iter().enumerate() {
            assert_eq!(schemes.amoled.background, m3::AMOLED.background);
            assert_eq!(schemes.amoled.surface, m3::AMOLED.surface);
            assert_eq!(i == 0, schemes.amoled.primary == m3::AMOLED.primary, "azure is the base");
        }
        set(Choice::Cover);
    }
}
