//! The app's lifetime: the main window, closing to the system tray and quitting. GPUI cannot hide a window
//! (`App::hide` does nothing on Linux and Windows), so «Nascondi» closes the window and keeps the core and the
//! tray running; «Mostra Psytify» opens a new window on the same core (the page starts again from Home, the
//! music and the queue go on). A hidden app draws nothing and holds no GPU surface.
//!
//! Closing the window (title bar or window manager) hides it when the tray is up and the preference
//! [`CLOSE_TO_TRAY_KEY`] is on (the default); otherwise, and with «Esci» or Ctrl+Q, it quits after the core has
//! saved. If the tray host goes away while the window is hidden, the window comes back.

use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, Entity, Global, Subscription, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowHandle, WindowOptions, px, size,
};
use psytify_core::command::PlaybackCmd;
use psytify_design::tokens::size::{WINDOW_MIN_H, WINDOW_MIN_W};
use serde_json::{Map, Value};
use tokio::sync::mpsc::unbounded_channel;

use crate::app::{Launch, Shell};
use crate::core_model::{Changed, CoreModel};
use crate::tray::{Menu, Tray, TrayEvent};

/// The «Chiudi nella barra di sistema» preference among the frontends' keys: a boolean, on when missing.
pub const CLOSE_TO_TRAY_KEY: &str = "close_to_tray";
pub const CLICK_SOUND_KEY: &str = "click_sound";

/// How long quitting waits for the core to write `config.json`.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

/// The saved «Chiudi nella barra di sistema» (on by default).
pub fn close_to_tray(ui: &Map<String, Value>) -> bool {
    ui.get(CLOSE_TO_TRAY_KEY).and_then(Value::as_bool).unwrap_or(true)
}

/// The keys to save for that choice.
pub fn close_to_tray_prefs(on: bool) -> Map<String, Value> {
    let mut prefs = Map::new();
    prefs.insert(CLOSE_TO_TRAY_KEY.to_owned(), Value::Bool(on));
    prefs
}

/// The press sound, on unless turned off.
pub fn click_sound(ui: &Map<String, Value>) -> bool {
    ui.get(CLICK_SOUND_KEY).and_then(Value::as_bool).unwrap_or(true)
}

pub fn click_sound_prefs(on: bool) -> Map<String, Value> {
    let mut prefs = Map::new();
    prefs.insert(CLICK_SOUND_KEY.to_owned(), Value::Bool(on));
    prefs
}

pub fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(
        None,
        size(px(psytify_design::m3::space::WINDOW_W), px(psytify_design::m3::space::WINDOW_H)),
        cx,
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Opaque,
        window_min_size: Some(size(px(WINDOW_MIN_W), px(WINDOW_MIN_H))),
        // The Wayland `app_id` (and the X11 class) matches `desktop/psytify.desktop` (`StartupWMClass`):
        // so the menu and the taskbar pair the icon with the window.
        app_id: Some("psytify".to_owned()),
        // Without focus GPUI draws at most every 33 ms (its default): with X11's 16 ms step a
        // video at 30 fps showed 20.8 per second while working in another window (BACKLOG 44).
        // Here every redraw comes from a timer or from data that changes, never from a per-frame loop, so
        // without a limit a still window stays still and an animating one runs at the pace of its content
        // (docs/PERFORMANCE.md, «QA 1»).
        inactive_frame_interval: None,
        ..WindowOptions::default()
    }
}

pub struct Life {
    core: Entity<CoreModel>,
    window: Option<WindowHandle<Shell>>,
    tray: Option<Tray>,
    /// The tray host shows our icon.
    tray_up: bool,
    /// The menu last given to the tray.
    menu: Menu,
    quitting: bool,
    _subscriptions: [Subscription; 2],
}

impl Global for Life {}

/// Starts the tray and opens the main window with `launch`.
pub fn install(core: Entity<CoreModel>, launch: Launch, cx: &mut App) -> gpui::Result<()> {
    let (events, mut next) = unbounded_channel();
    let menu = Menu::of(&core.read(cx).snapshot().playback, true);
    let tray = Tray::start(menu.clone(), events, cx);
    let changes = cx.subscribe(&core, |_, changed: &Changed, cx| {
        if changed.playback {
            refresh_menu(cx);
        }
    });
    // Safety net for the quits that do not go through `quit` (the system ending the app): GPUI waits for
    // this future only briefly (`SHUTDOWN_TIMEOUT`), usually enough for the save.
    let on_quit = cx.on_app_quit(|cx| {
        let done = cx
            .try_global::<Life>()
            .map(|life| life.core.clone())
            .and_then(|core| core.update(cx, |core, _| core.begin_shutdown()));
        async move {
            if let Some(done) = done {
                let _ = done.await;
            }
        }
    });
    cx.set_global(Life {
        core,
        window: None,
        tray,
        tray_up: false,
        menu,
        quitting: false,
        _subscriptions: [changes, on_quit],
    });
    cx.spawn(async move |cx| {
        while let Some(event) = next.recv().await {
            cx.update(|cx| on_tray(event, cx));
        }
    })
    .detach();
    open(launch, cx)
}

/// After the last window closed: the app goes on only while hidden in the tray.
pub fn keeps_running(cx: &App) -> bool {
    cx.try_global::<Life>().is_some_and(|life| life.window.is_none() && !life.quitting)
}

/// The title bar's close button and the window manager's close.
pub fn close(window: &mut gpui::Window, cx: &mut App) {
    let Some(life) = cx.try_global::<Life>() else { return };
    let to_tray = life.tray_up && close_to_tray(&life.core.read(cx).snapshot().settings.ui);
    if to_tray {
        forget_window(cx);
        window.remove_window();
    } else {
        quit(cx);
    }
}

/// «Esci», Ctrl+Q: quits after the core has written `config.json`, waiting up to [`SHUTDOWN_GRACE`].
pub fn quit(cx: &mut App) {
    let Some(life) = cx.try_global::<Life>() else {
        cx.quit();
        return;
    };
    if life.quitting {
        return;
    }
    if let Some(tray) = &life.tray {
        tray.shutdown();
    }
    let core = life.core.clone();
    cx.global_mut::<Life>().quitting = true;
    let done = core.update(cx, |core, _| core.begin_shutdown());
    cx.spawn(async move |cx| {
        if let Some(done) = done {
            // The outcome changes nothing: if the save failed, the core has already said so in the log.
            let _ = done.await;
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
    // Safety net: a core that does not answer must not keep the app alive.
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SHUTDOWN_GRACE).await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}

fn open(launch: Launch, cx: &mut App) -> gpui::Result<()> {
    if let Some(window) = cx.global::<Life>().window {
        window.update(cx, |_, window, _| window.activate_window()).ok();
        return Ok(());
    }
    let core = cx.global::<Life>().core.clone();
    let options = window_options(cx);
    let handle = cx.open_window(options, move |window, cx| {
        #[cfg(windows)]
        crate::win_frame::drop_system_border(window);
        let shell = cx.new(|cx| Shell::new(core, launch, window, cx));
        // Closing from the window manager goes through the same path as the button.
        window.on_window_should_close(cx, move |window, cx| {
            close(window, cx);
            false
        });
        shell
    })?;
    cx.global_mut::<Life>().window = Some(handle);
    // With a window the server prepares the music videos of the tracks that start (the setting decides
    // whether at all): when the listener opens the video, it is already there. `forget_window` stops it.
    #[cfg(feature = "video")]
    {
        use psytify_core::command::VideoCmd;
        cx.global::<Life>().core.clone().read(cx).video(VideoCmd::PrepareAhead(true));
    }
    cx.activate(true);
    refresh_menu(cx);
    Ok(())
}

/// The window is going: what it asked of the core (lyrics, the video) stops with it.
fn forget_window(cx: &mut App) {
    let life = cx.global_mut::<Life>();
    life.window = None;
    let core = life.core.clone();
    core.read(cx).playback(PlaybackCmd::Lyrics(false));
    #[cfg(feature = "video")]
    {
        use psytify_core::command::VideoCmd;
        core.read(cx).video(VideoCmd::PrepareAhead(false));
        core.read(cx).video(VideoCmd::Show(false));
    }
    refresh_menu(cx);
}

fn hide(cx: &mut App) {
    let Some(window) = cx.global::<Life>().window else { return };
    forget_window(cx);
    window.update(cx, |_, window, _| window.remove_window()).ok();
}

fn show(cx: &mut App) {
    if let Err(error) = open(Launch::default(), cx) {
        eprintln!("psytify: apertura finestra fallita: {error:#}");
        quit(cx);
    }
}

fn on_tray(event: TrayEvent, cx: &mut App) {
    let Some(life) = cx.try_global::<Life>() else { return };
    if life.quitting {
        return;
    }
    let core = life.core.clone();
    let shown = life.window.is_some();
    match event {
        TrayEvent::Available(up) => {
            cx.global_mut::<Life>().tray_up = up;
            // No icon any more: a hidden window would have no way back.
            if !up && !shown {
                show(cx);
            }
        }
        TrayEvent::Toggle if shown => hide(cx),
        TrayEvent::Toggle | TrayEvent::Show => show(cx),
        TrayEvent::Hide => hide(cx),
        TrayEvent::PlayPause => core.read(cx).playback(PlaybackCmd::Toggle),
        TrayEvent::Next => core.read(cx).playback(PlaybackCmd::Next),
        TrayEvent::Previous => core.read(cx).playback(PlaybackCmd::Previous),
        TrayEvent::Quit => quit(cx),
    }
}

/// Gives the tray the menu, only when what it shows has changed.
fn refresh_menu(cx: &mut App) {
    let Some(life) = cx.try_global::<Life>() else { return };
    let menu = Menu::of(&life.core.read(cx).snapshot().playback, life.window.is_some());
    if menu == life.menu {
        return;
    }
    if let Some(tray) = &life.tray {
        tray.set(menu.clone());
    }
    cx.global_mut::<Life>().menu = menu;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_to_the_tray_is_on_unless_turned_off() {
        assert!(close_to_tray(&Map::new()));
        assert!(close_to_tray(&close_to_tray_prefs(true)));
        assert!(!close_to_tray(&close_to_tray_prefs(false)));
        let mut odd = Map::new();
        odd.insert(CLOSE_TO_TRAY_KEY.to_owned(), Value::String("no".to_owned()));
        assert!(close_to_tray(&odd), "an unknown value is the default");
    }
}
