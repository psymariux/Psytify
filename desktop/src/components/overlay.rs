//! Floating layers: Toast, Dialog (with Scrim) and EmptyState. The toast and the dialog are slabs that float; where
//! they are and how long they stay (4 s, held under the pointer) is up to who shows them.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    StyledImage, Window, div, px,
};
use psytify_design::identity::lacquer::{CARD, ROW, SECTION, SLAB, SLEEVE, THROW_CARD};
use psytify_design::identity::typography::BODY;
use psytify_design::tokens::size::{DIALOG_W, TOAST_W};

use super::button::Button;
use crate::md::lacquer::Lacquer as _;
use crate::theme::md::{self, MdText};
use crate::theme::{DisplayText as _, IdText as _, dp};

/// Toast: one line of text with an optional action («Annulla»). Errors have a mark before the words.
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
    /// A slab that floats over the player bar; an error has a mark before its words, which stay readable.
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let mark = self.error.then(|| {
            div().flex_none().size(dp(8.0)).rounded_full().bg(md::c(scheme.error)).into_any_element()
        });
        div()
            .relative()
            .w(dp(TOAST_W))
            .min_h(dp(48.0))
            .px(dp(18.0))
            .py(dp(12.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(dp(12.0))
            .floating(CARD)
            .children(mark)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .md(md::type_::BODY_MEDIUM)
                    .text_color(md::on_surface())
                    .child(self.text),
            )
            .children(self.action.map(|a| div().relative().child(a)))
    }
}

/// Under a dialog the window goes back into its table, and only the dialog is left on it.
pub fn scrim() -> gpui::Div {
    clear_scrim().bg(md::alpha(md::planes().room, 0.84))
}

/// Under a panel that lies over the page: nothing dims, a press beside it still only closes it.
pub fn clear_scrim() -> gpui::Div {
    div().absolute().top(px(0.0)).left(px(0.0)).size_full().occlude()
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
    /// A slab that floats, its title in the display face, its buttons at the end.
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        dialog_surface(cx)
            .child(div().relative().display(SECTION).text_color(md::on_surface()).child(self.title))
            .child(div().relative().md(md::type_::BODY_MEDIUM).text_color(md::body_color()).child(self.body))
            .children(self.content.map(|c| div().relative().child(c)))
            .child(div().relative().flex().justify_end().gap(dp(8.0)).pt(dp(8.0)).children(self.buttons))
    }
}

/// The surface of a Material dialog, for dialogs that lay out their own content.
pub fn dialog_surface(_cx: &App) -> gpui::Div {
    div().relative().w(dp(DIALOG_W)).p(dp(24.0)).flex().flex_col().gap(dp(16.0)).floating(SLAB)
}

/// What Kaki does where there is nothing to show. Each place has its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pose {
    /// It comes out of an empty sleeve, as a record would: nothing is in here yet.
    Sleeve,
    /// It sings in its pool of light: somebody or something is awaited.
    Singing,
    /// It hides under the edge: something did not work.
    Hiding,
}

/// Empty state: Kaki, a title, one phrase and a single action.
#[derive(IntoElement)]
pub struct EmptyState {
    pose: Pose,
    title: SharedString,
    body: SharedString,
    action: Option<AnyElement>,
}

impl EmptyState {
    fn new(pose: Pose, title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self { pose, title: title.into(), body: body.into(), action: None }
    }

    /// Nothing is in here yet: empty playlists, queues and collections.
    pub fn nothing_yet(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self::new(Pose::Sleeve, title, body)
    }

    /// Somebody, or a choice of the listener's, is awaited.
    pub fn waiting(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self::new(Pose::Singing, title, body)
    }

    /// It is not there, or it did not work.
    pub fn lost(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self::new(Pose::Hiding, title, body)
    }

    /// The one thing to do. The state lies on the table, and so does its key.
    pub fn action(mut self, button: Button) -> Self {
        self.action = Some(button.table().into_any_element());
        self
    }
}

/// The picture's box, in dp.
const PICTURE: (f32, f32) = (240.0, 152.0);

/// Kaki at its pose.
fn picture(pose: Pose) -> gpui::Div {
    let planes = md::planes();
    let kaki = |side: f32, left: f32, top: f32, speaking: bool| {
        gpui::img(crate::md::brand::dj_character(speaking))
            .absolute()
            .left(dp(left))
            .top(dp(top))
            .size(dp(side))
            .object_fit(gpui::ObjectFit::Contain)
    };
    let stage = div().relative().flex_none().w(dp(PICTURE.0)).h(dp(PICTURE.1));
    match pose {
        Pose::Sleeve => stage.child(kaki(132.0, 104.0, 10.0, false)).child(
            div()
                .absolute()
                .left_0()
                .top(dp(8.0))
                .size(dp(136.0))
                .lacquer_of(planes, SLEEVE, THROW_CARD)
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(dp(54.0)).rounded_full().bg(md::c(planes.mark))),
        ),
        Pose::Singing => stage
            .child(
                div()
                    .absolute()
                    .left(dp((PICTURE.0 - 148.0) / 2.0))
                    .top_0()
                    .size(dp(148.0))
                    .rounded_full()
                    .bg(md::c(planes.pool)),
            )
            .child(kaki(118.0, (PICTURE.0 - 118.0) / 2.0, 16.0, true)),
        Pose::Hiding => stage.child(kaki(142.0, (PICTURE.0 - 142.0) / 2.0, 46.0, false)).child(
            div().absolute().left_0().top(dp(116.0)).w_full().h(dp(28.0)).lacquer_of(planes, ROW, THROW_CARD),
        ),
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .max_w(dp(400.0))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(dp(18.0))
            .child(picture(self.pose))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(dp(6.0))
                    .child(div().display(SECTION).text_color(md::on_surface()).child(self.title))
                    .child(div().id_type(BODY).text_color(md::soft()).child(self.body)),
            )
            .children(self.action)
    }
}
