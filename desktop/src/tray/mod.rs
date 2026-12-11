//! The system tray icon (Linux: StatusNotifierItem over D-Bus, `linux.rs`; Windows: `Shell_NotifyIconW`,
//! `windows.rs`). The tray is only the menu and the icon: it sends [`TrayEvent`]s on a channel that
//! `crate::life` awaits on GPUI's executor, and receives the [`Menu`] to show only when it changes (track
//! or play state, window shown or hidden). On other platforms there is no tray.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use psytify_core::snapshot::PlaybackView;
use psytify_design::sprite::Pixels;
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

/// The Kiku app icon (D-018) at fixed tray sizes, rasterised from `design/assets/brand/psytify-icon-small.svg`
/// (below 32 px) and `psytify-icon.svg` with `design/tools/rasterize.js` (see `design/assets/brand/LOGO.md`).
const TRAY_PNGS: [(u32, &[u8]); 8] = [
    (16, include_bytes!("../../../design/assets/icons/tray/psytify-16.png")),
    (20, include_bytes!("../../../design/assets/icons/tray/psytify-20.png")),
    (22, include_bytes!("../../../design/assets/icons/tray/psytify-22.png")),
    (24, include_bytes!("../../../design/assets/icons/tray/psytify-24.png")),
    (32, include_bytes!("../../../design/assets/icons/tray/psytify-32.png")),
    (40, include_bytes!("../../../design/assets/icons/tray/psytify-40.png")),
    (48, include_bytes!("../../../design/assets/icons/tray/psytify-48.png")),
    (64, include_bytes!("../../../design/assets/icons/tray/psytify-64.png")),
];

/// The app icon at `side` x `side` pixels: the drawing made for that size, or the next larger one scaled down
/// (the largest one for bigger sides). Non-premultiplied RGBA8.
pub fn icon(side: u32) -> Option<Pixels> {
    if side == 0 {
        return None;
    }
    let (size, bytes) = TRAY_PNGS.iter().find(|(size, _)| *size >= side).or(TRAY_PNGS.last())?;
    let art = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.into_rgba8();
    let art = if *size == side {
        art
    } else {
        image::imageops::resize(&art, side, side, image::imageops::FilterType::Lanczos3)
    };
    Some(Pixels { width: side, height: side, rgba: art.into_raw() })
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
    fn the_icon_is_the_kiku_drawing_at_each_size() {
        for side in [16, 20, 22, 24, 32, 40, 48, 64, 96] {
            let pixels = icon(side).unwrap();
            assert_eq!((pixels.width, pixels.height), (side, side));
            assert_eq!(pixels.rgba.len(), (side * side * 4) as usize);
            // The rounded square: its corner is transparent, its middle opaque.
            assert!(pixels.rgba[3] < 16, "{side}: corner");
            let mid = (((side / 2) * side + side / 2) * 4 + 3) as usize;
            assert_eq!(pixels.rgba[mid], 255, "{side}: middle");
        }
        assert!(icon(0).is_none());
    }
}
