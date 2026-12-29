//! Client-side title bar (CSD decorations, Wayland and X11), printed on the table: mark, history (Indietro and
//! Avanti, lit only if there is a step), the search, always there, a drag region, the light of the room, Novità with
//! its unread count, Impostazioni, the account and the window controls, plus the window's resize edges.

use crate::components::press::Press as _;
use gpui::{
    AnyElement, App, Bounds, CursorStyle, Div, Entity, HitboxBehavior, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Point, ResizeEdge, SharedString, Size, Styled, Window,
    WindowControlArea, canvas, div, point, px,
};
use psytify_design::identity::lacquer::{CARD, KEY};
use psytify_design::tokens::color::TEXT_TERTIARY;
use psytify_design::tokens::size::ICON_BUTTON;
use psytify_design::tokens::size::cover::AVATAR_S;
use psytify_design::tokens::space::SPACE_3;
use psytify_design::tokens::type_::TYPE_META;
use psytify_design::{identity, sprite};

use crate::app::stage_face::Face;
use crate::app::window_mode::{self, Button};
use crate::components::IconButton;
use crate::components::badge::{Badge, BadgeKind};
use crate::components::control::{OnClick, Preview, wire, with_click};
use crate::components::search_field::SearchField;
use crate::components::segments::Segments;
use crate::components::tile::Cover;
use crate::components::tooltip::with_tooltip;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::lacquer::{Lacquer as _, sink};
use crate::md::shape::inset_ring;
use crate::theme::md;
use crate::theme::{IdText, TypeStyle, col, dp, geist_weight, r};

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

/// Which top-right utility item is active (if any).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleUtility {
    #[default]
    None,
    News,
    Settings,
    Profile,
    SignIn,
}

/// State that the bar shows.
pub struct TitleBarState {
    pub search: Entity<SearchField>,
    pub playing: bool,
    pub history: HistoryButtons,
    pub on_close: OnClose,
    /// Ctrl+B: the sidebar between expanded and rail.
    pub on_sidebar: Option<OnClose>,
    /// Active top-right utility item (lights up Impostazioni, Novità, or the account pill).
    pub active: TitleUtility,
    /// Unread releases count shown as a badge on Novità.
    pub unread_news: usize,
    /// Account chip shown in the top-right utility cluster.
    pub account: AccountChip,
    /// Opens Novità (`Page::News`).
    pub on_news: Option<OnClose>,
    /// Opens Impostazioni (`Page::Settings(None)`).
    pub on_settings: Option<OnClose>,
    /// Opens the user's profile or sign-in.
    pub on_account: Option<OnClose>,
    /// Day to night and back.
    pub on_light: Option<OnClose>,
    /// The width of the column under the mark and the history (the sidebar's), in dp: the search starts after it,
    /// on the page's own left edge.
    pub lead: f32,
    /// In full screen: the way back and what the picture is, in the place of the history and the search.
    pub stage: Option<StageKeys>,
    /// It lies on a clip, not on the table: what is printed on the table stands on a slab of its own.
    pub over_clip: bool,
}

/// What choosing a face does.
pub type OnFace = std::rc::Rc<dyn Fn(Face, &mut Window, &mut App)>;

/// The keys of the full screen in the title bar.
pub struct StageKeys {
    pub on_leave: OnClose,
    /// What the picture can be for this song, and what it is. One alone needs no key.
    pub faces: Vec<Face>,
    pub face: Face,
    /// The face chosen is still on its way: the clip's first frame.
    pub waiting: bool,
    pub on_face: OnFace,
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
                .child(Cover::new(AVATAR_S).url(avatar).named(name.clone()).circle());
            if let Some(open) = on_account {
                element = element.on_press(move |_, window, cx| open(window, cx));
            }
            Some(
                with_tooltip(element, SharedString::from(format!("Il tuo profilo · {name}")), None)
                    .into_any_element(),
            )
        }
    }
}

/// The title bar on its table (the gallery).
pub fn title_bar(state: TitleBarState, window: &mut Window, cx: &mut App) -> AnyElement {
    div().flex().flex_col().flex_none().bg(md::room()).child(title_row(state, window, cx)).into_any_element()
}

/// Height of the title bar: the strip of table above the slabs.
pub const TITLE_H: f32 = 60.0;

/// Where the Psytify mark sits in the title bar: its left edge and its side, dp. The opening animation lands there.
pub const MARK_LEFT: f32 = 24.0;
pub const MARK_SIDE: f32 = 26.0;
/// The mark, the history and the gaps between them.
const LEAD_MIN: f32 = 142.0;

/// The slab under the utilities and the window's keys on a clip.
const OVER_CLIP_H: f32 = 44.0;

const UTILITY_BUTTON: f32 = 36.0;
const UTILITY_GLYPH: f32 = 20.0;
const UTILITY_AVATAR: f32 = 30.0;
/// The widest the search grows.
const SEARCH_W: f32 = 440.0;

/// A small window or history button of the title bar.
fn bar_button(id: &'static str, icon: &'static str, tip: &'static str, keys: Option<&str>) -> IconButton {
    IconButton::new(id, icon).size(32.0).bright().tooltip(tip, keys)
}

fn to_on_click(handler: Option<OnClose>) -> Option<OnClick> {
    handler.map(|h| {
        std::rc::Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| h(window, cx))
            as OnClick
    })
}

/// What a thing printed on the table is filled with: nothing at rest, a tint of the ink under the pointer and while
/// its page is open.
fn table_fill(v: crate::components::control::Visual, active: bool, always: bool) -> Option<gpui::Hsla> {
    let scheme = md::scheme();
    if v.pressed || active {
        Some(md::c(scheme.surface_container_highest))
    } else if always {
        Some(md::c(md::lerp(scheme.surface_container_high, scheme.surface_container_highest, v.hover_t)))
    } else {
        (v.hover_t > 0.0).then(|| md::alpha(scheme.surface_container_high, v.hover_t))
    }
}

/// A round utility action in the title bar's top-right cluster (Luce, Novità, Impostazioni).
#[allow(clippy::too_many_arguments)]
fn utility_button(
    id: &'static str,
    glyph: Glyph,
    tip: &'static str,
    active: bool,
    badge: Option<usize>,
    handler: Option<OnClose>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let wired = wire(&gpui::ElementId::Name(id.into()), handler.is_none(), Preview::Live, window, cx);
    let v = wired.visual;
    let mut button = wired
        .element
        .relative()
        .flex_none()
        .size(dp(UTILITY_BUTTON))
        .rounded(r(identity::shape::ROUND))
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(glyph, md::on_surface()).size(UTILITY_GLYPH))
        .child(inset_ring(identity::shape::ROUND, wired.focus.clone(), v.force_ring));
    if let Some(fill) = table_fill(v, active, false) {
        button = button.bg(fill);
    }
    let button = with_tooltip(with_click(button, to_on_click(handler)), tip, None);
    let Some(count) = badge.filter(|c| *c > 0) else {
        return button.into_any_element();
    };
    div()
        .relative()
        .flex_none()
        .child(button)
        .child(
            div()
                .absolute()
                .top(dp(-1.0))
                .right(dp(-3.0))
                .child(Badge::new(count.min(99).to_string(), BadgeKind::Count)),
        )
        .into_any_element()
}

/// The account at the end of the utilities: the avatar and the name, «Accedi», or the spinner while signing in.
fn account_pill(
    chip: AccountChip,
    active: bool,
    on_account: Option<OnClose>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let (lead, label, tip): (AnyElement, SharedString, SharedString) = match chip {
        AccountChip::Hidden => return None,
        AccountChip::Working => (
            crate::md::progress::Spinner::new()
                .side(identity::space::ICON_SMALL)
                .color(md::on_surface())
                .into_any_element(),
            "Accesso…".into(),
            "Accesso in corso…".into(),
        ),
        AccountChip::SignedOut => (
            Icon::new(icons::PERSON, md::on_surface()).size(identity::space::ICON_SMALL).into_any_element(),
            "Accedi".into(),
            "Accedi a Psytify".into(),
        ),
        AccountChip::SignedIn { avatar, name } => (
            Cover::new(UTILITY_AVATAR).url(avatar).named(name.clone()).circle().into_any_element(),
            name.clone(),
            format!("Il tuo profilo · {name}").into(),
        ),
    };
    let wired =
        wire(&gpui::ElementId::Name("title-account".into()), on_account.is_none(), Preview::Live, window, cx);
    let v = wired.visual;
    let avatar = tip.starts_with("Il tuo profilo");
    let mut pill = wired
        .element
        .relative()
        .flex_none()
        .h(dp(UTILITY_BUTTON))
        .pl(dp(if avatar { (UTILITY_BUTTON - UTILITY_AVATAR) / 2.0 } else { 12.0 }))
        .pr(dp(14.0))
        .rounded(r(identity::shape::PILL))
        .flex()
        .items_center()
        .gap(dp(identity::space::S2))
        .child(lead)
        .child(
            div()
                .max_w(dp(140.0))
                .id_type(identity::typography::SECONDARY_BODY)
                .font_weight(geist_weight(500))
                .text_color(md::on_surface())
                .truncate()
                .child(label),
        )
        .child(inset_ring(identity::shape::PILL, wired.focus.clone(), v.force_ring));
    if let Some(fill) = table_fill(v, active, true) {
        pill = pill.bg(fill);
    }
    Some(with_tooltip(with_click(pill, to_on_click(on_account)), tip, None).into_any_element())
}

/// The way back from the full screen: where the listener is, with an arrow down to the bar. It is a key of lacquer: under
/// it the pool of light comes and goes.
fn leave_pill(leave: OnClose, window: &mut Window, cx: &mut App) -> AnyElement {
    let wired = wire(&gpui::ElementId::Name("title-leave".into()), false, Preview::Live, window, cx);
    let v = wired.visual;
    let planes = md::planes();
    let down = if v.pressed { 1.0 } else { 0.0 };
    let face = if v.hover_t > 0.0 { md::lerp(planes.slab, planes.raised, v.hover_t) } else { planes.slab };
    let pill = wired
        .element
        .relative()
        .top(dp(sink(down)))
        .flex_none()
        .h(dp(UTILITY_BUTTON))
        .pl(dp(10.0))
        .pr(dp(16.0))
        .rounded(dp(KEY))
        .bg(md::c(face))
        .key_edge(md::c(planes.lip), md::c(planes.shadow), down)
        .flex()
        .items_center()
        .gap(dp(6.0))
        .child(Icon::new(icons::KEYBOARD_ARROW_DOWN, md::on_surface()).size(UTILITY_GLYPH))
        .child(
            div()
                .id_type(identity::typography::BODY)
                .font_weight(geist_weight(500))
                .text_color(md::on_surface())
                .child("In riproduzione"),
        )
        .child(inset_ring(KEY, wired.focus.clone(), v.force_ring));
    with_tooltip(with_click(pill, to_on_click(Some(leave))), "Riduci", Some("Esc".into())).into_any_element()
}

/// The title bar's row, [`TITLE_H`] high, printed on the table: the mark and the history over the sidebar, the
/// search over the page's left edge, the utilities and the window controls at the end. `Shell` keeps it in a cached
/// view.
pub fn title_row(state: TitleBarState, window: &mut Window, cx: &mut App) -> Div {
    let on_close = state.on_close;
    let history = |id, icon, label, keys, handler: Option<OnClose>| {
        let button = bar_button(id, icon, label, Some(keys)).disabled(handler.is_none());
        match handler {
            Some(handler) => button.on_click(move |_, window, cx| handler(window, cx)),
            None => button,
        }
    };
    // The empty stretch between the history and the utility cluster moves the window. It must not sit under
    // any interactive button: on Windows a drag area answers `HTCAPTION` to the system hit test, which would
    // swallow clicks. Windows ignores `start_window_move` and moves through `WindowControlArea::Drag`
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
        .on_press(|event, window, _| {
            if event.click_count() >= 2 {
                // Full screen: the double click leaves it; otherwise it maximizes or restores.
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                } else {
                    window.zoom_window();
                }
            }
        });
    let _ = (state.playing, state.on_sidebar);
    let (light_glyph, light_tip) =
        if crate::world::is_day() { (icons::MOON, "Fai notte") } else { (icons::SUN, "Fai giorno") };
    let news_on = state.active == TitleUtility::News;
    let settings_on = state.active == TitleUtility::Settings;
    let account_on = match state.account {
        AccountChip::SignedOut => state.active == TitleUtility::SignIn,
        AccountChip::SignedIn { .. } => state.active == TitleUtility::Profile,
        AccountChip::Hidden | AccountChip::Working => false,
    };
    let cluster = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(dp(4.0))
        .child(utility_button("title-light", light_glyph, light_tip, false, None, state.on_light, window, cx))
        .child(utility_button(
            "title-news",
            icons::NOTIFICATIONS,
            "Novità",
            news_on,
            Some(state.unread_news),
            state.on_news,
            window,
            cx,
        ))
        .child(utility_button(
            "title-settings",
            icons::SETTINGS,
            "Impostazioni",
            settings_on,
            None,
            state.on_settings,
            window,
            cx,
        ))
        .children(account_pill(state.account, account_on, state.on_account, window, cx));
    let over = state.over_clip;
    let mark = div().flex_none().mr(dp(14.0)).size(dp(MARK_SIDE));
    let mark = if over { mark } else { mark.child(crate::md::brand::mark_small(MARK_SIDE)) };
    let lead = div().flex_none().pl(dp(MARK_LEFT)).flex().items_center().child(mark);
    let (lead, middle) = match state.stage {
        Some(StageKeys { on_leave, faces, face, waiting, on_face }) => {
            let lead = lead.child(leave_pill(on_leave, window, cx));
            let keys = (faces.len() > 1).then(|| {
                let chosen = faces.iter().position(|one| *one == face).unwrap_or(0);
                let labels: Vec<_> = faces.iter().map(|one| one.label()).collect();
                Segments::new("stage-face", labels, chosen).table().waiting(waiting).on_select(
                    move |ix, window, cx| {
                        if let Some(face) = faces.get(ix) {
                            on_face(*face, window, cx);
                        }
                    },
                )
            });
            (lead.children(keys.map(|keys| div().ml(dp(14.0)).child(keys))), None)
        }
        None => (
            lead.w(dp(state.lead.max(LEAD_MIN)))
                .child(history(
                    "nav-back",
                    sprite::ICON_CHEVRON_LEFT,
                    "Indietro",
                    "Alt ←",
                    state.history.on_back,
                ))
                .child(history(
                    "nav-fwd",
                    sprite::ICON_CHEVRON_RIGHT,
                    "Avanti",
                    "Alt →",
                    state.history.on_forward,
                )),
            Some(div().flex_1().min_w(dp(180.0)).max_w(dp(SEARCH_W)).child(state.search)),
        ),
    };
    let keys = div()
        .flex_none()
        .ml(dp(10.0))
        .flex()
        .items_center()
        .child(
            bar_button("win-min", sprite::ICON_MINIMIZE, "Riduci a icona", None)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .child(window_button(window))
        .child(
            bar_button("win-close", sprite::ICON_WINDOW_CLOSE, "Chiudi", None)
                .on_click(move |_, window, cx| on_close(window, cx)),
        );
    let tail = div().flex_none().flex().items_center().child(cluster).child(keys);
    // The slab goes round them: they stay where they are.
    let tail = if over { tail.mr(dp(-6.0)).px(dp(6.0)).h(dp(OVER_CLIP_H)).floating(CARD) } else { tail };
    div()
        .relative()
        .w_full()
        .h(dp(TITLE_H))
        .flex_none()
        .flex()
        .items_center()
        .pr(dp(14.0))
        .child(lead)
        .children(middle)
        .child(drag)
        .child(tail)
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
