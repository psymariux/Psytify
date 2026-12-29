//! One choice among a few, all in sight: a slab with a key for each, the chosen one in the action colour. On the table it
//! is a piece of lacquer with its lip and shadow ([`Segments::table`]); on a picture it is a plain slab.

use crate::components::press::Press as _;
use std::rc::Rc;

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use psytify_design::identity::lacquer::{KEY, ROW};
use psytify_design::identity::typography;

use super::control::{Preview, wire};
use crate::md::lacquer::Lacquer as _;
use crate::md::progress::Spinner;
use crate::md::shape::focus_ring;
use crate::theme::{IdText, dp, geist_weight, md};

type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Between the slab's edge and its keys, dp.
const RIM: f32 = 3.0;

#[derive(IntoElement)]
pub struct Segments {
    id: SharedString,
    labels: Vec<SharedString>,
    chosen: usize,
    waiting: bool,
    table: bool,
    on_select: Option<OnSelect>,
}

impl Segments {
    pub fn new(
        id: impl Into<SharedString>,
        labels: impl IntoIterator<Item = impl Into<SharedString>>,
        chosen: usize,
    ) -> Self {
        let labels = labels.into_iter().map(Into::into).collect();
        Self { id: id.into(), labels, chosen, waiting: false, table: false, on_select: None }
    }

    /// A piece of lacquer on the table, as tall as the keys of the title bar.
    pub fn table(mut self) -> Self {
        self.table = true;
        self
    }

    /// What was chosen is still on its way: its key turns.
    pub fn waiting(mut self, waiting: bool) -> Self {
        self.waiting = waiting;
        self
    }

    /// Called with the place of the key pressed; the chosen one does nothing.
    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Segments {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (scheme, planes) = (md::scheme(), md::planes());
        let (height, pad, role) = if self.table {
            (30.0, 13.0, typography::SECONDARY_BODY)
        } else {
            (28.0, 11.0, typography::METADATA)
        };
        let outer = if self.table { KEY } else { ROW };
        let corner = outer - RIM;
        let mut slab =
            div().flex_none().flex().gap(dp(2.0)).p(dp(RIM)).rounded(dp(outer)).bg(md::c(planes.slab));
        if self.table {
            slab = slab.key_edge(md::c(planes.lip), md::c(planes.shadow), 0.0);
        }
        for (ix, label) in self.labels.into_iter().enumerate() {
            let id = ElementId::Name(format!("{}-{label}", self.id).into());
            let chosen = self.chosen == ix;
            // The chosen key stays a stop of the keyboard: switched off it would drop the focus its own click gave it.
            let wired = wire(&id, false, Preview::Live, window, cx);
            let (ground, ink) = if chosen {
                (planes.mark, planes.on_mark)
            } else {
                (md::lerp(planes.slab, planes.raised, wired.visual.hover_t), scheme.on_surface)
            };
            let ring = focus_ring(corner, wired.focus.clone());
            let key = wired
                .element
                .relative()
                .h(dp(height))
                .px(dp(pad))
                .flex()
                .items_center()
                .gap(dp(7.0))
                .rounded(dp(corner))
                .bg(md::c(ground))
                .id_type(role)
                .font_weight(geist_weight(600))
                .text_color(md::c(ink))
                .whitespace_nowrap()
                .children((chosen && self.waiting).then(|| Spinner::new().side(14.0).color(md::c(ink))))
                .child(label)
                .child(ring);
            slab = slab.child(match self.on_select.clone() {
                Some(handler) if !chosen => {
                    key.on_press(move |_, window, cx| handler(ix, window, cx)).into_any_element()
                }
                _ => key.cursor_default().into_any_element(),
            });
        }
        slab
    }
}
