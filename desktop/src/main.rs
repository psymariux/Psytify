//! Psytify desktop (GPUI). Without arguments it opens the real app, connected to the core (`psytify-core`): search,
//! queue and the «in riproduzione» bar. With `--gallery` it opens the component gallery (no core, no
//! network). Home, Libreria and Scaricati arrive with the next steps of the migration plan.
// Release builds on Windows are GUI programs: no console window opens with the app. Debug builds keep the console
// for the logs and `--help`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod app;
mod components;
mod core_model;
mod covers;
#[cfg(feature = "fixtures")]
mod fixtures;
mod format;
#[cfg(feature = "profile")]
mod frame_stats;
mod gallery;
mod life;
mod md;
mod motion;
mod notices;
mod scene;
mod theme;
mod titlebar;
mod tray;
#[cfg(feature = "video")]
mod video;
#[cfg(windows)]
mod win_frame;
mod world;
mod zoom;

use gpui::{App, AppContext};
use gpui_platform::application;

/// Cosa aprire, secondo la riga di comando.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Mode {
    App(app::Launch),
    Gallery,
}

const USAGE: &str = "psytify [--gallery] [--search TEXT] [--now] [--queue] [--lyrics] [--video] [--focus] [--no-intro] [--play-first-official] [--page PAGE] [--fixture NAME] [psytify://...]\n\n\
    Without arguments it opens the app.\n\
    --gallery        opens the component gallery (no core, no network)\n\
    --search TEXT    opens the search already filled in and runs it\n\
    --now            opens the side panel on «In riproduzione»\n\
    --queue          opens the side panel on the queue\n\
    --lyrics         opens the side panel on the lyrics\n\
    --video          only with the `video` feature: turns the clip on in the «In riproduzione» media slot;\n\
                     with --focus, in the stage's\n\
    --focus          opens the stage (if a track is queued)\n\
    --no-intro       skips the opening animation (it also does not play with any other launch option,\n\
                     with --fixture or with reduced motion; a click or a key skips it)\n\
    --play-first-official  with --search: plays the first official catalogue result when it arrives\n\
                     (to try the «Apro…» state without touching anything)\n\
    --page PAGE      opens home, news, search, library, liked, downloads, playlist (the library's first),\n\
                     album (the first saved album), artist (the first followed artist), settings, signin,\n\
                     friends, profile (your own), jam, wrapped, dj or mix (the first personal mix's page)\n\
    --fixture NAME   only with the `fixtures` feature: fake social, jam or update data in place of the\n\
                     core's (signin-form, signin-success, signin-code, signin-waiting, signin-error, signin-busy, social,\n\
                     social-own, social-private, social-empty, jam-invites, jam-connecting, jam-host,\n\
                     jam-guest, jam-error, update-offered, update-downloading, update-ready, update-error,\n\
                     update-check-failed; with the `video` feature also video-loading, video-ready (the file\n\
                     in PSYTIFY_VIDEO_FIXTURE) and video-failed); social, jam, update and clip commands\n\
                     do not run. `catalog` fills Home, Library, album, artist, playlist, search, the\n\
                     player (queue, lyrics) and an empty Scaricati with an invented catalogue and covers\n\
                     drawn in code; it combines\n\
                     with --page, --search, --now, --queue and --lyrics, and nothing is fetched or played\n\n\
    PSYTIFY_API_URL changes the backend; PSYTIFY_REDUCE_MOTION=1 reduces motion (still sprites, no\n\
    scrolling), like the settings switch, which does not turn it off.";

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Mode, String> {
    let mut args = args.into_iter();
    let mut launch = app::Launch::default();
    let mut gallery = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--gallery" => gallery = true,
            "--search" => {
                let text = args.next().ok_or("--search vuole un testo")?;
                launch.search = Some(text);
            }
            "--now" => launch.now = true,
            "--queue" => launch.queue = true,
            "--lyrics" => launch.lyrics = true,
            #[cfg(feature = "video")]
            "--video" => launch.video = true,
            "--focus" => launch.focus = true,
            "--no-intro" => launch.no_intro = true,
            "--play-first-official" => launch.play_first_official = true,
            "--page" => {
                let name = args.next().ok_or("--page vuole il nome di una pagina")?;
                let page = app::Page::from_arg(&name).ok_or_else(|| format!("pagina sconosciuta: {name}"))?;
                launch.page = Some(page);
            }
            #[cfg(feature = "fixtures")]
            "--fixture" => {
                let name = args.next().ok_or("--fixture vuole un nome")?;
                if !fixtures::known(&name) {
                    return Err(format!("dati di prova sconosciuti: {name} ({})", fixtures::names()));
                }
                launch.fixture = Some(name);
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other
                if other.starts_with("psytify://")
                    || other.starts_with("https://sharemusic.psymariux.dev/") =>
            {
                let link =
                    app::parse_deep_link(other).ok_or_else(|| format!("link psytify non valido: {other}"))?;
                launch.deep_link = Some(link);
            }
            other => return Err(format!("argomento sconosciuto: {other} (prova --help)")),
        }
    }
    Ok(if gallery { Mode::Gallery } else { Mode::App(launch) })
}

#[cfg(unix)]
fn deep_link_socket_path() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR")
        && !dir.trim().is_empty()
    {
        return std::path::PathBuf::from(dir).join("psytify.sock");
    }
    std::env::temp_dir().join("psytify.sock")
}

#[cfg(unix)]
fn try_forward_deep_link(link: &app::DeepLink) -> bool {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    let path = deep_link_socket_path();
    let Ok(mut stream) = UnixStream::connect(&path) else {
        return false;
    };
    let uri = link.to_uri();
    stream.write_all(uri.as_bytes()).is_ok() && stream.write_all(b"\n").is_ok() && stream.flush().is_ok()
}

#[cfg(unix)]
fn install_deep_link_listener(cx: &mut App) {
    use std::io::{BufRead, BufReader, Read};
    use std::os::unix::net::{UnixListener, UnixStream};

    let path = deep_link_socket_path();
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
            if UnixStream::connect(&path).is_ok() {
                // Another live instance owns the socket.
                return;
            }
            let _ = std::fs::remove_file(&path);
            let Ok(listener) = UnixListener::bind(&path) else {
                return;
            };
            listener
        }
        Err(_) => return,
    };

    let cleanup_path = path.clone();
    cx.on_app_quit(move |_| {
        let _ = std::fs::remove_file(&cleanup_path);
        async {}
    })
    .detach();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let _ = std::thread::Builder::new().name("psytify-ipc".to_owned()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            let mut reader = BufReader::new(stream.take(2048));
            if reader.read_line(&mut line).is_ok()
                && let Some(link) = app::parse_deep_link(&line)
                && tx.send(link).is_err()
            {
                break;
            }
        }
    });
    cx.spawn(async move |cx| {
        while let Some(link) = rx.recv().await {
            cx.update(|cx| {
                cx.activate(true);
                for win in cx.windows() {
                    if let Some(shell_win) = win.downcast::<app::Shell>() {
                        let link = link.clone();
                        let _ = shell_win.update(cx, |shell, window, cx| {
                            window.activate_window();
                            shell.handle_deep_link(link, cx);
                        });
                        break;
                    }
                }
            });
        }
    })
    .detach();
}

fn main() {
    let mode = match parse_args(std::env::args().skip(1)) {
        Ok(mode) => mode,
        Err(message) => {
            eprintln!("psytify: {message}");
            std::process::exit(2);
        }
    };
    #[cfg(unix)]
    if let Mode::App(ref launch) = mode
        && let Some(ref link) = launch.deep_link
        && try_forward_deep_link(link)
    {
        return;
    }
    // First of all: on Linux it is relaunched once with a lighter environment (malloc arenas, driver
    // Vulkan). See `core/src/launch.rs`.
    #[cfg(target_os = "linux")]
    psytify_core::launch::relaunch_with_lean_env();
    let reduce_motion = std::env::var_os("PSYTIFY_REDUCE_MOTION").is_some();
    application().run(move |cx: &mut App| {
        theme::install_fonts(cx);
        #[cfg(feature = "profile")]
        frame_stats::install(cx);
        md::anim::MotionClock::install(cx, reduce_motion);
        components::search_field::bind_keys(cx);
        actions::bind_global(cx);
        cx.on_window_closed(|cx, _| {
            // Hidden in the system tray the app goes on without windows (`life`).
            if cx.windows().is_empty() && !life::keeps_running(cx) {
                cx.quit();
            }
        })
        .detach();
        let opened = match mode {
            Mode::Gallery => cx
                .open_window(life::window_options(cx), |window, cx| {
                    cx.new(|cx| gallery::Gallery::new(window, cx))
                })
                .map(|_| ()),
            Mode::App(launch) => {
                actions::bind_shell(cx);
                let core = core_model::CoreModel::start(cx);
                let clicks = core.clone();
                components::press::install(cx, move |cx| {
                    let core = clicks.read(cx);
                    if life::click_sound(&core.snapshot().settings.ui) {
                        core.playback(psytify_core::command::PlaybackCmd::Click);
                    }
                });
                #[cfg(feature = "fixtures")]
                if let Some(view) = launch.fixture.as_deref().and_then(fixtures::social) {
                    core.update(cx, |model, _| model.set_social_fixture(view));
                }
                #[cfg(feature = "fixtures")]
                if let Some((delay, view)) = launch.fixture.as_deref().and_then(fixtures::later_social) {
                    let core = core.clone();
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(delay).await;
                        core.update(cx, |model, cx| {
                            model.set_social_fixture(view);
                            cx.emit(core_model::Changed { social: true, ..core_model::Changed::default() });
                        });
                    })
                    .detach();
                }
                #[cfg(feature = "fixtures")]
                if let Some(stage) = launch.fixture.as_deref().and_then(fixtures::catalog) {
                    core.update(cx, |model, cx| model.set_catalog_fixture(stage, cx));
                }
                #[cfg(feature = "fixtures")]
                if let Some(view) = launch.fixture.as_deref().and_then(fixtures::jam) {
                    core.update(cx, |model, _| model.set_jam_fixture(view));
                }
                #[cfg(feature = "fixtures")]
                if let Some(view) = launch.fixture.as_deref().and_then(fixtures::update) {
                    core.update(cx, |model, _| model.set_update_fixture(view));
                }
                #[cfg(all(feature = "fixtures", feature = "video"))]
                {
                    let current = core.read(cx).snapshot().playback.queue.current().map(|track| track.id);
                    if let Some(view) =
                        launch.fixture.as_deref().and_then(|name| fixtures::video(name, current))
                    {
                        core.update(cx, |model, _| model.set_clip_fixture(view));
                    }
                }
                covers::Covers::install(cx, core.clone());
                // The light and the house colour, before the first draw and then live.
                world::follow(&core, cx);
                // The settings' «Riduci il movimento», before the first draw, and then live when
                // what the system asks changes.
                app::settings_page::follow_motion(&core, cx);
                // The main window, the system tray and closing to it.
                let res = life::install(core, launch, cx);
                #[cfg(unix)]
                if res.is_ok() {
                    install_deep_link_listener(cx);
                }
                res
            }
        };
        if let Err(error) = opened {
            eprintln!("psytify: apertura finestra fallita: {error:#}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn the_app_opens_by_default_and_the_gallery_on_request() {
        assert_eq!(parse_args(args(&[])), Ok(Mode::App(app::Launch::default())));
        assert_eq!(parse_args(args(&["--gallery"])), Ok(Mode::Gallery));
    }

    #[test]
    fn search_and_queue_prepare_the_app() {
        let mode = parse_args(args(&["--search", "daft punk", "--queue"]));
        let launch =
            app::Launch { search: Some("daft punk".to_owned()), queue: true, ..app::Launch::default() };
        assert_eq!(mode, Ok(Mode::App(launch)));
        assert!(parse_args(args(&["--search"])).is_err());
    }

    #[test]
    fn the_first_official_result_can_be_played_from_the_command_line() {
        let mode = parse_args(args(&["--search", "marea", "--play-first-official"]));
        let launch = app::Launch {
            search: Some("marea".to_owned()),
            play_first_official: true,
            ..app::Launch::default()
        };
        assert_eq!(mode, Ok(Mode::App(launch)));
    }

    #[test]
    fn a_page_can_be_opened_from_the_command_line() {
        let mode = parse_args(args(&["--page", "liked"]));
        let launch =
            app::Launch { page: Some(app::PageArg::Page(app::Page::Liked)), ..app::Launch::default() };
        assert_eq!(mode, Ok(Mode::App(launch)));
        assert!(parse_args(args(&["--page"])).is_err());
        assert!(parse_args(args(&["--page", "nope"])).is_err());
    }

    #[test]
    fn the_lyrics_panel_and_the_focus_view_can_open_at_start() {
        let mode = parse_args(args(&["--lyrics", "--focus"]));
        let launch = app::Launch { lyrics: true, focus: true, ..app::Launch::default() };
        assert_eq!(mode, Ok(Mode::App(launch)));
    }

    #[cfg(feature = "video")]
    #[test]
    fn the_clip_can_be_on_at_start() {
        let mode = parse_args(args(&["--video", "--focus"]));
        let launch = app::Launch { video: true, focus: true, ..app::Launch::default() };
        assert_eq!(mode, Ok(Mode::App(launch)));
    }

    #[test]
    fn the_intro_plays_only_for_a_plain_start() {
        let launch = |list: &[&str]| match parse_args(args(list)) {
            Ok(Mode::App(launch)) => launch,
            other => panic!("not the app: {other:?}"),
        };
        assert!(launch(&[]).wants_intro());
        assert!(!launch(&["--no-intro"]).wants_intro());
        for plain_with in [["--page", "settings"], ["--search", "x"]] {
            assert!(!launch(&plain_with).wants_intro(), "{plain_with:?}");
        }
        assert!(!launch(&["--queue"]).wants_intro());
        assert!(!launch(&["--focus"]).wants_intro());
    }

    #[test]
    fn an_unknown_argument_is_refused() {
        assert!(parse_args(args(&["--nope"])).is_err());
    }

    #[test]
    fn discord_deep_links_are_parsed_from_cli_arguments() {
        let id = uuid::Uuid::from_u128(42);
        let listen = parse_args(args(&[&format!("psytify://listen?track={id}&t=1700000000000")]));
        assert_eq!(
            listen,
            Ok(Mode::App(app::Launch {
                deep_link: Some(app::DeepLink::Listen {
                    track_id: id,
                    seek: app::DeepLinkSeek::StartedAtEpochMs(1_700_000_000_000),
                }),
                ..app::Launch::default()
            }))
        );
        let jam = parse_args(args(&["psytify://jam/ABCD12"]));
        assert_eq!(
            jam,
            Ok(Mode::App(app::Launch {
                deep_link: Some(app::DeepLink::Jam { code: "ABCD12".to_owned() }),
                ..app::Launch::default()
            }))
        );
        assert!(parse_args(args(&["psytify://listen?track=bad"])).is_err());
    }
}
