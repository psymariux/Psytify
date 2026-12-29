//! PersonRow: a person in a list on a slab: the portrait, the name and the status under it: «Sta ascoltando …» with a dot
//! in the action colour while the friend listens, «In pausa: …» without the dot, else `@name`. Actions on the right
//! (Accetta, Rifiuta, Aggiungi…) do not start the row's gesture.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, div,
};
use psytify_design::identity::{self, typography};
use psytify_design::tokens::size::cover::ART_ROW;
use psytify_design::tokens::space::SPACE_3;

use super::control::{OnClick, Preview, wire, with_click, with_secondary_click};
use super::tile::Cover;
use super::track_row::row_hover_fill;
use crate::md::shape::inset_ring;
use crate::theme::{IdText, dp, geist_weight, md, r};

/// The second line: the person's status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// `@name` (or another quiet line: «Richiesta inviata»).
    Plain(SharedString),
    /// Listening now: the dot and the text («Sta ascoltando Title · Artist»).
    Live(SharedString),
}

#[derive(IntoElement)]
pub struct PersonRow {
    id: ElementId,
    avatar: Option<SharedString>,
    name: SharedString,
    status: Status,
    actions: Vec<AnyElement>,
    preview: Preview,
    on_click: Option<OnClick>,
    on_menu: Option<OnClick>,
}

impl PersonRow {
    /// The right button: the page opens the person's quick actions where the click was.
    pub fn on_menu(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, status: Status) -> Self {
        Self {
            id: id.into(),
            avatar: None,
            name: name.into(),
            status,
            actions: Vec::new(),
            preview: Preview::Live,
            on_click: None,
            on_menu: None,
        }
    }

    /// The avatar's address (the placeholder in the circle until it arrives, or if there is none).
    pub fn avatar(mut self, url: Option<SharedString>) -> Self {
        self.avatar = url;
        self
    }

    /// An action on the right (a kit button), in reading order.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    /// The row's gesture (open the profile).
    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

/// An action that must not start the row's gesture too.
fn isolated(action: AnyElement) -> AnyElement {
    div()
        .flex_none()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(action)
        .into_any_element()
}

impl RenderOnce for PersonRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let wired = wire(&self.id, false, self.preview, window, cx);
        let v = wired.visual;
        let status = match self.status {
            Status::Plain(text) => div()
                .id_type(typography::SECONDARY_BODY)
                .text_color(md::soft())
                .truncate()
                .child(text)
                .into_any_element(),
            Status::Live(text) => div()
                .flex()
                .items_center()
                .gap(dp(6.0))
                .min_w_0()
                .child(div().flex_none().size(dp(6.0)).rounded(r(identity::shape::ROUND)).bg(md::primary()))
                .child(
                    div()
                        .min_w_0()
                        .id_type(typography::SECONDARY_BODY)
                        .text_color(md::on_surface())
                        .truncate()
                        .child(text),
                )
                .into_any_element(),
        };
        let mut row = wired
            .element
            .relative()
            .h(dp(crate::md::ROW_H))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(dp(SPACE_3))
            .px(dp(SPACE_3))
            .child(Cover::new(ART_ROW).url(self.avatar).named(self.name.clone()).circle())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id_type(typography::TRACK_TITLE)
                            .font_weight(geist_weight(600))
                            .text_color(md::on_surface())
                            .truncate()
                            .child(self.name),
                    )
                    .child(status),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(dp(SPACE_3))
                    .children(self.actions.into_iter().map(isolated)),
            )
            .child(inset_ring(identity::lacquer::ROW, wired.focus.clone(), v.force_ring))
            .rounded(r(identity::lacquer::ROW));
        if v.pressed {
            row = row.bg(md::c(md::scheme().surface_container_highest));
        } else if v.hover_t > 0.0 {
            row = row.bg(md::alpha(row_hover_fill(), v.hover_t));
        }
        with_click(with_secondary_click(row, self.on_menu), self.on_click)
    }
}
