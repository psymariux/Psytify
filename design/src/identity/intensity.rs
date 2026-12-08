//! The three permanent visual intensity levels (design constitution, section 2). They are not themes:
//! they are three expressions of one design language, chosen by what the surface is for.

/// How loud a surface may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Intensity {
    /// Everyday functionality: minimal, calm, precise, extremely readable, subtle motion.
    Quiet,
    /// The default identity: editorial hierarchy, composed artwork, controlled asymmetry.
    Balanced,
    /// Listening experiences: atmospheric, emotional, experimental. Never in ordinary workflows.
    Expressive,
}

impl Intensity {
    pub const ALL: [Intensity; 3] = [Intensity::Quiet, Intensity::Balanced, Intensity::Expressive];

    /// The name used in the documentation and in design decisions.
    pub const fn name(self) -> &'static str {
        match self {
            Intensity::Quiet => "quiet",
            Intensity::Balanced => "balanced",
            Intensity::Expressive => "expressive",
        }
    }
}

/// The surfaces and experiences the constitution assigns to a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Settings,
    Search,
    Library,
    Queue,
    Forms,
    Account,
    SecondaryPanel,
    Home,
    Album,
    Artist,
    Playlist,
    Navigation,
    StandardPlayer,
    FullscreenPlayer,
    Companion,
    ArtworkTransition,
    Visualizer,
    ArtistIdentity,
}

impl Surface {
    /// The default intensity of this surface. Context may lower it (a Companion is Quiet inside Settings),
    /// but a Quiet surface is never raised to Expressive.
    pub const fn intensity(self) -> Intensity {
        match self {
            Surface::Settings
            | Surface::Search
            | Surface::Library
            | Surface::Queue
            | Surface::Forms
            | Surface::Account
            | Surface::SecondaryPanel => Intensity::Quiet,
            Surface::Home
            | Surface::Album
            | Surface::Artist
            | Surface::Playlist
            | Surface::Navigation
            | Surface::StandardPlayer => Intensity::Balanced,
            Surface::FullscreenPlayer
            | Surface::Companion
            | Surface::ArtworkTransition
            | Surface::Visualizer
            | Surface::ArtistIdentity => Intensity::Expressive,
        }
    }

    /// The intensity in a context that caps it: the lower of the surface's own level and `cap`.
    pub fn capped(self, cap: Intensity) -> Intensity {
        self.intensity().min(cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyday_screens_are_quiet() {
        for s in [Surface::Settings, Surface::Search, Surface::Library, Surface::Queue, Surface::Forms] {
            assert_eq!(s.intensity(), Intensity::Quiet);
        }
    }

    #[test]
    fn listening_experiences_are_expressive() {
        for s in [Surface::FullscreenPlayer, Surface::Companion, Surface::Visualizer] {
            assert_eq!(s.intensity(), Intensity::Expressive);
        }
    }

    #[test]
    fn a_cap_lowers_but_never_raises() {
        assert_eq!(Surface::Companion.capped(Intensity::Quiet), Intensity::Quiet);
        assert_eq!(Surface::Settings.capped(Intensity::Expressive), Intensity::Quiet);
    }
}
