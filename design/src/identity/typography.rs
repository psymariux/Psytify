//! Semantic type roles (design constitution, section 4). The direction is Geist Sans for text, Geist Mono
//! selectively for metadata and numbers, Noto Sans JP for Japanese glyphs. Sizes are in logical pixels
//! and are the exploration ranges of the constitution with one default each; the final values are
//! confirmed against real GPUI rendering in restyle phase 1.
//!
//! Status: the fonts are not bundled yet. `design/assets/fonts` still holds Inter, Poppins, Space Mono
//! and Departure Mono, and the app renders with those until the Geist files pass the checks listed in
//! the constitution (licence, GPUI rendering, glyph coverage, Japanese fallback).

/// Font families by the name a text system looks up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    GeistSans,
    GeistMono,
    NotoSansJp,
}

impl Family {
    pub const fn name(self) -> &'static str {
        match self {
            Family::GeistSans => "Geist",
            Family::GeistMono => "Geist Mono",
            Family::NotoSansJp => "Noto Sans JP",
        }
    }
}

/// One semantic role.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Role {
    pub name: &'static str,
    pub family: Family,
    pub min_size: f32,
    pub max_size: f32,
    pub size: f32,
    pub weight: u16,
}

const fn role(
    name: &'static str,
    family: Family,
    min_size: f32,
    max_size: f32,
    size: f32,
    weight: u16,
) -> Role {
    Role { name, family, min_size, max_size, size, weight }
}

pub const DISPLAY: Role = role("display", Family::GeistSans, 32.0, 40.0, 36.0, 600);
pub const PAGE_TITLE: Role = role("page-title", Family::GeistSans, 25.0, 28.0, 26.0, 600);
pub const SECTION_TITLE: Role = role("section-title", Family::GeistSans, 18.0, 20.0, 18.0, 600);
pub const TRACK_TITLE: Role = role("track-title", Family::GeistSans, 14.0, 15.0, 14.0, 500);
pub const BODY: Role = role("body", Family::GeistSans, 14.0, 14.0, 14.0, 400);
pub const SECONDARY_BODY: Role = role("secondary-body", Family::GeistSans, 12.0, 13.0, 13.0, 400);
pub const METADATA: Role = role("metadata", Family::GeistMono, 11.0, 12.0, 11.0, 400);
pub const NUMERIC: Role = role("numeric", Family::GeistMono, 11.0, 13.0, 12.0, 400);
/// Japanese text takes the weight and size of the role it appears in; only the family changes.
pub const JAPANESE_FALLBACK: Role = role("japanese-fallback", Family::NotoSansJp, 11.0, 40.0, 14.0, 400);

pub const ALL: [Role; 9] = [
    DISPLAY,
    PAGE_TITLE,
    SECTION_TITLE,
    TRACK_TITLE,
    BODY,
    SECONDARY_BODY,
    METADATA,
    NUMERIC,
    JAPANESE_FALLBACK,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_sit_inside_their_range() {
        for r in ALL {
            assert!(r.min_size <= r.size && r.size <= r.max_size, "{}", r.name);
        }
    }

    #[test]
    fn monospace_is_reserved_for_metadata_and_numbers() {
        for r in ALL {
            if r.family == Family::GeistMono {
                assert!(r.name == "metadata" || r.name == "numeric", "{}", r.name);
            }
        }
    }

    #[test]
    fn hierarchy_descends() {
        // Compile-time: the scale cannot be edited into an inverted hierarchy.
        const {
            assert!(DISPLAY.size > PAGE_TITLE.size && PAGE_TITLE.size > SECTION_TITLE.size);
            assert!(SECTION_TITLE.size > TRACK_TITLE.size && TRACK_TITLE.size >= BODY.size);
        }
    }
}
