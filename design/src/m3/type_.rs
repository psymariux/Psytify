//! The type scale of the reference design (`ui/theme/Typo.kt`), set in Geist (D-012 in
//! `docs/design/design-decisions.md`). Psytify ships Geist Regular, Medium and SemiBold, so every frontend
//! draws real weights: GPUI does not synthesise bold, and Compose matches 700 to SemiBold without
//! synthesis. Geist Mono is used for monospaced labels (app log, receipts, times).

/// Font families, by their family names inside the font files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Geist,
    GeistMono,
}

impl Family {
    /// The family name a text system looks up.
    pub const fn name(self) -> &'static str {
        match self {
            Family::Geist => "Geist",
            Family::GeistMono => "Geist Mono",
        }
    }

    /// Natural line height over size (hhea ascent - descent + line gap, units per em 1000): what Compose
    /// uses when a style sets no line height, as the reference design's styles do.
    pub const fn line_factor(self) -> f32 {
        match self {
            Family::Geist => 1.3,
            Family::GeistMono => 1.3,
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

const fn geist(size: f32, weight: u16, tone: Tone) -> TextRole {
    TextRole { family: Family::Geist, size, weight, line_height: size * Family::Geist.line_factor(), tone }
}

pub const NORMAL: u16 = 400;
pub const MEDIUM: u16 = 500;
pub const SEMI_BOLD: u16 = 600;
pub const BOLD: u16 = 700;

// Names follow Material's `Typography`.
pub const TITLE_SMALL: TextRole = geist(13.0, SEMI_BOLD, Tone::Title);
pub const TITLE_MEDIUM: TextRole = geist(18.0, SEMI_BOLD, Tone::Title);
pub const TITLE_LARGE: TextRole = geist(25.0, BOLD, Tone::Title);
pub const BODY_SMALL: TextRole = geist(11.0, NORMAL, Tone::Body);
pub const BODY_MEDIUM: TextRole = geist(13.0, NORMAL, Tone::Body);
pub const BODY_LARGE: TextRole = geist(18.0, NORMAL, Tone::Body);
pub const DISPLAY_LARGE: TextRole = geist(20.0, NORMAL, Tone::Body);
pub const HEADLINE_MEDIUM: TextRole = geist(20.0, BOLD, Tone::Body);
pub const HEADLINE_LARGE: TextRole = geist(23.0, BOLD, Tone::Body);
pub const LABEL_MEDIUM: TextRole = geist(16.0, BOLD, Tone::Body);
pub const LABEL_SMALL: TextRole = geist(14.0, SEMI_BOLD, Tone::Body);

/// Monospaced label (app log, receipts): Geist Mono Regular at body size.
pub const MONO: TextRole = TextRole {
    family: Family::GeistMono,
    size: 13.0,
    weight: NORMAL,
    line_height: 13.0 * Family::GeistMono.line_factor(),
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
