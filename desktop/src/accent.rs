//! The accent colour (Impostazioni › Aspetto › Colore): «Psytify» (the default, the fixed identity scheme) or
//! one of the other fixed colours of `psytify_design::m3::accent`, from which the whole app scheme is
//! generated. The artwork tints nothing here: its colour belongs to the stage alone (D-015).
//!
//! A frontend preference in `config.json` (`SettingsCmd::SaveUiPrefs`, key [`ACCENT_KEY`]) applied live by
//! [`follow_accent`]: a change redraws every window once. The schemes of every accent and style are built
//! once, on first use, never per draw.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{App, Entity};
use psytify_design::m3::Scheme;
use psytify_design::m3::accent::{ACCENTS, Accent};
use serde_json::{Map, Value};

use crate::core_model::{Changed, CoreModel};
use crate::style::Style;

/// The key in `config.json` (among the frontends' keys).
pub const ACCENT_KEY: &str = "accent";

/// «Colore»: the fixed colour at an index of [`ACCENTS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choice(u8);

impl Choice {
    /// In the swatch order of [`ACCENTS`]: «Psytify» first.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..ACCENTS.len() as u8).map(Self)
    }

    pub fn accent(self) -> Accent {
        ACCENTS.get(usize::from(self.0)).copied().unwrap_or(ACCENTS[0])
    }

    /// The index into [`ACCENTS`].
    pub fn index(self) -> u8 {
        self.0
    }

    pub fn label(self) -> &'static str {
        self.accent().label
    }

    fn key(self) -> &'static str {
        self.accent().key
    }

    /// The saved choice, «Psytify» when missing or unknown. A saved «cover» (the retired «Dalla copertina»,
    /// D-015) is unknown too: the artwork never colours the app, only the stage.
    pub fn read(ui: &Map<String, Value>) -> Self {
        ui.get(ACCENT_KEY)
            .and_then(Value::as_str)
            .and_then(|key| ACCENTS.iter().position(|accent| accent.key == key))
            .map_or(Self::default(), |i| Self(i as u8))
    }

    /// The keys to save for this choice.
    pub fn prefs(self) -> Map<String, Value> {
        let mut prefs = Map::new();
        prefs.insert(ACCENT_KEY.to_owned(), Value::String(self.key().to_owned()));
        prefs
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

/// Sets the choice; `true` if it changed.
pub fn set(choice: Choice) -> bool {
    current_swap(choice.0) != choice.0
}

/// Applies `choice` to the whole app: every window redraws once, the cached views included.
pub fn apply(choice: Choice, cx: &mut App) {
    if set(choice) {
        cx.refresh_windows();
    }
}

/// The dark and AMOLED schemes of one accent.
struct Schemes {
    dark: Scheme,
    amoled: Scheme,
}

fn table() -> &'static [Schemes] {
    static TABLE: OnceLock<Vec<Schemes>> = OnceLock::new();
    TABLE.get_or_init(|| {
        ACCENTS
            .iter()
            .map(|accent| {
                let dark = accent.dark();
                Schemes { amoled: dark.amoled(), dark }
            })
            .collect()
    })
}

/// The colour a swatch shows for the accent `i`: its scheme's primary, as the app will draw it.
pub fn swatch(i: u8) -> Option<psytify_design::tokens::color::Rgba> {
    table().get(usize::from(i)).map(|schemes| schemes.dark.primary)
}

/// The app scheme for `style`: the chosen accent's.
pub fn scheme(style: Style) -> &'static Scheme {
    let schemes = table().get(usize::from(current_load())).unwrap_or(&table()[0]);
    match style {
        Style::Material => &schemes.dark,
        Style::Amoled => &schemes.amoled,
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
    use psytify_design::m3;

    use super::*;

    #[test]
    fn the_choice_round_trips_and_psytify_is_the_default() {
        let mut ui = Map::new();
        assert_eq!(Choice::read(&ui), Choice(0));
        assert_eq!(Choice::default(), Choice(0));
        assert_eq!(current_load(), 0, "the choice in effect before any is saved");
        assert_eq!(ACCENTS[0].key, "psytify");
        ui.insert(ACCENT_KEY.into(), Value::String("magenta".into()));
        assert_eq!(Choice::read(&ui), Choice(0), "an unknown value");
        assert_eq!(Choice::all().count(), ACCENTS.len());
        for choice in Choice::all() {
            assert_eq!(Choice::read(&choice.prefs()), choice, "{choice:?}");
            set(choice);
            assert_eq!(current_load(), choice.index());
        }
        assert_eq!(Choice(0).label(), "Psytify");
        assert_eq!(Choice(2).prefs().get(ACCENT_KEY), Some(&Value::String("violet".into())));
        set(Choice(0));
    }

    #[test]
    fn a_saved_cover_reads_as_psytify() {
        let mut ui = Map::new();
        ui.insert(ACCENT_KEY.into(), Value::String("cover".into()));
        assert_eq!(Choice::read(&ui), Choice(0), "the retired «Dalla copertina»");
        assert!(Choice::all().all(|choice| choice.key() != "cover"), "no swatch for it");
    }

    #[test]
    fn amoled_keeps_black_surfaces_and_changes_only_the_accent() {
        for (i, schemes) in table().iter().enumerate() {
            assert_eq!(schemes.amoled.background, m3::AMOLED.background);
            assert_eq!(schemes.amoled.surface, m3::AMOLED.surface);
            assert_eq!(i == 1, schemes.amoled.primary == m3::AMOLED.primary, "azure is the seed base");
        }
    }
}
