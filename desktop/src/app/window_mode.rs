//! The window's own full-screen mode (the operating system's, not the stage), and the pure rules that keep it
//! reversible.
//!
//! Three things can put the window in full screen: F11 (or the title bar's button), the compositor (a window
//! manager shortcut) and the full-screen clip, which asks for it so the video really covers the screen. Whoever
//! entered it must be able to leave it: the clip leaves what it entered when it closes (Esc, F, V, the exit
//! button, a double click, the stage closing), but never a full screen that the listener chose before it.
//! Esc always walks back one step, the last one being the window itself.

/// Who put the window in full screen, as far as the app knows.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Fullscreen {
    /// The full-screen clip entered the OS full screen (so it leaves it again).
    by_clip: bool,
}

impl Fullscreen {
    /// The full-screen clip turned `on` or off while the window's state is `os_fullscreen`. `true` means the
    /// window must be toggled: into full screen when the clip needs it, out of it only when the clip had
    /// entered it.
    pub fn clip(&mut self, on: bool, os_fullscreen: bool) -> bool {
        if on {
            self.by_clip = !os_fullscreen;
            !os_fullscreen
        } else {
            let leave = self.by_clip && os_fullscreen;
            self.by_clip = false;
            leave
        }
    }

    /// The listener toggled the mode themselves (F11, the title bar button): the clip no longer owns it.
    pub fn chosen(&mut self) {
        self.by_clip = false;
    }
}

/// What Esc closes first, from the innermost layer to the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escape {
    /// The full-screen clip (back to the stage).
    Clip,
    /// The stage.
    Stage,
    /// The window's full screen.
    Window,
    /// Nothing is open that Esc closes.
    Nothing,
}

/// The layer Esc closes now.
pub fn escape(clip_full: bool, stage_open: bool, os_fullscreen: bool) -> Escape {
    if clip_full {
        Escape::Clip
    } else if stage_open {
        Escape::Stage
    } else if os_fullscreen {
        Escape::Window
    } else {
        Escape::Nothing
    }
}

/// The title bar goes away only while the clip fills a window that is in full screen: everywhere else the window
/// controls stay, and in plain full screen they carry the exit button.
pub fn hides_title_bar(clip_full: bool, os_fullscreen: bool) -> bool {
    clip_full && os_fullscreen
}

/// What the title bar's window button does and shows, from the window's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Not maximized: «Ingrandisci».
    Maximize,
    /// Maximized: «Ripristina» (back to a window).
    Restore,
    /// In full screen: «Esci dallo schermo intero».
    ExitFullscreen,
}

pub fn button(maximized: bool, fullscreen: bool) -> Button {
    if fullscreen {
        Button::ExitFullscreen
    } else if maximized {
        Button::Restore
    } else {
        Button::Maximize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clip_leaves_the_full_screen_it_entered() {
        let mut full = Fullscreen::default();
        assert!(full.clip(true, false), "windowed: the clip asks for the full screen");
        assert!(full.clip(false, true), "and gives it back when it closes");
        assert!(!full.clip(false, false), "nothing to leave twice");
    }

    #[test]
    fn the_clip_never_leaves_a_full_screen_the_listener_chose() {
        let mut full = Fullscreen::default();
        // F11 first, then the clip: the window is already in full screen.
        assert!(!full.clip(true, true));
        assert!(!full.clip(false, true), "the listener's full screen stays");

        // The clip entered it, then the listener took it over with F11 and the clip closes.
        assert!(full.clip(true, false));
        full.chosen();
        assert!(!full.clip(false, true));
    }

    #[test]
    fn a_full_screen_that_ended_by_itself_is_not_toggled_back_on() {
        let mut full = Fullscreen::default();
        assert!(full.clip(true, false));
        // The compositor already took the window out of full screen: closing the clip must not re-enter it.
        assert!(!full.clip(false, false));
    }

    #[test]
    fn escape_walks_back_one_layer_at_a_time() {
        assert_eq!(escape(true, true, true), Escape::Clip);
        assert_eq!(escape(false, true, true), Escape::Stage);
        assert_eq!(escape(false, false, true), Escape::Window);
        assert_eq!(escape(false, false, false), Escape::Nothing);
    }

    #[test]
    fn the_title_bar_hides_only_for_the_clip_in_full_screen() {
        assert!(hides_title_bar(true, true));
        assert!(!hides_title_bar(true, false));
        assert!(!hides_title_bar(false, true), "plain full screen keeps the exit button");
    }

    #[test]
    fn the_window_button_follows_the_window_state() {
        assert_eq!(button(false, false), Button::Maximize);
        assert_eq!(button(true, false), Button::Restore);
        assert_eq!(button(true, true), Button::ExitFullscreen);
        assert_eq!(button(false, true), Button::ExitFullscreen);
    }
}
