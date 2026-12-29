//! What the desktop is made of (D-057, «Meridiana»): lacquer slabs and keys on a coloured table, cardboard sleeves,
//! one hard sun from the upper left. Lengths are in dp. Colours are in [`super::world`].

/// The big slabs: sidebar, lists, side panel, player bar.
pub const SLAB: f32 = 22.0;
/// Cards, menus, dialogs, fields.
pub const CARD: f32 = 16.0;
/// Keys: the buttons that go down when pressed.
pub const KEY: f32 = 14.0;
/// Rows and small things on a slab.
pub const ROW: f32 = 12.0;
/// A sleeve is cardboard: its corners are nearly square, at any size.
pub const SLEEVE: f32 = 4.0;

/// The lower edge of a slab, and of a key at rest. A pressed key keeps [`LIP_PRESSED`] of it.
pub const LIP: f32 = 4.0;
pub const LIP_PRESSED: f32 = 1.0;

/// How far a thing throws its shadow to the right. Taller things throw it farther.
pub const THROW_SLAB: f32 = 8.0;
pub const THROW_CARD: f32 = 6.0;
pub const THROW_KEY: f32 = 5.0;
/// The shadow falls this much of its throw downwards.
pub const LEAN: f32 = 0.72;

/// Between the slabs, and between them and the edge of the window.
pub const GAP: f32 = 14.0;

/// The record: its radius over the side of its sleeve, and the label's radius over the record's.
pub const RECORD: f32 = 0.485;
pub const LABEL: f32 = 0.40;
/// The first and the last groove, over the record's radius.
pub const GROOVE_OUT: f32 = 0.955;
pub const GROOVE_IN: f32 = 0.45;

/// The display face, for titles and for the labels of the big keys.
pub const DISPLAY_FACE: &str = "Gabarito";

/// One size of the display face: size and line height in dp, CSS weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub size: f32,
    pub line: f32,
    pub weight: u16,
}

const fn display(size: f32, line: f32, weight: u16) -> Display {
    Display { size, line, weight }
}

/// The largest title: a Home, a record, a song in full screen. It shrinks until it fits ([`Display::at`]).
pub const POSTER: Display = display(124.0, 106.0, 900);
/// The title of a page that is a tool: search, settings, downloads.
pub const PAGE: Display = display(40.0, 44.0, 900);
/// The title of a section.
pub const SECTION: Display = display(24.0, 30.0, 700);
/// A title inside a card or a panel, and the label of a big key.
pub const CARD_TITLE: Display = display(19.0, 24.0, 700);
/// The line being sung, in full screen and in the side panel, and the lines around it.
pub const SUNG: Display = display(40.0, 46.0, 900);
pub const SUNG_PANEL: Display = display(23.0, 30.0, 700);

pub const DISPLAYS: [Display; 6] = [POSTER, PAGE, SECTION, CARD_TITLE, SUNG, SUNG_PANEL];

impl Display {
    /// The same face at another size, with its line in proportion.
    #[must_use]
    pub const fn at(self, size: f32) -> Self {
        Self { size, line: self.line * size / self.size, weight: self.weight }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_grow_with_the_thing() {
        const { assert!(SLEEVE < ROW && ROW < KEY && KEY < CARD && CARD < SLAB) };
    }

    #[test]
    fn a_pressed_key_stays_above_the_table_and_tall_things_throw_farther() {
        const { assert!(LIP_PRESSED > 0.0 && LIP_PRESSED < LIP) };
        const { assert!(THROW_KEY < THROW_CARD && THROW_CARD < THROW_SLAB && THROW_SLAB < GAP) };
    }

    #[test]
    fn the_label_lies_inside_the_last_groove() {
        const { assert!(LABEL < GROOVE_IN && GROOVE_IN < GROOVE_OUT && GROOVE_OUT < 1.0) };
    }

    #[test]
    fn a_display_keeps_its_proportion() {
        for role in DISPLAYS {
            let half = role.at(role.size / 2.0);
            assert!((half.line - role.line / 2.0).abs() < 1e-3);
            assert!(role.line > role.size * 0.8 && (700..=900).contains(&role.weight));
        }
    }
}
