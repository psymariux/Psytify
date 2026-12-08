//! Select (choice from a list): a secondary button with the chosen value and a down arrow, which opens
//! below it a kit menu (`MenuPanel`) with the options; the chosen one has a tick. It is for where the
//! The former client had a segmented choice or a menu of durations (quality, sleep timer, equaliser
//! presets): the art direction has no segments or pills.
//!
//! The menu belongs to the component: the open/closed state sits in a state per id (`use_keyed_state`), so a
//! Select also works inside a page in `.cached()` (the state change redraws only the view that
//! contains it). Open, a transparent scrim over the whole window closes the menu on an outside click; Esc
//! closes it and returns the focus to the button. The scrim and the menu sit above the rest (`deferred`, priority
//! `Z_MENU`), inside the window.

use std::rc::Rc;

use gpui::{
    App, Bounds, Context, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored,
    canvas, deferred, div, point, px,
};
use psytify_design::tokens::color::{ICON_ACTIVE, ICON_DISABLED, ICON_IDLE};
use psytify_design::tokens::shape::NOTCH_1;
use psytify_design::tokens::size::CONTROL_H;
use psytify_design::tokens::space::{SPACE_2, SPACE_3, SPACE_4};
use psytify_design::tokens::type_::TYPE_NAV;
use psytify_design::tokens::z::Z_MENU;

use super::button::{ButtonKind, Paint, button_look, pressable};
use super::control::{Preview, wire};
use super::menu::{MenuItem, MenuPanel, popup};
use crate::theme::{Ap, TypeStyle, dp};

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
    /// The Moonlit trigger (D-017), see [`Select::pill`].
    pill: bool,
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
            pill: false,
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

    /// The Moonlit trigger (D-017): a soft pill (a faint `text-primary` wash, no border, `PILL` ends) with
    /// the value and the arrow; the menu, keys and focus are the same.
    pub fn pill(mut self) -> Self {
        self.pill = true;
        self
    }

    /// The gallery shows it open without a click.
    pub fn open(mut self, open: bool) -> Self {
        self.force_open = open;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ap = Ap::of(window);
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx: &mut Context<SelectState>| {
            SelectState { open: false, bounds: Bounds::default(), menu: cx.focus_handle() }
        });
        let (open, bounds, menu_focus) = {
            let s = state.read(cx);
            (s.open || self.force_open, s.bounds, s.menu.clone())
        };
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let trigger_focus = wired.focus.clone();
        let look =
            Paint::eased(wired.visual, |v| button_look(ButtonKind::Secondary, v, self.disabled, open, false));
        let text = look.text;
        let icon_tint = if self.disabled {
            ICON_DISABLED
        } else if open || wired.visual.hovered {
            ICON_ACTIVE
        } else {
            ICON_IDLE
        };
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
            .px(dp(SPACE_4))
            .type_role(TYPE_NAV)
            .text_color(text)
            .child(div().whitespace_nowrap().child(value))
            .child(
                crate::md::icons::Icon::new(
                    crate::md::icons::KEYBOARD_ARROW_DOWN,
                    crate::theme::col(icon_tint),
                )
                .size(20.0),
            );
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
        let mut trigger = if self.pill {
            pill_trigger(wired, open, self.disabled, content).child(measure)
        } else {
            pressable(wired, (None, dp(CONTROL_H)), NOTCH_1, look, ap, content).child(measure)
        };
        if !self.disabled {
            let toggle = state.clone();
            let menu = menu_focus.clone();
            trigger = trigger.on_click(move |_, window, cx| {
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

/// The pill trigger (D-017): a faint wash that rises on hover and while open, `PILL` ends, the outset ring.
fn pill_trigger(
    wired: super::control::Wired,
    open: bool,
    disabled: bool,
    content: gpui::Div,
) -> gpui::Stateful<gpui::Div> {
    use psytify_design::identity;

    use crate::theme::md;
    let super::control::Wired { element, visual, focus } = wired;
    let scheme = md::scheme();
    let wash = if disabled {
        0.03
    } else if visual.pressed || open {
        0.14
    } else {
        0.06 + 0.05 * visual.hover_t
    };
    let ring = if visual.force_ring {
        crate::md::shape::static_ring(identity::shape::PILL)
    } else {
        crate::md::shape::focus_ring(identity::shape::PILL, focus)
    };
    element
        .relative()
        .flex_none()
        .h(dp(identity::space::CONTROL_LARGE))
        .flex()
        .items_center()
        .rounded(crate::theme::r(identity::shape::PILL))
        .bg(md::alpha(scheme.on_surface, wash))
        .child(content.pl(dp(SPACE_4 + 2.0)).pr(dp(SPACE_3)))
        .child(ring)
}

fn close_menu(state: &mut SelectState, cx: &mut Context<SelectState>) {
    if state.open {
        state.open = false;
        cx.notify();
    }
}
