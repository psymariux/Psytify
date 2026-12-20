//! Menu and context menu: a panel `MENU_W` wide with 32 dp entries. The panel (`MenuPanel`) is pure
//! drawing; `popup` anchors it to the pointer, above everything, inside the window.

use gpui::{
    Anchor, AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, Point, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
};
use psytify_design::sprite;
use psytify_design::tokens::motion::MOTION_FAST;
use psytify_design::tokens::size::MENU_W;

use super::control::{OnClick, Preview, wire, with_click};
use crate::motion::Appear;
use crate::theme::md::{self, MdText};
use crate::theme::{dp, to_dp};

/// The most a menu panel takes of the window's height.
pub const MENU_MAX_H_SHARE: f32 = 0.8;

#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    label: SharedString,
    icon: Option<&'static str>,
    shortcut: Option<SharedString>,
    checked: bool,
    disabled: bool,
    destructive: bool,
    submenu: bool,
    preview: Preview,
    on_click: Option<OnClick>,
}

impl MenuItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: false,
            disabled: false,
            destructive: false,
            submenu: false,
            preview: Preview::Live,
            on_click: None,
        }
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    pub fn submenu(mut self, submenu: bool) -> Self {
        self.submenu = submenu;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for MenuItem {
    /// Material 3 `DropdownMenuItem`: 48 dp, leading icon 24 in `onSurfaceVariant`, `bodyLarge`-ish label
    /// (the reference design's menus use `bodyMedium`), trailing shortcut; hover = state layer.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let (icon_tint, text) = if self.disabled {
            (md::alpha(scheme.on_surface, 0.38), md::alpha(scheme.on_surface, 0.38))
        } else if self.destructive {
            (md::c(scheme.error), md::c(scheme.error))
        } else {
            (md::c(scheme.on_surface_variant), md::c(scheme.on_surface))
        };
        let icon_name = if self.checked { Some(sprite::ICON_CHECK) } else { self.icon };
        let icon_col = div().w(dp(24.0)).flex_none().children(
            icon_name
                .and_then(crate::md::icons::for_sprite)
                .map(|g| crate::md::icons::Icon::new(g, icon_tint)),
        );
        let mut row = wired
            .element
            .relative()
            .flex_none()
            .h(dp(48.0))
            .w_full()
            .flex()
            .items_center()
            .gap(dp(12.0))
            .px(dp(12.0))
            .text_color(text)
            .md(md::type_::BODY_MEDIUM)
            .child(icon_col)
            .child(div().flex_1().truncate().child(self.label));
        if let Some(shortcut) = self.shortcut {
            row = row.child(div().md(md::type_::BODY_SMALL).text_color(md::body_color()).child(shortcut));
        }
        if self.submenu {
            row = row.child(
                crate::md::icons::Icon::new(crate::md::icons::ARROW_FORWARD_IOS, icon_tint).size(16.0),
            );
        }
        if !self.disabled {
            let t = if v.pressed || v.force_ring { 1.0 } else { v.hover_t };
            if t > 0.0 {
                row = row.bg(md::alpha(scheme.on_surface, 0.08 * t));
            }
        }
        with_click(row, if self.disabled { None } else { self.on_click })
    }
}

/// Pannello del menu: fill `SURFACE_RAISED`, bordo `LINE_STRONG`, tacca 2, ombra dura di 2 AP.
#[derive(IntoElement)]
pub struct MenuPanel {
    id: ElementId,
    children: Vec<AnyElement>,
}

impl MenuPanel {
    pub fn new() -> Self {
        Self { id: "menu-panel".into(), children: Vec::new() }
    }

    /// Sets the element id used for scroll/state tracking (must be unique when two panels render together).
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    pub fn item(mut self, item: MenuItem) -> Self {
        self.children.push(item.into_any_element());
        self
    }

    /// Any element in the panel (a list that scrolls its entries).
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    /// Separatore fra gruppi: 1 AP con `SPACE_2` sopra e sotto.
    pub fn separator(mut self) -> Self {
        let line = div().h(dp(1.0)).w_full().bg(md::c(md::scheme().outline_variant));
        self.children.push(div().flex_none().py(dp(8.0)).child(line).into_any_element());
        self
    }
}

impl Default for MenuPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for MenuPanel {
    /// Material 3 menu surface: `surfaceContainer`, 4 dp corners (the reference design's account menu: 16), 8 dp
    /// vertical padding, tonal elevation only (no shadow).
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        // At most `MENU_MAX_H_SHARE` of the window tall: a taller list scrolls instead of overflowing.
        let max_h = to_dp(window.viewport_size().height) * MENU_MAX_H_SHARE;
        div()
            .id(self.id)
            .relative()
            .w(dp(MENU_W))
            .max_h(dp(max_h))
            .overflow_y_scroll()
            .py(dp(8.0))
            .flex()
            .flex_col()
            .rounded(dp(md::shape::CARD))
            .bg(md::c(scheme.surface_container_high))
            .children(self.children)
    }
}

/// Anchors an element at the point `at` (top-left corner), above the rest and inside the window. It appears
/// with opacity and a 2 AP drop in `MOTION_FAST`; `id` keeps that move to one per opening.
pub fn popup(
    id: impl Into<ElementId>,
    at: Point<gpui::Pixels>,
    content: impl IntoElement,
) -> impl IntoElement {
    popup_leaving(id, at, content, None)
}

/// [`popup`] on its way out at `exit` (0 just closed, 1 gone): it fades and rises back.
pub fn popup_leaving(
    id: impl Into<ElementId>,
    at: Point<gpui::Pixels>,
    content: impl IntoElement,
    exit: Option<f32>,
) -> impl IntoElement {
    let appear = Appear::new(id, MOTION_FAST, 2, content);
    let appear = match exit {
        Some(progress) => appear.exiting(progress),
        None => appear,
    };
    deferred(
        anchored()
            .position(at)
            .anchor(Anchor::TopLeft)
            .snap_to_window_with_margin(gpui::Edges::all(dp(8.0)))
            .child(appear),
    )
    .with_priority(psytify_design::tokens::z::Z_MENU as usize)
}
