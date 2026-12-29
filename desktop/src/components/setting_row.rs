//! The rows of Settings. They lie on slabs, one for each group (`PageFrame::slab_row`): on the left the name and a short
//! explanation, on the right the control (a switch, a choice, a button or a value). The explanation may wrap: the
//! control stays centred beside it.

use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity::lacquer::{CARD_TITLE, ROW, SECTION};
use psytify_design::identity::space::{S2, S3, S4, S6};
use psytify_design::identity::typography;

use super::control::{OnClick, Preview, wire, with_click};
use super::frame::measure;
use crate::md::icons::{self, Glyph, Icon};
use crate::md::shape::inset_ring;
use crate::theme::{DisplayText as _, IdText, dp, geist_weight, md};

/// The least height of a row, so name and explanation fit two lines with their margin.
pub const SETTING_ROW_MIN_H: f32 = 72.0;

#[derive(IntoElement)]
pub struct SettingRow {
    label: SharedString,
    description: SharedString,
    /// The explanation is an error.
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
        let mut text = div().flex_1().min_w_0().flex().flex_col().gap(dp(2.0)).child(
            div()
                .id_type(typography::TRACK_TITLE)
                .font_weight(geist_weight(600))
                .text_color(md::on_surface())
                .child(self.label),
        );
        if !self.description.is_empty() {
            let tint = if self.error { md::c(md::scheme().error) } else { md::soft() };
            text = text.child(
                div()
                    .max_w(measure(psytify_design::tokens::type_::TYPE_BODY))
                    .id_type(typography::SECONDARY_BODY)
                    .text_color(tint)
                    .child(self.description),
            );
        }
        div()
            .w_full()
            .min_h(dp(SETTING_ROW_MIN_H))
            .flex()
            .items_center()
            .gap(dp(S6))
            .px(dp(S4))
            .py(dp(S3))
            .child(text)
            .children(self.control.map(|control| div().flex_none().flex().items_center().child(control)))
    }
}

/// The air between two groups, over the next one's title.
pub fn setting_gap() -> gpui::Div {
    div().w_full().h(dp(S2))
}

/// A group's title, printed on the table over its slab.
pub fn setting_title(title: SharedString, margin: f32) -> gpui::Div {
    div()
        .w_full()
        .h(dp(56.0))
        .flex()
        .items_end()
        .px(dp(margin))
        .pb(dp(S3))
        .display(SECTION.at(21.0))
        .text_color(md::on_surface())
        .child(title)
}

/// A key drawn small: its name on a tint.
fn key_cap(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .min_w(dp(26.0))
        .h(dp(26.0))
        .px(dp(S2))
        .flex()
        .items_center()
        .justify_center()
        .rounded(dp(ROW * 0.6))
        .bg(md::c(md::scheme().surface_container_high))
        .id_type(typography::METADATA)
        .font_weight(geist_weight(500))
        .text_color(md::on_surface())
        .child(text.into())
}

/// The row of a shortcut: what it does on the left, the keys on the right.
pub fn shortcut_row(what: impl Into<SharedString>, keys: &[&'static str]) -> gpui::Div {
    div()
        .w_full()
        .h(dp(40.0))
        .flex()
        .items_center()
        .gap(dp(S6))
        .px(dp(S4))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .id_type(typography::BODY)
                .text_color(md::on_surface())
                .child(what.into()),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(dp(S2 - 2.0))
                .children(keys.iter().map(|key| key_cap(*key))),
        )
}

/// A category of Settings: its icon, the name, a line on what is set there. A click opens it.
#[derive(IntoElement)]
pub struct SettingCategory {
    id: gpui::ElementId,
    icon: Glyph,
    title: SharedString,
    summary: SharedString,
    on_click: Option<OnClick>,
}

/// The height of a category row.
pub const CATEGORY_ROW_H: f32 = 72.0;
/// The side of its icon's ground.
const BADGE: f32 = 44.0;

impl SettingCategory {
    pub fn new(
        id: impl Into<gpui::ElementId>,
        icon: Glyph,
        title: impl Into<SharedString>,
        summary: impl Into<SharedString>,
    ) -> Self {
        Self { id: id.into(), icon, title: title.into(), summary: summary.into(), on_click: None }
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for SettingCategory {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, false, Preview::Live, window, cx);
        let v = wired.visual;
        let badge = div()
            .flex_none()
            .size(dp(BADGE))
            .rounded(dp(ROW))
            .bg(md::c(scheme.surface_container_high))
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(self.icon, md::primary()).size(24.0));
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().display(CARD_TITLE).text_color(md::on_surface()).truncate().child(self.title))
            .child(
                div()
                    .id_type(typography::SECONDARY_BODY)
                    .text_color(md::soft())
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
            .gap(dp(S4))
            .px(dp(S3))
            .rounded(dp(ROW))
            .child(badge)
            .child(text)
            .child(Icon::new(icons::ARROW_FORWARD_IOS, md::soft()).size(16.0));
        if v.pressed {
            row = row.bg(md::c(scheme.surface_container_highest));
        } else if v.hover_t > 0.0 {
            row = row.bg(md::alpha(scheme.surface_container_high, v.hover_t));
        }
        with_click(row.child(inset_ring(ROW, wired.focus.clone(), v.force_ring)), self.on_click)
    }
}
