//! Page parts shared by the lists: the section header and the status row, as tall as a track row
//! (`crate::md::ROW_H`) so they sit in a `uniform_list` together with the rows, and the page title that
//! sits above the list.
//!
//! A screen's title (Libreria, Scaricati) is the editorial header: a numbered mono label ("01 — LIBRERIA"),
//! the title, a mono meta line, the page's buttons and a hairline. Sections continue the numbering ("02 —
//! PLAYLIST"). The name of an object (album, artist, playlist, «Brani che ti piacciono») is not a screen
//! title: it sits in `PageHeader` (`page_header.rs`).

use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity;
use psytify_design::tokens::space::SPACE_6;

use super::separator::Separator;
use crate::theme::md;
use crate::theme::{IdText, dp};

/// A mono label of the identity (D-013): `"02 — RECENTI"`, metadata role, upper case, `text-secondary`. The
/// number is the page's own count: the page header is 01 and its sections continue from 02.
pub fn numbered(number: u32, title: &str) -> SharedString {
    SharedString::from(format!("{number:02} — {}", title))
}

/// Section header: one mono line, `"02 — RECENTI"`, as tall as a row so the list stays uniform. The label
/// sits on the row's foot (12 dp under it); `meta` is the count («3 brani»), empty if not needed, in the same
/// mono label after the title. A shelf adds its arrows and a Ghost action at the right.
pub fn section_heading(number: u32, title: SharedString, meta: SharedString) -> gpui::Div {
    section_heading_at(number, title, meta, SPACE_6)
}

/// [`section_heading`] with the page's canvas margin (`components::frame`).
pub fn section_heading_at(number: u32, title: SharedString, meta: SharedString, margin: f32) -> gpui::Div {
    let scheme = md::scheme();
    let mut heading = div()
        .h(dp(crate::md::ROW_H))
        .w_full()
        .flex_none()
        .flex()
        .items_end()
        .gap(dp(identity::space::S3))
        .px(dp(margin))
        // The label sits in a box as tall as a control, so a Ghost action or the arrows at the right share
        // its centre line; the text stays 12 dp over the row's foot.
        .pb(dp(identity::space::S3 - (identity::space::CONTROL - identity::typography::METADATA.line) / 2.0))
        .id_type(identity::typography::METADATA)
        .text_color(md::c(scheme.on_surface_variant))
        .child(label_box(div().min_w_0().whitespace_nowrap().truncate().child(numbered(number, &title))));
    if !meta.is_empty() {
        heading = heading.child(label_box(div().flex_none().child(meta)));
    }
    heading
}

/// A plain section title (D-017, the Moonlit Home): the section-title role in `text-primary`, no number, no
/// rule, as tall as a row so a list stays uniform; the title sits near the row's foot, and a shelf adds its
/// arrows and a Ghost action at the right on the same centre line.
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
                .id_type(identity::typography::SECTION_TITLE)
                .text_size(dp(22.0))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(md::c(scheme.on_surface))
                .child(title),
        ))
}

/// [`title_at`] with a quiet count or note after the title (`meta`, a mono label; empty if not needed), for
/// the sections of a list whose rows are not uniform (profile, news).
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

/// A plain section title for a uniform list (D-017): [`title_at`]'s look, as tall as a row (`ROW_H`) so it
/// sits in a `uniform_list` with the rows; `meta` (a count, empty if not needed) follows in a quiet mono
/// label. A shelf or a page adds its actions at the right on the same centre line.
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
                .id_type(identity::typography::SECTION_TITLE)
                .text_size(dp(identity::typography::SECTION_TITLE.max_size))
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
                .child(self.kicker),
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

/// The title at the top of a screen (D-013): the editorial header. Row 1 is the mono label `"01 — LIBRERIA"`;
/// row 2 the page title (26/600); then an optional mono meta line, the page's buttons and a hairline under the
/// block, between the margins, with 24 dp under it.
#[derive(IntoElement)]
pub struct PageTitle {
    title: SharedString,
    meta: SharedString,
    /// A second, fainter metadata line (the downloads folder).
    detail: SharedString,
    actions: Vec<AnyElement>,
    margin: f32,
    /// The Moonlit title (D-017): no number, no hairline.
    plain: bool,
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
            plain: false,
            beside: false,
        }
    }

    /// The Moonlit title (D-017): the title alone (no numbered label), the mono meta and the buttons under
    /// it, and space instead of the hairline.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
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
                .id_type(identity::typography::METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .truncate()
                .child(text)
        };
        let mut text = div().flex().flex_col().gap(dp(identity::space::S2)).min_w_0();
        if !self.plain {
            text = text.child(mono(numbered(1, &self.title)));
        }
        let mut title = div().id_type(identity::typography::PAGE_TITLE);
        if self.plain {
            title = title.text_size(dp(identity::typography::PAGE_TITLE.max_size));
        }
        text = text.child(title.text_color(md::c(scheme.on_surface)).truncate().child(self.title));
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
            .pt(dp(if self.plain { identity::space::S6 } else { identity::space::S5 }))
            .child(text);
        if !self.actions.is_empty() {
            let gap = if self.plain { identity::space::S3 } else { identity::space::S2 };
            column = column.child(
                div()
                    .pt(dp(if self.plain { identity::space::S2 } else { 0.0 }))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(dp(gap))
                    .children(self.actions),
            );
        }
        if self.plain {
            return column.pb(dp(identity::space::S3));
        }
        column.child(div().w_full().pb(dp(identity::space::S5)).child(Separator::horizontal()))
    }
}
