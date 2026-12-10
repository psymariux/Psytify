//! The row of a setting: on the left the name (`TYPE_TRACK_TITLE`) and a short explanation (`TYPE_ARTIST`,
//! within the running-text measure), on the right the control (a switch, a choice, a button or a value). At
//! least [`SETTING_ROW_MIN_H`] tall, with `SPACE_6` each side (pages add the rest of their frame margin), so
//! the rows of a group share one measure. The explanation may wrap: the control stays centred vertically.
//!
//! A group of rows sits under a section heading (`section::section_heading`); between two groups there is a
//! 1 AP separator (`setting_gap`), as the art direction asks.

use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::tokens::color::{LINE_STRONG, TEXT_SECONDARY, TEXT_TERTIARY};
use psytify_design::tokens::size::TRACK_ROW_DENSE_H;
use psytify_design::tokens::space::{SPACE_2, SPACE_4, SPACE_5, SPACE_6};
use psytify_design::tokens::type_::{TYPE_ARTIST, TYPE_BODY, TYPE_META};

use super::frame::measure;
use crate::md::shape::notch_box;
use crate::theme::{TypeStyle, col, dp};

/// The least height of a row: a track row plus `SPACE_5`, so name and explanation fit two lines with their
/// margin.
pub const SETTING_ROW_MIN_H: f32 = crate::md::ROW_H + SPACE_5;

#[derive(IntoElement)]
pub struct SettingRow {
    label: SharedString,
    description: SharedString,
    /// The explanation is an error (in `TEXT_ERROR`).
    error: bool,
    control: Option<AnyElement>,
}

impl SettingRow {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), description: SharedString::default(), error: false, control: None }
    }

    /// The explanation under the name, ready made.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = description.into();
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// The control on the right.
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        use crate::theme::md::{self, MdText};
        // The reference design's SettingScreen row: the title in bodyLarge, the explanation muted under it.
        let mut text = div().flex_1().min_w_0().flex().flex_col().gap(dp(2.0)).child(
            div().md_sized(md::type_::BODY_LARGE, 16.0).text_color(md::on_surface()).child(self.label),
        );
        if !self.description.is_empty() {
            let tint = if self.error { md::c(md::scheme().error) } else { md::on_surface_variant() };
            text = text.child(
                div()
                    .max_w(measure(TYPE_ARTIST))
                    .md(md::type_::BODY_SMALL)
                    .text_color(tint)
                    .child(self.description),
            );
        }
        div()
            .w_full()
            .min_h(dp(SETTING_ROW_MIN_H))
            .flex()
            .items_center()
            .gap(dp(SPACE_6))
            .px(dp(SPACE_6))
            .py(dp(SPACE_4))
            .child(text)
            .children(self.control.map(|control| div().flex_none().flex().items_center().child(control)))
    }
}

/// The space between two groups of rows (the reference design separates them with room, not lines).
pub fn setting_gap() -> gpui::Div {
    div().w_full().h(dp(SPACE_5))
}

/// A group's label (D-013): the section's mono label, `"02 — INTERFACCIA"`, in `text-secondary`.
pub fn setting_label(number: u32, title: SharedString, margin: f32) -> gpui::Div {
    use crate::theme::IdText;
    use crate::theme::md;
    div()
        .w_full()
        .h(dp(40.0))
        .flex()
        .items_end()
        .px(dp(margin))
        .pb(dp(8.0))
        .id_type(psytify_design::identity::typography::METADATA)
        .text_color(md::c(md::scheme().on_surface_variant))
        .child(super::section::numbered(number, &title))
}

/// A group's title (D-017, Quiet): the section-title role at its small size in `text-primary`, no number,
/// no rule; space above it separates the groups.
pub fn setting_title(title: SharedString, margin: f32) -> gpui::Div {
    use psytify_design::identity::typography::SECTION_TITLE;

    use crate::theme::IdText;
    use crate::theme::md;
    div()
        .w_full()
        .h(dp(56.0))
        .flex()
        .items_end()
        .px(dp(margin))
        .pb(dp(SPACE_2))
        .id_type(SECTION_TITLE)
        .text_size(dp(SECTION_TITLE.min_size))
        .text_color(md::c(md::scheme().on_surface))
        .child(title)
}

/// A drawn key: the name in `TYPE_META` in a 1 AP `LINE_STRONG` box (like the search field's «Ctrl K» hint).
pub fn key_cap(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .relative()
        .px(dp(SPACE_2))
        .type_role(TYPE_META)
        .text_color(col(TEXT_TERTIARY))
        .child(notch_box(0, None, Some(col(LINE_STRONG))))
        .child(div().relative().child(text.into()))
}

/// The dense row of a shortcut: what it does on the left, the keys on the right.
pub fn shortcut_row(what: impl Into<SharedString>, keys: &[&'static str]) -> gpui::Div {
    div()
        .w_full()
        .h(dp(TRACK_ROW_DENSE_H))
        .flex()
        .items_center()
        .gap(dp(SPACE_6))
        .px(dp(SPACE_6))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .type_role(TYPE_BODY)
                .text_color(col(TEXT_SECONDARY))
                .child(what.into()),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(dp(SPACE_2))
                .children(keys.iter().map(|key| key_cap(*key))),
        )
}

/// A soft key (D-017): the name in `TYPE_META` on a faint `text-primary` wash with `S` corners, no box.
pub fn soft_key_cap(text: impl Into<SharedString>) -> gpui::Div {
    use crate::theme::md;
    div()
        .px(dp(SPACE_2))
        .py(dp(2.0))
        .rounded(crate::theme::r(psytify_design::identity::shape::S))
        .bg(md::alpha(md::scheme().on_surface, 0.08))
        .type_role(TYPE_META)
        .text_color(md::on_surface_variant())
        .child(text.into())
}

/// [`shortcut_row`] with soft keys (D-017).
pub fn soft_shortcut_row(what: impl Into<SharedString>, keys: &[&'static str]) -> gpui::Div {
    div()
        .w_full()
        .h(dp(TRACK_ROW_DENSE_H))
        .flex()
        .items_center()
        .gap(dp(SPACE_6))
        .px(dp(SPACE_6))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .type_role(TYPE_BODY)
                .text_color(col(TEXT_SECONDARY))
                .child(what.into()),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(dp(SPACE_2))
                .children(keys.iter().map(|key| soft_key_cap(*key))),
        )
}

/// Where a row sits in its card: the card rounds only the outer corners of the first and the last row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardPlace {
    pub first: bool,
    pub last: bool,
}

/// A category of Settings: the icon in a tonal circle, the name, a one-line summary of what is set and the
/// chevron. The rows of the list together form one card (`place`); a click opens the category.
#[derive(IntoElement)]
pub struct SettingCategory {
    id: gpui::ElementId,
    icon: crate::md::icons::Glyph,
    title: SharedString,
    summary: SharedString,
    place: CardPlace,
    margin: f32,
    /// The Moonlit row (D-017), see [`SettingCategory::soft`].
    soft: bool,
    on_click: Option<super::control::OnClick>,
}

/// The height of a category row.
pub const CATEGORY_ROW_H: f32 = 72.0;

impl SettingCategory {
    pub fn new(
        id: impl Into<gpui::ElementId>,
        icon: crate::md::icons::Glyph,
        title: impl Into<SharedString>,
        summary: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            title: title.into(),
            summary: summary.into(),
            place: CardPlace { first: true, last: true },
            margin: SPACE_6,
            soft: false,
            on_click: None,
        }
    }

    /// The Moonlit row (D-017, Quiet): no card behind the rows and no hairline between them; each row is
    /// its own soft shape that shows on hover (`TILE` corners), and space groups them.
    pub fn soft(mut self) -> Self {
        self.soft = true;
        self
    }

    pub fn place(mut self, place: CardPlace) -> Self {
        self.place = place;
        self
    }

    /// The page's canvas margin: the card sits inside it.
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for SettingCategory {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use gpui::prelude::FluentBuilder as _;

        use crate::md::icons::{self, Icon};
        use crate::theme::md::{self, MdText};
        let scheme = md::scheme();
        let wired = super::control::wire(&self.id, false, super::control::Preview::Live, window, cx);
        let v = wired.visual;
        let radius = if self.soft {
            crate::theme::r(psytify_design::identity::shape::TILE)
        } else {
            dp(md::round(md::shape::MENU))
        };
        let layer = if v.pressed {
            Some(md::pressed_layer(scheme.on_surface))
        } else if v.hover_t > 0.0 {
            Some(md::hover_layer(scheme.on_surface, v.hover_t * 2.0))
        } else {
            None
        };
        let badge = div()
            .flex_none()
            .size(dp(40.0))
            .rounded_full()
            .bg(md::c(scheme.secondary_container))
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(self.icon, md::c(scheme.on_secondary_container)).size(22.0));
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(dp(2.0))
            .child(
                div().md(md::type_::TITLE_MEDIUM).text_color(md::on_surface()).truncate().child(self.title),
            )
            .child(
                div()
                    .md(md::type_::BODY_SMALL)
                    .text_color(md::on_surface_variant())
                    .truncate()
                    .child(self.summary),
            );
        let mut row = wired
            .element
            .relative()
            .w_full()
            .h(dp(CATEGORY_ROW_H))
            .flex()
            .items_center()
            .gap(dp(16.0))
            .px(dp(16.0))
            .when(!self.soft, |row| row.bg(md::c(scheme.surface_container_low)))
            .when(self.soft, |row| row.rounded(radius))
            .when(!self.soft && self.place.first, |row| row.rounded_t(radius))
            .when(!self.soft && self.place.last, |row| row.rounded_b(radius))
            .child(badge)
            .child(text)
            .child(Icon::new(icons::ARROW_FORWARD_IOS, md::on_surface_variant()).size(16.0));
        if let Some(layer) = layer {
            row = row.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .when(self.soft, |l| l.rounded(radius))
                    .when(!self.soft && self.place.first, |l| l.rounded_t(radius))
                    .when(!self.soft && self.place.last, |l| l.rounded_b(radius))
                    .bg(layer),
            );
        }
        if !self.place.last && !self.soft {
            // The hairline between two rows, from the text's edge.
            row = row.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(dp(72.0))
                    .right_0()
                    .h(dp(1.0))
                    .bg(md::c(scheme.outline_variant).opacity(0.5)),
            );
        }
        if self.soft {
            row = row.child(crate::md::shape::inset_ring(
                psytify_design::identity::shape::TILE,
                wired.focus.clone(),
                v.force_ring,
            ));
        }
        div().w_full().px(dp(self.margin)).child(super::control::with_click(row, self.on_click))
    }
}
