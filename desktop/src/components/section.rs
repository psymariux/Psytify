//! Page parts shared by the lists: the section header and the status row, as tall as a track row
//! (`crate::md::ROW_H`) so they sit in a `uniform_list` together with the rows, and the page title that
//! sits above the list.
//!
//! A screen's title (Libreria, Scaricati) is the reference design's bold Material title, with
//! under it a metadata line and the page's buttons. The name of an object (album, artist, playlist,
//! «Brani che ti piacciono») is not a screen title: it sits in `PageHeader` (`page_header.rs`).

use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity;
use psytify_design::tokens::space::{SPACE_3, SPACE_6};

use crate::theme::md::{self, MdText};
use crate::theme::{IdText, dp};

/// Section header: as tall as a row, so the list stays uniform. `meta` is the count
/// («3 brani»), empty if not needed.
pub fn section_heading(title: SharedString, meta: SharedString) -> gpui::Div {
    section_heading_at(title, meta, SPACE_6)
}

/// [`section_heading`] with the page's canvas margin (`components::frame`).
pub fn section_heading_at(title: SharedString, meta: SharedString, margin: f32) -> gpui::Div {
    div()
        .h(dp(crate::md::ROW_H))
        .w_full()
        .flex_none()
        .flex()
        .items_end()
        .gap(dp(SPACE_3))
        .px(dp(margin))
        .pb(dp(SPACE_3))
        .child(div().md(md::type_::TITLE_LARGE).text_color(md::title_color()).truncate().child(title))
        .child(div().md(md::type_::BODY_SMALL).text_color(md::body_color()).child(meta))
}

/// A status row (loading, error, a phrase that explains), as tall as the others.
pub fn note(content: impl IntoElement) -> gpui::Div {
    note_at(content, SPACE_6)
}

/// [`note`] with the page's canvas margin.
pub fn note_at(content: impl IntoElement, margin: f32) -> gpui::Div {
    div().h(dp(crate::md::ROW_H)).w_full().flex_none().flex().items_center().px(dp(margin)).child(content)
}

/// A quiet status line (D-013): a mono kicker in `text-secondary`, a sentence in `text-secondary` and an
/// optional action. An error puts a 6 dp `error` square before the kicker ("NON ARRIVATO"), so the state is
/// a shape and a word, not a colour: the sentence itself is never red. An empty state is the same without
/// the square. One plain sentence: what happened and what to do, no blame, no exclamation.
#[derive(IntoElement)]
pub struct Note {
    error: bool,
    kicker: SharedString,
    sentence: SharedString,
    action: Option<AnyElement>,
}

impl Note {
    /// Something did not arrive.
    pub fn error(sentence: impl Into<SharedString>) -> Self {
        Self { error: true, kicker: "Non arrivato".into(), sentence: sentence.into(), action: None }
    }

    /// There is nothing to show.
    pub fn empty(sentence: impl Into<SharedString>) -> Self {
        Self { error: false, kicker: "Vuoto".into(), sentence: sentence.into(), action: None }
    }

    /// Another kicker word (kept to one or two words).
    pub fn kicker(mut self, kicker: impl Into<SharedString>) -> Self {
        self.kicker = kicker.into();
        self
    }

    /// The one action ("Riprova"), after the sentence.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for Note {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let mut kicker = div().flex().flex_none().items_center().gap(dp(6.0));
        if self.error {
            kicker = kicker.child(div().flex_none().size(dp(6.0)).bg(md::c(scheme.error)));
        }
        let kicker = kicker.child(
            div()
                .id_type(identity::typography::METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .whitespace_nowrap()
                .child(SharedString::from(self.kicker.to_uppercase())),
        );
        div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(dp(12.0))
            .child(kicker)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .id_type(identity::typography::BODY)
                    .text_color(md::c(scheme.on_surface_variant))
                    .truncate()
                    .child(self.sentence),
            )
            .children(self.action)
    }
}

/// The title at the top of a screen: pixel-type title, a metadata line and the buttons.
#[derive(IntoElement)]
pub struct PageTitle {
    title: SharedString,
    meta: SharedString,
    /// A second, fainter metadata line (the downloads folder).
    detail: SharedString,
    actions: Vec<AnyElement>,
    margin: f32,
}

impl PageTitle {
    /// A screen's title (Libreria, Scaricati).
    pub fn screen(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            meta: SharedString::default(),
            detail: SharedString::default(),
            actions: Vec::new(),
            margin: SPACE_6,
        }
    }

    /// The page's canvas margin (`components::frame`).
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    /// The line under the title (counts, duration, space used): already ready.
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = meta.into();
        self
    }

    /// A second line under the metadata, already ready.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = detail.into();
        self
    }

    /// A page button, in reading order.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for PageTitle {
    /// The reference design's screen title: `headlineMedium` bold over the `bodyMedium` meta, the actions below.
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let title = div()
            .md_sized(md::type_::TITLE_LARGE, 28.0)
            .text_color(md::title_color())
            .truncate()
            .child(self.title);
        let mut text = div().flex().flex_col().gap(dp(4.0)).min_w_0().child(title);
        if !self.meta.is_empty() {
            text = text.child(div().md(md::type_::BODY_MEDIUM).text_color(md::body_color()).child(self.meta));
        }
        if !self.detail.is_empty() {
            text = text.child(
                div().md(md::type_::BODY_SMALL).text_color(md::body_color()).truncate().child(self.detail),
            );
        }
        let mut column = div()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(16.0))
            .px(dp(self.margin))
            .pt(dp(24.0))
            .pb(dp(8.0))
            .child(text);
        if !self.actions.is_empty() {
            column =
                column.child(div().flex().flex_wrap().items_center().gap(dp(8.0)).children(self.actions));
        }
        column
    }
}
