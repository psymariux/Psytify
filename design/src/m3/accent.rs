//! The fixed accent colours of «Impostazioni › Aspetto › Colore»: a seed each, from which the whole app
//! scheme is generated (`Scheme::from_seed`, TonalSpot) instead of the cover's. Both frontends read the
//! table from here; «Dalla copertina» (the default) and Android's «Dal sistema» are not seeds and live in
//! the frontends' preference values.

use super::scheme::{Brightness, SEED, Scheme, Variant};
use crate::tokens::color::Rgba;

/// One fixed colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accent {
    /// The value saved in `config.json`.
    pub key: &'static str,
    /// The name shown in Settings.
    pub label: &'static str,
    pub seed: Rgba,
}

impl Accent {
    /// The dark scheme of this accent (the apps are dark first).
    pub fn dark(self) -> Scheme {
        Scheme::from_seed(self.seed, Brightness::Dark, Variant::TonalSpot)
    }
}

/// In the order of the swatch row; the first is the app's own seed.
pub const ACCENTS: [Accent; 8] = [
    Accent { key: "azure", label: "Azzurro", seed: SEED },
    Accent { key: "violet", label: "Viola", seed: Rgba::rgb(0x9A, 0x7B, 0xEA) },
    Accent { key: "pink", label: "Rosa", seed: Rgba::rgb(0xE9, 0x6B, 0xA8) },
    Accent { key: "red", label: "Rosso", seed: Rgba::rgb(0xE5, 0x5B, 0x5B) },
    Accent { key: "orange", label: "Arancio", seed: Rgba::rgb(0xF0, 0x8A, 0x3C) },
    Accent { key: "yellow", label: "Giallo", seed: Rgba::rgb(0xE8, 0xC5, 0x3A) },
    Accent { key: "green", label: "Verde", seed: Rgba::rgb(0x62, 0xB8, 0x6A) },
    Accent { key: "mint", label: "Menta", seed: Rgba::rgb(0x4F, 0xD1, 0xB2) },
];

/// The accent saved under `key`.
pub fn by_key(key: &str) -> Option<Accent> {
    ACCENTS.into_iter().find(|accent| accent.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m3::DARK;

    #[test]
    fn keys_are_unique_and_azure_is_the_app_scheme() {
        for (i, a) in ACCENTS.iter().enumerate() {
            assert!(ACCENTS[i + 1..].iter().all(|b| b.key != a.key), "{}", a.key);
            assert_eq!(by_key(a.key), Some(*a));
        }
        assert_eq!(by_key("cover"), None);
        assert!(ACCENTS[0].dark() == DARK);
    }

    #[test]
    fn every_accent_has_its_own_primary() {
        for (i, a) in ACCENTS.iter().enumerate() {
            assert!(ACCENTS[i + 1..].iter().all(|b| b.dark().primary != a.dark().primary), "{}", a.key);
        }
    }
}
