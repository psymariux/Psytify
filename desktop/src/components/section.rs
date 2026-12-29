//! The titles of pages and of their sections, set in the display face on the table (D-057), and the status lines of the
//! lists. The name of a record, an artist or a person is not a page title: it sits in `PageHeader` (`page_header.rs`).

use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity;
use psytify_design::identity::lacquer::{PAGE, SECTION};
use psytify_design::tokens::space::SPACE_6;

use crate::theme::md;
use crate::theme::{DisplayText as _, IdText, dp};

/// A section's title. It sits near the foot of its row, and a shelf adds its keys at the right on the same centre line.
pub fn title_at(title: SharedString, margin: f32) -> gpui::Div {
    let scheme = md::scheme();
    div()
        .h(dp(crate::md::ROW_H + identity::space::S4))
        .w_full()
        .flex_none()
        .flex()
        .items_end()
        .gap(dp(identity::space::S3))
        .px(dp(margin))
        .pb(dp(identity::space::S3))
        .child(label_box(
            div()
                .min_w_0()
                .whitespace_nowrap()
                .truncate()
                .display(SECTION)
                .text_color(md::c(scheme.on_surface))
                .child(title),
        ))
}

/// [`title_at`] with a quiet count or note after the title (`meta`, empty if not needed).
pub fn title_meta_at(title: SharedString, meta: SharedString, margin: f32) -> gpui::Div {
    let heading = title_at(title, margin);
    if meta.is_empty() {
        return heading;
    }
    heading.child(label_box(
        div()
            .flex_none()
            .id_type(identity::typography::METADATA)
            .text_color(md::c(md::scheme().on_surface_variant))
            .child(meta),
    ))
}

/// [`title_at`] for a uniform list: as tall as a row (`ROW_H`), so it sits in a `uniform_list` with the rows; `meta` (a
/// count, empty if not needed) follows. A page adds its actions at the right on the same centre line.
pub fn plain_heading_at(title: SharedString, meta: SharedString, margin: f32) -> gpui::Div {
    let scheme = md::scheme();
    let mut heading = div()
        .h(dp(crate::md::ROW_H))
        .w_full()
        .flex_none()
        .flex()
        .items_end()
        .gap(dp(identity::space::S3))
        .px(dp(margin))
        .pb(dp(identity::space::S1))
        .child(label_box(
            div()
                .min_w_0()
                .whitespace_nowrap()
                .truncate()
                .display(SECTION.at(22.0))
                .text_color(md::c(scheme.on_surface))
                .child(title),
        ));
    if !meta.is_empty() {
        heading = heading.child(label_box(
            div()
                .flex_none()
                .id_type(identity::typography::METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .child(meta),
        ));
    }
    heading
}

/// A heading label in a control-tall box, centred on it.
fn label_box(label: gpui::Div) -> gpui::Div {
    label.h(dp(identity::space::CONTROL)).flex().items_center()
}

/// A status row (loading, error, a phrase that explains), as tall as the others.
pub fn note(content: impl IntoElement) -> gpui::Div {
    note_at(content, SPACE_6)
}

/// [`note`] with the page's canvas margin.
pub fn note_at(content: impl IntoElement, margin: f32) -> gpui::Div {
    div().h(dp(crate::md::ROW_H)).w_full().flex_none().flex().items_center().px(dp(margin)).child(content)
}

/// A status line of a list: one sentence that says what happened and what to do, with one action at most. Something that
/// did not arrive has the warning glyph before it: the state is a shape and a word, not a colour.
#[derive(IntoElement)]
pub struct Note {
    error: bool,
    sentence: SharedString,
    action: Option<AnyElement>,
}

impl Note {
    /// Something did not arrive.
    pub fn error(sentence: impl Into<SharedString>) -> Self {
        Self { error: true, sentence: sentence.into(), action: None }
    }

    /// There is nothing to show.
    pub fn empty(sentence: impl Into<SharedString>) -> Self {
        Self { error: false, sentence: sentence.into(), action: None }
    }

    /// The one action («Riprova»), after the sentence.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for Note {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut row = div().w_full().min_w_0().flex().items_center().gap(dp(12.0));
        if self.error {
            row =
                row.child(crate::md::icons::Icon::new(crate::md::icons::ERROR, md::on_surface()).size(20.0));
        }
        row.child(
            div()
                .min_w_0()
                .id_type(identity::typography::BODY)
                .text_color(md::on_surface())
                .truncate()
                .child(self.sentence),
        )
        .children(self.action)
    }
}

/// The title at the top of a screen: the display face, a line under it, and the page's buttons.
#[derive(IntoElement)]
pub struct PageTitle {
    title: SharedString,
    meta: SharedString,
    /// A second, fainter metadata line (the downloads folder).
    detail: SharedString,
    actions: Vec<AnyElement>,
    margin: f32,
    beside: bool,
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
            beside: false,
        }
    }

    /// The buttons at the right end of the title's own row, instead of under it.
    pub fn beside(mut self) -> Self {
        self.beside = true;
        self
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
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let mono = |text: SharedString| {
            div()
                .min_w_0()
                .id_type(identity::typography::SECONDARY_BODY)
                .text_color(md::c(scheme.on_surface_variant))
                .truncate()
                .child(text)
        };
        let mut text = div().flex().flex_col().gap(dp(identity::space::S1)).min_w_0();
        let title = div().display(PAGE).text_color(md::c(scheme.on_surface)).truncate().child(self.title);
        text = text.child(title);
        if !self.meta.is_empty() {
            text = text.child(mono(self.meta));
        }
        if !self.detail.is_empty() {
            text = text.child(
                div()
                    .min_w_0()
                    .id_type(identity::typography::SECONDARY_BODY)
                    .text_color(md::c(scheme.on_surface_variant))
                    .truncate()
                    .child(self.detail),
            );
        }
        if self.beside {
            return div()
                .flex_none()
                .w_full()
                .flex()
                .items_center()
                .gap(dp(identity::space::S3))
                .px(dp(self.margin))
                .pt(dp(identity::space::S6))
                .pb(dp(identity::space::S3))
                .child(text.flex_1())
                .children(self.actions.into_iter().map(|action| div().flex_none().child(action)));
        }
        let mut column = div()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .gap(dp(identity::space::S4))
            .px(dp(self.margin))
            .pt(dp(identity::space::S6))
            .child(text);
        if !self.actions.is_empty() {
            column = column.child(
                div()
                    .pt(dp(identity::space::S2))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(identity::space::S3))
                    .children(self.actions),
            );
        }
        column.pb(dp(identity::space::S3))
    }
}
