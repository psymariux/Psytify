//! Floating layers: Toast, Dialog (with Scrim) and EmptyState. The toast and the dialog are panels
//! of `SURFACE_RAISED` with a `LINE_STRONG` border and a 2 AP hard shadow; the placement and the duration
//! (4 s, sospesa in hover) spettano a chi li mostra.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, px,
};
use psytify_design::sprite;
use psytify_design::tokens::size::{DIALOG_W, TOAST_W};

use super::button::Button;
use crate::theme::dp;
use crate::theme::md::{self, MdText};

/// Toast: one line of text with an optional action («Annulla»). Errors have an `ERROR` bar
/// di `MARKER_W` a sinistra.
#[derive(IntoElement)]
pub struct Toast {
    text: SharedString,
    action: Option<AnyElement>,
    error: bool,
}

impl Toast {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), action: None, error: false }
    }

    pub fn action(mut self, button: Button) -> Self {
        self.action = Some(button.ghost().into_any_element());
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for Toast {
    /// Material 3 snackbar: `inverseSurface`, 4 dp corners, `bodyMedium` in `inverseOnSurface`, the action
    /// as a text button; errors in `errorContainer`.
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        // Glass: a notice is a glass pane with light text; an error keeps its colour.
        let glass = crate::style::glass() && !self.error;
        let (fill, text) = if self.error {
            (scheme.error_container, scheme.on_error_container)
        } else if glass {
            (psytify_design::tokens::color::Rgba([0, 0, 0, 0]), scheme.on_surface)
        } else {
            (scheme.inverse_surface, scheme.inverse_on_surface)
        };
        let radius = if glass { psytify_design::m3::glass::RADIUS_MENU } else { 4.0 };
        div()
            .relative()
            .w(dp(TOAST_W))
            .min_h(dp(48.0))
            .px(dp(16.0))
            .py(dp(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(dp(12.0))
            .rounded(dp(radius))
            .bg(md::c(fill))
            .when(glass, |toast| {
                toast.child(crate::md::glass::pane(crate::md::glass::Pane::Float, radius, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .md(md::type_::BODY_MEDIUM)
                    .text_color(md::c(text))
                    .child(self.text),
            )
            .children(self.action.map(|a| div().relative().child(a)))
    }
}

/// The veil behind a dialog: Material's scrim (black at 32 %), the whole window.
pub fn scrim() -> gpui::Div {
    div().absolute().top(px(0.0)).left(px(0.0)).size_full().bg(md::alpha(md::scheme().scrim, 0.32)).occlude()
}

/// Dialogo: titolo, testo, contenuto facoltativo e pulsanti allineati a destra (secondario poi
/// primario o distruttivo).
#[derive(IntoElement)]
pub struct Dialog {
    title: SharedString,
    body: SharedString,
    content: Option<AnyElement>,
    buttons: Vec<AnyElement>,
}

impl Dialog {
    pub fn new(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self { title: title.into(), body: body.into(), content: None, buttons: Vec::new() }
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button.into_any_element());
        self
    }
}

impl RenderOnce for Dialog {
    /// Material 3 `AlertDialog` as the reference design shows it: `surfaceContainerHigh`, 28 dp corners, 24 dp padding,
    /// the title in `headlineMedium`, the text in `bodyMedium`, buttons at the end.
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        dialog_surface(cx)
            .child(
                div()
                    .relative()
                    .md(md::type_::HEADLINE_MEDIUM)
                    .text_color(md::title_color())
                    .child(self.title),
            )
            .child(div().relative().md(md::type_::BODY_MEDIUM).text_color(md::body_color()).child(self.body))
            .children(self.content.map(|c| div().relative().child(c)))
            .child(div().relative().flex().justify_end().gap(dp(8.0)).pt(dp(8.0)).children(self.buttons))
    }
}

/// The surface of a Material dialog, for dialogs that lay out their own content (in glass, a glass pane:
/// the content goes over it).
pub fn dialog_surface(cx: &App) -> gpui::Div {
    let surface = div().relative().w(dp(DIALOG_W)).p(dp(24.0)).flex().flex_col().gap(dp(16.0));
    if crate::style::glass() {
        let radius = psytify_design::m3::glass::RADIUS_DIALOG;
        surface.rounded(dp(radius)).child(crate::md::glass::pane(crate::md::glass::Pane::Float, radius, cx))
    } else {
        surface.rounded(dp(28.0)).bg(md::c(md::scheme().surface_container_high))
    }
}

/// Empty state: mascot or illustration, title, one phrase and a single action.
#[derive(IntoElement)]
pub struct EmptyState {
    sprite: &'static str,
    title: SharedString,
    body: SharedString,
    action: Option<AnyElement>,
}

impl EmptyState {
    pub fn new(sprite: &'static str, title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self { sprite, title: title.into(), body: body.into(), action: None }
    }

    /// Mascot that listens to the user: empty playlists and collections use `empty_crate`.
    pub fn crate_(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self::new(sprite::EMPTY_CRATE, title, body)
    }

    pub fn action(mut self, button: Button) -> Self {
        self.action = Some(button.secondary().into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let glyph = crate::md::icons::for_sprite(self.sprite).unwrap_or(crate::md::icons::LIBRARY_MUSIC);
        div()
            .max_w(dp(360.0))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(dp(16.0))
            .child(crate::md::icons::Icon::new(glyph, md::body_color()).size(48.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(dp(8.0))
                    .child(div().md(md::type_::TITLE_MEDIUM).text_color(md::title_color()).child(self.title))
                    .child(div().md(md::type_::BODY_MEDIUM).text_color(md::body_color()).child(self.body)),
            )
            .children(self.action)
    }
}
