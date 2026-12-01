//! The system tray icon (Linux: StatusNotifierItem over D-Bus, `linux.rs`; Windows: `Shell_NotifyIconW`,
//! `windows.rs`). The tray is only the menu and the icon: it sends [`TrayEvent`]s on a channel that
//! `crate::life` awaits on GPUI's executor, and receives the [`Menu`] to show only when it changes (track
//! or play state, window shown or hidden). On other platforms there is no tray.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use psytify_core::snapshot::PlaybackView;
use psytify_design::sprite::{APP_ICON, Pixels, sheet, upscale_nearest};
use tokio::sync::mpsc::UnboundedSender;

/// What the tray asks the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// The tray can show the icon (`true`) or the host went away (`false`).
    Available(bool),
    /// Left click on the icon (Windows): show the window if hidden, hide it if shown.
    #[cfg_attr(not(windows), allow(dead_code))]
    Toggle,
    /// «Mostra Psytify», or SNI `activate`: show and bring to front.
    Show,
    /// «Nascondi».
    Hide,
    PlayPause,
    Next,
    Previous,
    /// «Esci»: quit for real, after the core has saved.
    Quit,
}

/// What the menu shows. Built from the playback view; compared before each update.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// «title — artist» of the current track, if any.
    pub track: Option<String>,
    pub playing: bool,
    pub window_shown: bool,
}

impl Menu {
    pub fn of(playback: &PlaybackView, window_shown: bool) -> Self {
        let track = playback
            .queue
            .current()
            .filter(|_| playback.is_active())
            .map(|track| format!("{} — {}", track.title, track.artist.name));
        Self { track, playing: playback.is_playing(), window_shown }
    }

    /// The first, disabled row.
    pub fn track_label(&self) -> &str {
        self.track.as_deref().unwrap_or("Niente in riproduzione")
    }

    pub fn play_label(&self) -> &'static str {
        if self.playing { "Pausa" } else { "Play" }
    }

    pub fn window_label(&self) -> &'static str {
        if self.window_shown { "Nascondi" } else { "Mostra Psytify" }
    }

    /// The event of the show/hide row.
    pub fn window_event(&self) -> TrayEvent {
        if self.window_shown { TrayEvent::Hide } else { TrayEvent::Show }
    }

    /// The icon's tooltip.
    pub fn tooltip(&self) -> String {
        match &self.track {
            Some(track) => format!("Psytify · {track}"),
            None => "Psytify".to_owned(),
        }
    }
}

/// The running tray, on the platforms that have one.
pub struct Tray {
    #[cfg(target_os = "linux")]
    inner: linux::Backend,
    #[cfg(windows)]
    inner: windows::Backend,
}

impl Tray {
    /// Starts the tray in the background. `None` where there is no tray at all; where there is one, the
    /// icon is really up only after [`TrayEvent::Available`]`(true)`.
    #[allow(unused_variables)]
    pub fn start(menu: Menu, events: UnboundedSender<TrayEvent>, cx: &gpui::App) -> Option<Self> {
        #[cfg(target_os = "linux")]
        return Some(Self { inner: linux::Backend::start(menu, events, cx) });
        #[cfg(windows)]
        return windows::Backend::start(menu, events).map(|inner| Self { inner });
        #[cfg(not(any(target_os = "linux", windows)))]
        None
    }

    pub fn set(&self, menu: Menu) {
        self.inner.set(menu);
    }

    /// Removes the icon now (before the process ends).
    pub fn shutdown(&self) {
        self.inner.shutdown();
    }
}

/// Nastro's face (sprite `app_icon`, 16 x 16) at `side` x `side` pixels: enlarged by the largest whole factor
/// that fits and centred on transparency. Non-premultiplied RGBA8.
pub fn icon(side: u32) -> Option<Pixels> {
    let sprite = sheet().ok()?.get(APP_ICON)?;
    let frame = sprite.frame(0)?;
    let factor = (side / frame.width.max(1)).max(1);
    let art = upscale_nearest(frame, factor);
    if art.width > side || art.height > side {
        return None;
    }
    let (x0, y0) = ((side - art.width) / 2, (side - art.height) / 2);
    let mut rgba = vec![0u8; (side * side * 4) as usize];
    let row = (art.width * 4) as usize;
    for y in 0..art.height {
        let from = (y * art.width * 4) as usize;
        let to = (((y0 + y) * side + x0) * 4) as usize;
        rgba[to..to + row].copy_from_slice(&art.rgba[from..from + row]);
    }
    Some(Pixels { width: side, height: side, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_says_what_plays_and_what_the_rows_do() {
        let idle = Menu::default();
        assert_eq!(idle.track_label(), "Niente in riproduzione");
        assert_eq!(idle.play_label(), "Play");
        assert_eq!(idle.window_label(), "Mostra Psytify");
        assert_eq!(idle.window_event(), TrayEvent::Show);
        assert_eq!(idle.tooltip(), "Psytify");
        let playing = Menu { track: Some("Marea — Nastro".to_owned()), playing: true, window_shown: true };
        assert_eq!(playing.track_label(), "Marea — Nastro");
        assert_eq!(playing.play_label(), "Pausa");
        assert_eq!(playing.window_label(), "Nascondi");
        assert_eq!(playing.window_event(), TrayEvent::Hide);
        assert_eq!(playing.tooltip(), "Psytify · Marea — Nastro");
    }

    #[test]
    fn an_empty_playback_has_no_track() {
        let menu = Menu::of(&PlaybackView::default(), true);
        assert_eq!(menu, Menu { track: None, playing: false, window_shown: true });
    }

    #[test]
    fn the_icon_is_whole_pixels_centred_in_each_size() {
        for side in [16, 22, 32, 48] {
            let pixels = icon(side).unwrap();
            assert_eq!((pixels.width, pixels.height), (side, side));
            assert_eq!(pixels.rgba.len(), (side * side * 4) as usize);
            assert!(pixels.rgba.chunks(4).any(|px| px[3] == 255), "{side}");
        }
        // 22 px: the 16 px face with a 3 px transparent border.
        let (face, padded) = (icon(16).unwrap(), icon(22).unwrap());
        for y in 0..22u32 {
            for x in 0..22u32 {
                let at = ((y * 22 + x) * 4) as usize;
                let inside = (3..19).contains(&x) && (3..19).contains(&y);
                let want = if inside { ((y - 3) * 16 + (x - 3)) as usize * 4 } else { usize::MAX };
                if want == usize::MAX {
                    assert_eq!(padded.rgba[at + 3], 0, "{x},{y}");
                } else {
                    assert_eq!(padded.rgba[at..at + 4], face.rgba[want..want + 4], "{x},{y}");
                }
            }
        }
    }
}
