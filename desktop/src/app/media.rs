//! The media slot: one place for the cover and the clip in the side panel. The clip takes the cover's place: the slot
//! keeps the cover's size, and once the clip's first frame is there the well of the window's single `VideoStage` shows
//! it whole, with its own proportions, centred (a 16:9 clip in a square slot has bars of the ground above and below, so
//! nothing is cut and nothing moves when the clip comes or goes). Until the first frame, and when the clip fails or is
//! switched off, the slot shows the cover. A small Cover / Video switch sits on the slot when the track has a clip.
//! Swapping faces fades the new face in, a quarter at a time, in `MOTION_BASE`; reduced motion cuts.

use gpui::{AnyElement, App, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div};
use psytify_design::tokens::motion::MOTION_BASE;
use psytify_design::tokens::space::SPACE_2;

use crate::components::segments::Segments;
use crate::components::tile::LiveCover;
use crate::theme::dp;

#[cfg(feature = "video")]
use crate::video::stage::{Surface, VideoStage, Well};

/// Frames of the dissolve.
const DISSOLVE_FRAMES: u32 = 4;

/// Cells of every 4 still veiled `elapsed` ms into a dissolve: 4, 3, 2, 1, then none. Pure.
pub fn dissolve_veil(elapsed: Option<u32>) -> u8 {
    let Some(elapsed) = elapsed else { return 0 };
    let frame = (elapsed * DISSOLVE_FRAMES / MOTION_BASE.ms.max(1)).min(DISSOLVE_FRAMES);
    u8::try_from(DISSOLVE_FRAMES - frame).unwrap_or(0)
}

/// The dissolve's veil for the face of the slot `id`: which face shows is `video`, and a change starts a dissolve.
/// Asked at every draw, also while the slot itself is not drawn (the stage draws it only with the clip), so the
/// clip's arrival dissolves in. Pure but for the keyed state.
pub fn face_veil(id: &'static str, video: bool, window: &mut Window, cx: &mut App) -> u8 {
    dissolve_veil(crate::motion::since_change(
        gpui::ElementId::Name(format!("{id}-face").into()),
        video,
        MOTION_BASE.ms,
        window,
        cx,
    ))
}

/// Called with the face asked for (`true`: the clip).
pub type OnToggle = std::rc::Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// What a media slot shows.
pub struct Slot {
    /// The element id prefix (the dissolve and the switch keep their state under it).
    pub id: &'static str,
    /// The slot's box in dp: the cover's side, or the clip's 16:9 box.
    pub width: f32,
    pub height: f32,
    pub cover_url: Option<SharedString>,
    /// The track has an offered clip (the switch shows).
    pub has_video: bool,
    /// The person wants the clip (the switch's chosen face): it may still be on its way.
    pub wanted: bool,
    /// The clip's frames show: wanted, and the first frame is there.
    #[cfg_attr(not(feature = "video"), allow(dead_code))]
    pub video: bool,
    /// The dissolve's veil, from `face_veil` (cells covered of every 4).
    pub covered: u8,
    pub on_toggle: OnToggle,
    /// The slot's corner radius in dp, the sleeve's.
    pub radius: f32,
    /// The ground under the clip: what shows above and below a frame that does not fill the slot, so the slot
    /// still reads as the cover's place.
    #[cfg_attr(not(feature = "video"), allow(dead_code))]
    pub ground: Hsla,
}

/// The slot with its switch; with the `video` feature the clip face is the stage's well in `surface`.
#[cfg_attr(not(feature = "video"), allow(unused_variables))]
pub fn media_slot(
    slot: Slot,
    #[cfg(feature = "video")] stage: Option<(&gpui::Entity<VideoStage>, Surface)>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let covered = slot.covered;
    let face: AnyElement = match () {
        #[cfg(feature = "video")]
        () if slot.video && stage.is_some() => {
            let Some((stage, surface)) = stage else { return div().into_any_element() };
            let scale = window.scale_factor() * crate::theme::zoom();
            stage.update(cx, |stage, _| {
                stage.set_surface_px(crate::video::size::device(slot.width, slot.height, scale));
            });
            let shape =
                Well { width: slot.width, height: slot.height, radius: slot.radius, ground: slot.ground };
            stage.read(cx).well(surface, shape, covered).into_any_element()
        }
        () => {
            let cover = LiveCover::new(
                gpui::ElementId::Name(format!("{}-cover", slot.id).into()),
                slot.width.min(slot.height),
                slot.cover_url.clone(),
            )
            .radius(slot.radius);
            // Back from the clip: the cover fades in.
            div().relative().opacity(1.0 - f32::from(covered) / 4.0).child(cover).into_any_element()
        }
    };
    let mut root = div().relative().flex_none().w(dp(slot.width)).h(dp(slot.height)).child(face);
    if slot.has_video {
        let toggle = slot.on_toggle.clone();
        root = root.child(
            div().absolute().top(dp(SPACE_2)).right(dp(SPACE_2)).child(
                Segments::new(format!("{}-switch", slot.id), ["Cover", "Video"], usize::from(slot.wanted))
                    .on_select(move |ix, window, cx| toggle(ix == 1, window, cx)),
            ),
        );
    }
    root.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dissolve_uncovers_a_quarter_per_frame_then_rests() {
        assert_eq!(dissolve_veil(None), 0);
        assert_eq!(dissolve_veil(Some(0)), 4);
        assert_eq!(dissolve_veil(Some(40)), 3);
        assert_eq!(dissolve_veil(Some(80)), 2);
        assert_eq!(dissolve_veil(Some(159)), 1);
        assert_eq!(dissolve_veil(Some(160)), 0);
    }
}
