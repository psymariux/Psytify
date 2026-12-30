//! The styles offered by the equalizer. The first twenty-two are the set of Apple's players (and, by name, of
//! Spotify), with the values as commonly published, rounded to half a decibel («Latina» is not in the table they
//! were checked against); the last eight are Psytify's own.

use super::BANDS;

/// Name shown in the interface and gain of each band in dB, from 31 Hz to 16 kHz.
pub const PRESETS: [(&str, [f32; BANDS]); 30] = [
    ("Piatto", [0.0; BANDS]),
    ("Acustica", [4.5, 4.5, 3.5, 1.0, 1.5, 1.5, 3.0, 3.5, 3.0, 1.5]),
    ("Più bassi", [5.5, 4.5, 3.5, 2.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Meno bassi", [-5.5, -4.5, -3.5, -2.5, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Più alti", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 3.5, 4.5, 5.5]),
    ("Meno alti", [0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.5, -3.5, -4.5, -5.5]),
    ("Voce", [-1.5, -3.0, -3.0, 1.5, 3.5, 3.5, 3.0, 1.5, 0.0, -1.5]),
    ("Parlato", [-3.5, -0.5, 0.0, 0.5, 3.5, 4.5, 5.0, 4.0, 2.5, 0.0]),
    ("Loudness", [6.0, 4.0, 0.0, 0.0, -2.0, 0.0, -1.0, -5.0, 5.0, 1.0]),
    ("Casse piccole", [5.5, 4.0, 3.5, 2.5, 1.0, 0.0, -1.0, -2.0, -3.5, -4.0]),
    ("Rock", [5.0, 4.0, 3.0, 1.5, -0.5, -1.0, 0.5, 2.5, 3.5, 4.5]),
    ("Pop", [-1.5, -1.0, 0.0, 2.0, 4.0, 4.0, 2.0, 0.0, -1.0, -1.5]),
    ("Hip-Hop", [5.0, 4.0, 1.5, 3.0, -1.0, -1.0, 1.5, -0.5, 2.0, 3.0]),
    ("R&B", [2.5, 7.0, 5.5, 1.5, -2.5, -1.5, 2.5, 3.0, 3.0, 3.5]),
    ("Dance", [3.5, 6.5, 5.0, 0.0, 2.0, 3.5, 5.0, 4.5, 3.5, 0.0]),
    ("Elettronica", [4.5, 4.0, 1.5, 0.0, -2.0, 2.0, 1.0, 1.5, 4.5, 5.0]),
    ("Profondo", [5.0, 3.5, 1.5, 1.0, 3.0, 2.5, 1.5, -2.0, -3.5, -4.5]),
    ("Jazz", [4.0, 3.0, 1.5, 2.0, -1.5, -1.5, 0.0, 1.5, 3.0, 3.5]),
    ("Classica", [4.5, 3.5, 3.0, 2.5, -1.5, -1.5, 0.0, 2.0, 3.0, 3.5]),
    ("Pianoforte", [3.0, 2.0, 0.0, 2.5, 3.0, 1.5, 3.5, 4.5, 3.0, 3.5]),
    ("Latina", [4.5, 3.0, 0.0, 0.0, -1.5, -1.5, -1.5, 0.0, 3.0, 4.5]),
    ("Lounge", [-3.0, -1.5, -0.5, 1.5, 4.0, 2.5, 0.0, -1.5, 2.0, 1.0]),
    ("Metal", [4.5, 4.0, 2.0, -1.0, -3.0, -1.5, 1.5, 4.0, 4.0, 3.0]),
    ("Techno", [5.0, 4.5, 2.0, -1.5, -2.5, 0.0, 2.0, 3.0, 4.0, 4.0]),
    ("Trap", [7.0, 6.0, 3.0, 0.0, -2.0, -1.0, 1.0, 2.0, 3.0, 3.0]),
    ("Reggaeton", [5.0, 6.0, 4.0, 1.0, -1.0, -0.5, 1.5, 2.0, 2.5, 3.0]),
    ("Reggae", [2.0, 3.0, 2.0, -1.5, -1.0, 0.0, 2.5, 2.5, 1.0, 0.5]),
    ("Lo-fi", [2.0, 3.0, 3.0, 2.0, 0.5, -0.5, -1.5, -3.0, -5.0, -7.0]),
    ("Cinema", [4.0, 3.5, 2.0, 0.0, -1.0, 1.0, 2.5, 3.0, 2.5, 2.0]),
    ("Notte", [-4.0, -3.0, -1.5, 0.5, 2.0, 2.5, 2.0, 0.5, -1.5, -3.0]),
];

/// The style whose curve these gains are, if any.
pub fn preset_index(gains: &[f32; BANDS]) -> Option<usize> {
    PRESETS.iter().position(|(_, preset)| preset == gains)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::eq::MAX_GAIN_DB;

    #[test]
    fn names_and_curves_are_all_different_and_in_range() {
        for (ix, (name, gains)) in PRESETS.iter().enumerate() {
            assert!(gains.iter().all(|g| g.abs() <= MAX_GAIN_DB), "{name}");
            assert_eq!(preset_index(gains), Some(ix), "{name} repeats a curve");
            assert!(PRESETS.iter().skip(ix + 1).all(|(other, _)| other != name), "{name} twice");
        }
    }
}
