//! The interface style (Impostazioni › Aspetto › Stile): «Moonlit» (the default, the identity's soft black) and
//! «AMOLED». One for the process, read at draw time by `theme` (the scheme, the panels), so no component is forked
//! per style. The saved key of Moonlit is still `material` (its name before D-017), so old configs keep it; a saved
//! «liquid-glass» (the retired Glass style, D-014) reads as Moonlit.
//!
//! It is a frontend preference in `config.json` (`SettingsCmd::SaveUiPrefs`, key [`STYLE_KEY`]), applied live
//! by [`follow_style`]: a change redraws every window once (`App::refresh_windows`), nothing per frame.

use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{App, Entity};
use serde_json::{Map, Value};

use crate::core_model::{Changed, CoreModel};

/// The key in `config.json` (among the frontends' keys).
pub const STYLE_KEY: &str = "style";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// The Moonlit identity (D-017): the soft black page, surfaces a step above it.
    #[default]
    Moonlit,
    /// True black under the surfaces (OLED screens).
    Amoled,
}

impl Style {
    /// In the menu order.
    pub const ALL: [Self; 2] = [Self::Moonlit, Self::Amoled];

    fn key(self) -> &'static str {
        match self {
            // The key from before D-017: kept so a saved choice still reads.
            Self::Moonlit => "material",
            Self::Amoled => "amoled",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Moonlit => "Moonlit",
            Self::Amoled => "AMOLED",
        }
    }

    /// The row's explanation.
    pub fn detail(self) -> &'static str {
        match self {
            Self::Moonlit => "Nero morbido e superfici tenui: l'identità di Psytify.",
            Self::Amoled => "Nero vero: consuma meno sugli schermi OLED.",
        }
    }

    /// The saved style, «Moonlit» when missing or unknown.
    pub fn read(ui: &Map<String, Value>) -> Self {
        ui.get(STYLE_KEY)
            .and_then(Value::as_str)
            .and_then(|key| Self::ALL.into_iter().find(|style| style.key() == key))
            .unwrap_or_default()
    }

    /// The keys to save for this choice.
    pub fn prefs(self) -> Map<String, Value> {
        let mut prefs = Map::new();
        prefs.insert(STYLE_KEY.to_owned(), Value::String(self.key().to_owned()));
        prefs
    }

    fn index(self) -> u8 {
        match self {
            Self::Moonlit => 0,
            Self::Amoled => 1,
        }
    }
}

#[cfg(not(test))]
static STYLE: AtomicU8 = AtomicU8::new(0);

// Tests run in parallel threads: each keeps its own choice, so one test changing it cannot repaint another's
// expectations.
#[cfg(test)]
thread_local! {
    static STYLE: AtomicU8 = const { AtomicU8::new(0) };
}

#[cfg(not(test))]
fn style_load() -> u8 {
    STYLE.load(Ordering::Relaxed)
}

#[cfg(test)]
fn style_load() -> u8 {
    STYLE.with(|cell| cell.load(Ordering::Relaxed))
}

#[cfg(not(test))]
fn style_swap(value: u8) -> u8 {
    STYLE.swap(value, Ordering::Relaxed)
}

#[cfg(test)]
fn style_swap(value: u8) -> u8 {
    STYLE.with(|cell| cell.swap(value, Ordering::Relaxed))
}

/// The style in effect.
pub fn current() -> Style {
    match style_load() {
        1 => Style::Amoled,
        _ => Style::Moonlit,
    }
}

/// Sets the style; `true` if it changed.
pub fn set(style: Style) -> bool {
    style_swap(style.index()) != style.index()
}

/// Applies `style` to the whole app: every window redraws once, the cached views included.
pub fn apply(style: Style, cx: &mut App) {
    if set(style) {
        cx.refresh_windows();
    }
}

/// The saved style before the first draw, then live at every publication of the settings.
pub fn follow_style(core: &Entity<CoreModel>, cx: &mut App) {
    set(Style::read(&core.read(cx).snapshot().settings.ui));
    cx.subscribe(core, |core, changed: &Changed, cx| {
        if changed.settings {
            let style = Style::read(&core.read(cx).snapshot().settings.ui);
            apply(style, cx);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_style_is_read_from_its_key_and_material_is_the_default() {
        let mut ui = Map::new();
        assert_eq!(Style::read(&ui), Style::Moonlit);
        ui.insert(STYLE_KEY.into(), Value::String("vetro".into()));
        assert_eq!(Style::read(&ui), Style::Moonlit, "an unknown value");
        for style in Style::ALL {
            assert_eq!(Style::read(&style.prefs()), style, "{style:?} round-trips");
        }
        assert_eq!(Style::Amoled.prefs().get(STYLE_KEY), Some(&Value::String("amoled".into())));
    }

    #[test]
    fn a_saved_liquid_glass_reads_as_material() {
        let mut ui = Map::new();
        ui.insert(STYLE_KEY.into(), Value::String("liquid-glass".into()));
        assert_eq!(Style::read(&ui), Style::Moonlit, "the retired Glass style");
        assert_eq!(Style::ALL.len(), 2, "Moonlit and AMOLED only");
    }
}
