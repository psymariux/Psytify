//! Select (choice from a list): a flat key with the chosen value and a down arrow, which opens below it a menu
//! (`MenuPanel`) with the options; the chosen one has a tick. For quality, sleep timer, equaliser presets.
//!
//! The menu belongs to the component: the open/closed state sits in a state per id (`use_keyed_state`), so a
//! Select also works inside a page in `.cached()` (the state change redraws only the view that
//! contains it). Open, a transparent scrim over the whole window closes the menu on an outside click; Esc
//! closes it and returns the focus to the button. The scrim and the menu sit above the rest (`deferred`, priority
//! `Z_MENU`), inside the window.

use crate::components::press::Press as _;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Pixels, RenderOnce, SharedString, Styled, Window, anchored, canvas, deferred, div, point,
    px,
};
use psytify_design::identity::lacquer::KEY;
use psytify_design::identity::{space, typography};
use psytify_design::tokens::space::{SPACE_2, SPACE_3, SPACE_4};
use psytify_design::tokens::z::Z_MENU;

use super::control::{Preview, wire};
use super::menu::{MenuItem, MenuPanel, popup};
use crate::theme::{IdText, dp, geist_weight, md};

/// Callback con l'indice dell'opzione scelta.
pub type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;

struct SelectState {
    open: bool,
    /// Where the button is (from the last draw): the menu opens below it.
    bounds: Bounds<Pixels>,
    menu: FocusHandle,
}

#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    options: Vec<SharedString>,
    selected: Option<usize>,
    /// The button's text when no option is chosen («Personalizzato»).
    placeholder: SharedString,
    min_width: Option<f32>,
    disabled: bool,
    preview: Preview,
    /// Gallery only: the drawn menu open.
    force_open: bool,
    on_select: Option<OnSelect>,
}

impl Select {
    pub fn new(id: impl Into<ElementId>, options: Vec<SharedString>, selected: Option<usize>) -> Self {
        Self {
            id: id.into(),
            options,
            selected,
            placeholder: SharedString::default(),
            min_width: None,
            disabled: false,
            preview: Preview::Live,
            force_open: false,
            on_select: None,
        }
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn min_width(mut self, dp: f32) -> Self {
        self.min_width = Some(dp);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx: &mut Context<SelectState>| {
            SelectState { open: false, bounds: Bounds::default(), menu: cx.focus_handle() }
        });
        let (open, bounds, menu_focus) = {
            let s = state.read(cx);
            (s.open || self.force_open, s.bounds, s.menu.clone())
        };
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let trigger_focus = wired.focus.clone();
        let ink = md::on_surface().opacity(if self.disabled { 0.45 } else { 1.0 });
        let value = self
            .selected
            .and_then(|ix| self.options.get(ix).cloned())
            .unwrap_or_else(|| self.placeholder.clone());
        let mut content = div()
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(dp(SPACE_3))
            .id_type(typography::BODY)
            .font_weight(geist_weight(500))
            .text_color(ink)
            .child(div().whitespace_nowrap().child(value))
            .child(crate::md::icons::Icon::new(crate::md::icons::KEYBOARD_ARROW_DOWN, ink).size(20.0));
        if let Some(width) = self.min_width {
            content = content.min_w(dp(width));
        }
        // The button records where it is, to open the menu right below it.
        let measure = {
            let state = state.clone();
            canvas(move |bounds, _, cx| state.update(cx, |s, _| s.bounds = bounds), |_, (), _, _| {})
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
        };
        let mut trigger = trigger(wired, open, content).child(measure);
        if !self.disabled {
            let toggle = state.clone();
            let menu = menu_focus.clone();
            trigger = trigger.on_press(move |_, window, cx| {
                let opened = toggle.update(cx, |s, cx| {
                    s.open = !s.open;
                    cx.notify();
                    s.open
                });
                if opened {
                    window.focus(&menu, cx);
                }
            });
        }

        let mut root = div().relative().flex_none().child(trigger);
        if open && !self.disabled {
            let close_veil = state.clone();
            let size = window.viewport_size();
            // An outside click closes the menu and does not reach what is underneath.
            let veil = deferred(
                anchored().position(point(px(0.0), px(0.0))).child(
                    div()
                        .w(size.width)
                        .h(size.height)
                        .occlude()
                        .on_mouse_down(MouseButton::Left, {
                            let close = close_veil.clone();
                            move |_, _, cx| close.update(cx, close_menu)
                        })
                        .on_mouse_down(MouseButton::Right, move |_, _, cx| close_veil.update(cx, close_menu)),
                ),
            )
            .with_priority(usize::from(Z_MENU));
            let mut panel = MenuPanel::new();
            for (ix, label) in self.options.iter().enumerate() {
                let choose = state.clone();
                let on_select = self.on_select.clone();
                let back = trigger_focus.clone();
                panel = panel.item(
                    MenuItem::new(
                        (self.id.clone(), SharedString::from(format!("option-{ix}"))),
                        label.clone(),
                    )
                    .checked(self.selected == Some(ix))
                    .on_click(move |_, window, cx| {
                        choose.update(cx, close_menu);
                        window.focus(&back, cx);
                        if let Some(f) = &on_select {
                            f(ix, window, cx);
                        }
                    }),
                );
            }
            let escape = state.clone();
            let back = trigger_focus;
            let menu = div()
                .track_focus(&menu_focus)
                .occlude()
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        escape.update(cx, close_menu);
                        window.focus(&back, cx);
                        cx.stop_propagation();
                    }
                })
                .child(panel);
            let at = point(bounds.origin.x, bounds.origin.y + bounds.size.height + dp(SPACE_2));
            root = root.child(veil).child(popup(
                ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "menu".into()),
                at,
                menu,
            ));
        }
        root
    }
}

/// The flat key: a tint that deepens under the pointer and while open.
fn trigger(wired: super::control::Wired, open: bool, content: gpui::Div) -> gpui::Stateful<gpui::Div> {
    let super::control::Wired { element, visual, focus } = wired;
    let scheme = md::scheme();
    let t = if visual.pressed || open { 1.0 } else { visual.hover_t };
    let ring = if visual.force_ring {
        crate::md::shape::static_ring(KEY)
    } else {
        crate::md::shape::focus_ring(KEY, focus)
    };
    element
        .relative()
        .flex_none()
        .h(dp(space::CONTROL_LARGE))
        .flex()
        .items_center()
        .rounded(dp(KEY))
        .bg(md::c(md::lerp(scheme.surface_container_high, scheme.surface_container_highest, t)))
        .child(content.pl(dp(SPACE_4)).pr(dp(SPACE_3)))
        .child(ring)
}

fn close_menu(state: &mut SelectState, cx: &mut Context<SelectState>) {
    if state.open {
        state.open = false;
        cx.notify();
    }
}
