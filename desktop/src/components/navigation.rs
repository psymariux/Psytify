//! NavigationItem (barra laterale) e Tabs (in pagina).
//!
//! NavigationItem (D-013): 36 dp, radius `S`, icon 16, label body 14. Rest `text-secondary`; hover and
//! selected `text-primary` on a `surface` fill, selected with a 2 dp `accent` bar on the left edge that grows
//! in the component timing. Tabs are a row of filter tags.

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity;
use psytify_design::tokens::motion::{MOTION_BASE, MOTION_GLIDE, Motion};
use psytify_design::tokens::space::SPACE_4;

use super::badge::{Badge, BadgeKind};
use super::control::{OnClick, Preview, wire, with_click};
use super::indicators::{Equalizer, PlayState};
use super::tooltip::with_tooltip;
use crate::md::shape::inset_ring;
use crate::theme::md;
use crate::theme::{IdText, dp, r};

#[derive(IntoElement)]
pub struct NavigationItem {
    id: ElementId,
    label: SharedString,
    icon: &'static str,
    icon_selected: Option<&'static str>,
    selected: bool,
    disabled: bool,
    count: Option<u32>,
    live: Option<PlayState>,
    rail: bool,
    height: f32,
    /// The Moonlit look (D-017, D-021): a soft filled row for the selected item, no bar or dot.
    soft: bool,
    /// The list draws the selected fill itself ([`gliding_pill`]).
    bare: bool,
    preview: Preview,
    on_click: Option<OnClick>,
}

impl NavigationItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            icon_selected: None,
            selected: false,
            disabled: false,
            count: None,
            live: None,
            rail: false,
            height: identity::space::CONTROL,
            soft: false,
            bare: false,
            preview: Preview::Live,
            on_click: None,
        }
    }

    /// The Moonlit look (D-017, reworked by D-021): no fill at rest (a faint wash under the pointer), the
    /// selected item on a soft filled row with `TILE` corners (a step of `text-primary` over its ground, so it
    /// reads on the window and on the laid-over sidebar alike) with its label and glyph in `text-primary`; a
    /// 20 dp glyph and a 15 dp label. Selection is the fill, the filled glyph and the colour together.
    pub fn soft(mut self) -> Self {
        self.soft = true;
        self
    }

    /// The selected fill is the list's own pill, which glides between its rows ([`gliding_pill`]).
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Full variant of the icon, used when the entry is selected.
    pub fn icon_selected(mut self, icon: &'static str) -> Self {
        self.icon_selected = Some(icon);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }

    /// What this destination plays is on air: the live bars at its right end (D-055).
    pub fn live(mut self, live: Option<PlayState>) -> Self {
        self.live = live;
        self
    }

    /// Compact rail: icon only.
    pub fn rail(mut self, rail: bool) -> Self {
        self.rail = rail;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    /// Row height in dp (`identity::space::CONTROL`, 36, by default).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The soft item's washes of `text-primary` on the black room (D-021, D-055): the selected row comes out as
/// `surface-elevated`, then the row under the pointer, and pressed.
pub const SOFT_SELECTED: f32 = 0.16;
pub const SOFT_HOVER: f32 = 0.105;
pub const SOFT_PRESSED: f32 = 0.21;

/// The selected bar grows in the component timing (`identity::motion::COMPONENT`); reduced motion cuts it.
const BAR_MOTION: Motion = Motion {
    ms: identity::motion::COMPONENT.default_ms,
    curve: psytify_design::tokens::motion::Curve::EaseOut,
};

impl RenderOnce for NavigationItem {
    /// The identity navigation item (D-013): 36 dp, radius `S`, icon 16 and label body 14, 12 dp apart. Rest
    /// `text-secondary`; hover `text-primary` on a `surface` fill; selected `text-primary` 500 on `surface`
    /// with a 2 dp `accent` bar on the left edge (inset 8 dp, grown in 210 ms); pressed `surface-elevated`;
    /// inset focus ring. The rail keeps the same item as a square.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = md::scheme();
        let wired = wire(&self.id, self.disabled, self.preview, window, cx);
        let v = wired.visual;
        let lit = self.selected || v.hover_t > 0.0 || v.pressed;
        let color = if self.disabled {
            md::alpha(scheme.on_surface, 0.38)
        } else if lit {
            md::c(scheme.on_surface)
        } else {
            md::soft()
        };
        let fill = if self.soft {
            if v.pressed {
                Some(md::alpha(scheme.on_surface, SOFT_PRESSED))
            } else if self.selected && !self.bare {
                Some(md::alpha(scheme.on_surface, SOFT_SELECTED + SOFT_HOVER * 0.3 * v.hover_t))
            } else if v.hover_t > 0.0 {
                Some(md::alpha(scheme.on_surface, SOFT_HOVER * v.hover_t))
            } else {
                None
            }
        } else if v.pressed {
            Some(md::c(scheme.surface_container_highest))
        } else if self.selected {
            Some(md::c(scheme.surface))
        } else if v.hover_t > 0.0 {
            Some(md::alpha(scheme.surface, v.hover_t))
        } else {
            None
        };
        // The current destination: filled glyph in the accent beside a `text-primary` label (D-049).
        let icon_color =
            if self.soft && self.selected && !self.disabled { md::c(scheme.primary) } else { color };
        let icon = if self.selected { self.icon_selected.unwrap_or(self.icon) } else { self.icon };
        let glyph = crate::md::icons::for_sprite(icon).unwrap_or(crate::md::icons::HOME);
        let bar_t = crate::motion::follow(
            (self.id.clone(), "bar"),
            if self.selected { 1.0 } else { 0.0 },
            BAR_MOTION,
            window,
            cx,
        );
        let weight = if self.selected || self.soft { 500 } else { 400 };
        let radius = if self.soft { identity::shape::TILE } else { identity::shape::S };
        let glyph_side = if self.soft { 22.0 } else { identity::space::ICON_SMALL };
        let mut row = wired
            .element
            .relative()
            .h(dp(self.height))
            .flex()
            .items_center()
            .rounded(r(radius))
            .text_color(color)
            .id_type(identity::typography::BODY)
            .font_weight(crate::theme::geist_weight(weight))
            .child(crate::md::icons::Icon::new(glyph, icon_color).size(glyph_side));
        if self.soft {
            row = row.text_size(dp(identity::typography::TRACK_TITLE.max_size));
        }
        let label = self.label.clone();
        if self.rail {
            row = row.w(dp(self.height)).justify_center();
        } else {
            row = row.w_full().px(dp(12.0)).gap(dp(12.0)).child(div().flex_1().truncate().child(self.label));
            if let Some(state) = self.live {
                row = row.child(div().flex_none().child(Equalizer::new(state)));
            }
            if let Some(count) = self.count {
                row = row.child(Badge::new(count.to_string(), BadgeKind::Count));
            }
        }
        if let Some(fill) = fill {
            row = row.bg(fill);
        }
        if !self.soft && bar_t > 0.0 {
            let full = (self.height - 16.0).max(0.0);
            row = row.child(
                div()
                    .absolute()
                    .left_0()
                    .top(dp((self.height - full * bar_t) / 2.0))
                    .w(dp(2.0))
                    .h(dp(full * bar_t))
                    .bg(md::c(scheme.primary)),
            );
        }
        let row = with_click(
            row.child(inset_ring(radius.min(self.height / 2.0), wired.focus.clone(), v.force_ring)),
            if self.disabled { None } else { self.on_click },
        );
        if self.rail { with_tooltip(row, label, None) } else { row }
    }
}

/// The selected row's fill as one pill that glides between the rows of a list (D-054). `selected` is the row chosen,
/// if it is in the list: when it is not, the pill fades where it was. Rows are `height` tall, `pitch` apart; the
/// caller places the pill's column over the first row.
pub fn gliding_pill(
    id: &'static str,
    selected: Option<usize>,
    (width, height, pitch): (Option<f32>, f32, f32),
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let last = window.use_keyed_state((id, 0usize), cx, |_, _: &mut gpui::Context<Option<usize>>| selected);
    let (row, was_shown) = last.update(cx, |last, _| {
        let before = *last;
        if selected.is_some() {
            *last = selected;
        }
        (last.unwrap_or(0), before.is_some())
    });
    let shown = crate::motion::follow(
        (id, 1usize),
        if selected.is_some() { 1.0 } else { 0.0 },
        MOTION_BASE,
        window,
        cx,
    );
    // It appears where it is chosen, it does not fly in from the first row.
    let glide = if was_shown && shown > 0.0 { MOTION_GLIDE } else { Motion { ms: 0, ..MOTION_GLIDE } };
    let at = crate::motion::follow((id, 2usize), row as f32, glide, window, cx);
    let pill = div()
        .absolute()
        .top(dp(at * pitch))
        .h(dp(height))
        .rounded(r(identity::shape::TILE))
        .bg(md::alpha(md::scheme().on_surface, SOFT_SELECTED * shown));
    match width {
        Some(width) => pill.w(dp(width)),
        None => pill.left_0().right_0(),
    }
}

/// Callback for selecting a tab (index).
type OnSelect = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Una scheda.
#[derive(Clone)]
pub struct Tab {
    pub id: ElementId,
    pub label: SharedString,
    pub disabled: bool,
}

impl Tab {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), disabled: false }
    }
}

/// Row of tabs; `selected` is the active index. `preview` forces the state of the tab `preview_ix`.
#[derive(IntoElement)]
pub struct Tabs {
    tabs: Vec<Tab>,
    selected: usize,
    /// Side padding of each tab, in dp (`SPACE_4`; the sidebar uses `SPACE_3` to keep its left edge).
    inset: f32,
    previews: Vec<(usize, Preview)>,
    /// The Moonlit pills (D-017) instead of the D-013 tags.
    pills: bool,
    on_select: Option<OnSelect>,
}

impl Tabs {
    pub fn new(tabs: Vec<Tab>, selected: usize) -> Self {
        Self { tabs, selected, inset: SPACE_4, previews: Vec::new(), pills: false, on_select: None }
    }

    /// The tabs as Moonlit filter pills (D-017, `Chip::pill`): same keys, focus and selection.
    pub fn pills(mut self) -> Self {
        self.pills = true;
        self
    }

    pub fn inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }

    pub fn preview(mut self, index: usize, preview: Preview) -> Self {
        self.previews.push((index, preview));
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Tabs {
    /// The reference design draws every filter and tab strip as a row of chips (`ChipGroup`): the selected one filled.
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut row =
            div().flex().items_center().gap(dp(8.0)).py(dp(8.0)).px(dp(self.inset - 16.0).max(dp(0.0)));
        for (ix, tab) in self.tabs.iter().enumerate() {
            let preview = self.previews.iter().find(|(i, _)| *i == ix).map_or(Preview::Live, |(_, p)| *p);
            let mut chip = crate::md::chip::Chip::new(tab.id.clone(), tab.label.clone())
                .selected(ix == self.selected)
                .disabled(tab.disabled)
                .preview(preview);
            if self.pills {
                chip = chip.pill();
            }
            if let Some(on_select) = self.on_select.clone() {
                chip = chip.on_click(move |_, w, c| on_select(ix, w, c));
            }
            row = row.child(chip);
        }
        row
    }
}
