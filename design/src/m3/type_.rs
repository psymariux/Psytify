//! The type scale of the reference design (`ui/theme/Typo.kt`). the reference design loads only `poppins_medium` as the family,
//! so every weight is drawn from Poppins Medium (Compose synthesises the bold of 600 and 700). Psytify
//! ships the real Poppins Bold too, which a frontend without synthetic bold (GPUI) uses for weight >= 600.
//! Space Mono is used for monospaced labels (app log, receipts).

/// Font families, by their family names inside the font files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Poppins,
    SpaceMono,
}

impl Family {
    /// The family name a text system looks up.
    pub const fn name(self) -> &'static str {
        match self {
            Family::Poppins => "Poppins",
            Family::SpaceMono => "Space Mono",
        }
    }

    /// Natural line height over size (hhea ascent - descent, units per em 1000): what Compose uses when
    /// a style sets no line height, as the reference design's styles do.
    pub const fn line_factor(self) -> f32 {
        match self {
            Family::Poppins => 1.4,
            Family::SpaceMono => 1.481,
        }
    }
}

/// Which colour a role takes by default (`Typo.kt`): titles `on_background`, the rest
/// `on_surface_variant` (immersive screens: white and `#A8A8A8`, `color::IMMERSIVE_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Title,
    Body,
}

/// One type role: size in sp, CSS weight, natural line height in sp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextRole {
    pub family: Family,
    pub size: f32,
    pub weight: u16,
    pub line_height: f32,
    pub tone: Tone,
}

const fn poppins(size: f32, weight: u16, tone: Tone) -> TextRole {
    TextRole {
        family: Family::Poppins,
        size,
        weight,
        line_height: size * Family::Poppins.line_factor(),
        tone,
    }
}

pub const NORMAL: u16 = 400;
pub const MEDIUM: u16 = 500;
pub const SEMI_BOLD: u16 = 600;
pub const BOLD: u16 = 700;

// Names follow Material's `Typography`.
pub const TITLE_SMALL: TextRole = poppins(13.0, SEMI_BOLD, Tone::Title);
pub const TITLE_MEDIUM: TextRole = poppins(18.0, SEMI_BOLD, Tone::Title);
pub const TITLE_LARGE: TextRole = poppins(25.0, BOLD, Tone::Title);
pub const BODY_SMALL: TextRole = poppins(11.0, NORMAL, Tone::Body);
pub const BODY_MEDIUM: TextRole = poppins(13.0, NORMAL, Tone::Body);
pub const BODY_LARGE: TextRole = poppins(18.0, NORMAL, Tone::Body);
pub const DISPLAY_LARGE: TextRole = poppins(20.0, NORMAL, Tone::Body);
pub const HEADLINE_MEDIUM: TextRole = poppins(20.0, BOLD, Tone::Body);
pub const HEADLINE_LARGE: TextRole = poppins(23.0, BOLD, Tone::Body);
pub const LABEL_MEDIUM: TextRole = poppins(16.0, BOLD, Tone::Body);
pub const LABEL_SMALL: TextRole = poppins(14.0, SEMI_BOLD, Tone::Body);

/// Monospaced label (app log, receipts): Space Mono Regular at body size.
pub const MONO: TextRole = TextRole {
    family: Family::SpaceMono,
    size: 13.0,
    weight: NORMAL,
    line_height: 13.0 * 1.481,
    tone: Tone::Body,
};

/// Every role with its Material name, for generators.
pub const ALL: [(&str, TextRole); 12] = [
    ("titleSmall", TITLE_SMALL),
    ("titleMedium", TITLE_MEDIUM),
    ("titleLarge", TITLE_LARGE),
    ("bodySmall", BODY_SMALL),
    ("bodyMedium", BODY_MEDIUM),
    ("bodyLarge", BODY_LARGE),
    ("displayLarge", DISPLAY_LARGE),
    ("headlineMedium", HEADLINE_MEDIUM),
    ("headlineLarge", HEADLINE_LARGE),
    ("labelMedium", LABEL_MEDIUM),
    ("labelSmall", LABEL_SMALL),
    ("mono", MONO),
];
