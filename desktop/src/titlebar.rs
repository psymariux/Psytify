//! Client-side title bar (CSD decorations, Wayland and X11): mark, pixel wordmark,
//! history (Indietro and Avanti, lit only if there is a step), search, the account (the avatar in the circle
//! pixel, «Accedi» or «Accesso in corso…»; nothing if the sign-in is not configured), window controls, plus the
//! window's resize edges.
//! `mark` at rest and `mark_play` (lime) while it plays: the mark is the playback light.

use gpui::{
    AnyElement, App, Bounds, CursorStyle, Div, Entity, HitboxBehavior, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Point, ResizeEdge, SharedString, Size, StatefulInteractiveElement,
    Styled, Window, WindowControlArea, canvas, div, point, px,
};
use psytify_design::sprite;
use psytify_design::tokens::color::{SURFACE_CHROME, TEXT_TERTIARY};
use psytify_design::tokens::size::ICON_BUTTON;
use psytify_design::tokens::size::cover::AVATAR_S;
use psytify_design::tokens::space::SPACE_3;
use psytify_design::tokens::type_::TYPE_META;

use crate::app::window_mode::{self, Button};
use crate::components::IconButton;
use crate::components::search_field::SearchField;
use crate::components::separator::Separator;
use crate::components::tile::Cover;
use crate::components::tooltip::with_tooltip;
use crate::theme::md::{self, MdText};
use crate::theme::{TypeStyle, col, dp};

/// Thickness in dp of the resize band along the edges.
const RESIZE_BAND: f32 = 5.0;

fn edge_at(pos: Point<Pixels>, size: Size<Pixels>) -> Option<ResizeEdge> {
    let band = px(RESIZE_BAND);
    let (left, right) = (pos.x < band, pos.x > size.width - band);
    let (top, bottom) = (pos.y < band, pos.y > size.height - band);
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (_, true, true, _) => ResizeEdge::TopRight,
        (true, _, _, true) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (_, _, true, _) => ResizeEdge::Top,
        (_, _, _, true) => ResizeEdge::Bottom,
        (true, ..) => ResizeEdge::Left,
        (_, true, ..) => ResizeEdge::Right,
        _ => return None,
    })
}

fn resize_cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

/// Wraps the window's content with the edges that resize (only with client decorations).
pub fn window_frame(content: impl IntoElement) -> AnyElement {
    // Windows resizes through its own frame hit test and ignores `start_window_resize`: a band of ours
    // would only swallow the clicks along the edges.
    if cfg!(windows) {
        return div().relative().size_full().child(content).into_any_element();
    }
    let edges = canvas(
        |_, window, _| {
            window.insert_hitbox(
                Bounds::new(point(px(0.0), px(0.0)), window.viewport_size()),
                HitboxBehavior::Normal,
            )
        },
        |_, hitbox, window, _| {
            let size = window.viewport_size();
            if let Some(edge) = edge_at(window.mouse_position(), size) {
                window.set_cursor_style(resize_cursor(edge), &hitbox);
            }
        },
    )
    .absolute()
    .size_full();
    div()
        .relative()
        .size_full()
        .on_mouse_down(MouseButton::Left, |event, window, cx| {
            if let Some(edge) = edge_at(event.position, window.viewport_size()) {
                window.start_window_resize(edge);
                cx.stop_propagation();
            }
        })
        .on_mouse_move(|event, window, _| {
            // The resize cursor updates at paint: it redraws only near the edges.
            if edge_at(event.position, window.viewport_size()).is_some() {
                window.refresh();
            }
        })
        .child(content)
        .child(edges)
        .into_any_element()
}

/// Who closes the window: the gallery quits at once, the app waits for the core to save.
pub type OnClose = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// The history keys: lit only if there is a step to take, with whoever takes it.
#[derive(Clone)]
pub struct HistoryButtons {
    pub on_back: Option<OnClose>,
    pub on_forward: Option<OnClose>,
}

impl HistoryButtons {
    /// Both off (the gallery, or an empty history).
    pub fn none() -> Self {
        Self { on_back: None, on_forward: None }
    }
}

/// The account in the bar, as the core tells it (`SocialView::account`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AccountChip {
    /// Sign-in is not configured: no button.
    #[default]
    Hidden,
    /// A sign-in (or the restoring of the session) is in progress.
    Working,
    /// Sign-in is possible: the person icon opens «Accedi a Psytify».
    SignedOut,
    /// The avatar in the pixel circle opens one's own profile; the name goes in the hint.
    SignedIn { avatar: Option<SharedString>, name: SharedString },
}

/// State that the bar shows.
pub struct TitleBarState {
    pub search: Entity<SearchField>,
    pub playing: bool,
    pub history: HistoryButtons,
    pub on_close: OnClose,
    /// Ctrl+B: the sidebar between expanded and rail.
    pub on_sidebar: Option<OnClose>,
}

/// The account to the right of the search (also in the gallery).
pub fn account(chip: AccountChip, on_account: Option<OnClose>) -> Option<AnyElement> {
    match chip {
        AccountChip::Hidden => None,
        AccountChip::Working => Some(
            div()
                .flex()
                .items_center()
                .gap(dp(SPACE_3))
                .child(crate::md::progress::Spinner::new())
                .child(div().type_role(TYPE_META).text_color(col(TEXT_TERTIARY)).child("Accesso in corso…"))
                .into_any_element(),
        ),
        AccountChip::SignedOut => {
            let button = IconButton::new("account", sprite::ICON_ACCOUNT).tooltip("Accedi", None);
            Some(match on_account {
                Some(open) => button.on_click(move |_, window, cx| open(window, cx)).into_any_element(),
                None => button.into_any_element(),
            })
        }
        AccountChip::SignedIn { avatar, name } => {
            let mut element = div()
                .id("account")
                .flex_none()
                .size(dp(ICON_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .cursor(CursorStyle::PointingHand)
                .child(Cover::new(AVATAR_S).url(avatar).circle());
            if let Some(open) = on_account {
                element = element.on_click(move |_, window, cx| open(window, cx));
            }
            Some(
                with_tooltip(element, SharedString::from(format!("Il tuo profilo · {name}")), None)
                    .into_any_element(),
            )
        }
    }
}

/// The title bar with the hairline under it (the gallery).
pub fn title_bar(state: TitleBarState, window: &mut Window, cx: &mut App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .bg(col(SURFACE_CHROME))
        .child(title_row(state, window, cx))
        .child(Separator::horizontal())
        .into_any_element()
}

/// Height of the title bar: the black window strip above the panels.
pub const TITLE_H: f32 = 36.0;

/// A small window or history button of the title bar (28 dp, 18 dp glyph).
fn bar_button(id: &'static str, icon: &'static str, tip: &'static str, keys: Option<&str>) -> IconButton {
    IconButton::new(id, icon).size(30.0).tooltip(tip, keys)
}

/// The title bar's row, [`TITLE_H`] high: the black strip of the reference design's desktop window (the macOS title bar
/// it draws over: the app name centred), with the Psytify mark and the history at the start and the window
/// controls at the end. `Shell` keeps it in a cached view.
pub fn title_row(state: TitleBarState, window: &mut Window, cx: &mut App) -> Div {
    let on_close = state.on_close;
    let history = |id, icon, label, keys, handler: Option<OnClose>| {
        let button = bar_button(id, icon, label, Some(keys)).disabled(handler.is_none());
        match handler {
            Some(handler) => button.on_click(move |_, window, cx| handler(window, cx)),
            None => button,
        }
    };
    // The empty stretch between the history and the window buttons moves the window. It must not sit under
    // the buttons: on Windows a drag area answers `HTCAPTION` to the system hit test, which would swallow
    // their clicks. Windows ignores `start_window_move` and moves through `WindowControlArea::Drag`
    // (double click maximises and restores natively). Linux and macOS start the move only once the pointer
    // moves with the button down: starting it at the press hands the pointer to the window manager, which
    // swallows the second press of a double click, so a maximized window could never be restored that way.
    let pressed = window.use_state(cx, |_, _| false);
    let (down, up, out, moved) = (pressed.clone(), pressed.clone(), pressed.clone(), pressed);
    let drag = div()
        .id("title-drag")
        .flex_1()
        .h_full()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, move |_, _, cx| down.update(cx, |pressed, _| *pressed = true))
        .on_mouse_up(MouseButton::Left, move |_, _, cx| up.update(cx, |pressed, _| *pressed = false))
        .on_mouse_down_out(move |_, _, cx| out.update(cx, |pressed, _| *pressed = false))
        .on_mouse_move(move |_, window, cx| {
            if *moved.read(cx) {
                moved.update(cx, |pressed, _| *pressed = false);
                window.start_window_move();
            }
        })
        .on_click(|event, window, _| {
            if event.click_count() >= 2 {
                // Full screen: the double click leaves it; otherwise it maximizes or restores.
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                } else {
                    window.zoom_window();
                }
            }
        });
    let _ = (state.search, state.playing, state.on_sidebar);
    div()
        .relative()
        .w_full()
        .h(dp(TITLE_H))
        .flex_none()
        .bg(md::window())
        .flex()
        .items_center()
        .gap(dp(4.0))
        .px(dp(12.0))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .md(md::type_::TITLE_SMALL)
                .text_color(md::c(md::scheme().on_surface))
                .child("Psytify"),
        )
        .child(gpui::img(crate::md::brand::mark_small()).flex_none().size(dp(24.0)).mr(dp(8.0)))
        .child(history("nav-back", sprite::ICON_CHEVRON_LEFT, "Indietro", "Alt ←", state.history.on_back))
        .child(history("nav-fwd", sprite::ICON_CHEVRON_RIGHT, "Avanti", "Alt →", state.history.on_forward))
        .child(drag)
        .child(
            bar_button("win-min", sprite::ICON_MINIMIZE, "Riduci a icona", None)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .child(window_button(window))
        .child(
            bar_button("win-close", sprite::ICON_WINDOW_CLOSE, "Chiudi", Some("Ctrl Q"))
                .on_click(move |_, window, cx| on_close(window, cx)),
        )
}

/// The window's size button: maximize, restore (maximized) or leave full screen, by the window's own state.
/// On Windows `zoom_window` only ever maximizes, so the button is also the system's maximize area, which
/// toggles natively (the click then never reaches `on_click`); elsewhere `zoom_window` toggles by itself.
fn window_button(window: &Window) -> impl IntoElement {
    let (icon, tip, keys) = match window_mode::button(window.is_maximized(), window.is_fullscreen()) {
        Button::Maximize => (sprite::ICON_MAXIMIZE, "Ingrandisci", None),
        Button::Restore => (sprite::ICON_FULLSCREEN_EXIT, "Ripristina", None),
        Button::ExitFullscreen => (sprite::ICON_FULLSCREEN_EXIT, "Esci dallo schermo intero", Some("F11")),
    };
    div().window_control_area(WindowControlArea::Max).child(bar_button("win-max", icon, tip, keys).on_click(
        |_, window, _| {
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            } else {
                window.zoom_window();
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn resize_bands_cover_edges_and_corners_only() {
        let window = size(px(1000.0), px(600.0));
        assert_eq!(edge_at(point(px(500.0), px(300.0)), window), None);
        assert_eq!(edge_at(point(px(2.0), px(300.0)), window), Some(ResizeEdge::Left));
        assert_eq!(edge_at(point(px(998.0), px(300.0)), window), Some(ResizeEdge::Right));
        assert_eq!(edge_at(point(px(500.0), px(1.0)), window), Some(ResizeEdge::Top));
        assert_eq!(edge_at(point(px(500.0), px(599.0)), window), Some(ResizeEdge::Bottom));
        assert_eq!(edge_at(point(px(1.0), px(1.0)), window), Some(ResizeEdge::TopLeft));
        assert_eq!(edge_at(point(px(999.0), px(599.0)), window), Some(ResizeEdge::BottomRight));
    }
}
