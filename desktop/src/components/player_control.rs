//! PlayerControl: the transport group (D-020). Shuffle, previous and next as light outline glyphs, play/pause
//! as the dark pill (`surface-elevated`, its glyph `text-primary`, 40 dp tall or 56 dp on the stage), three-state
//! repeat (off, all, one). The accent only on shuffle and repeat when on, always with the dot.
//! Play and pause swap through one in-between frame (`icon_play_pause`).

use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, canvas, div};
use psytify_design::sprite;
use psytify_design::tokens::color::STATE_ON;
use psytify_design::tokens::motion::SPRITE_FRAME_MIN_MS;
use psytify_design::tokens::shape::NOTCH_1;
use psytify_design::tokens::size::CONTROL_H_LARGE;
use psytify_design::tokens::space::SPACE_3;

use super::control::{OnClick, Preview};
use super::icon_button::IconButton;
use crate::md::shape::paint_notch_ring;
use crate::theme::{Ap, col, dp};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    Stopped,
    Playing,
    Loading,
}

/// The play pulse when playback starts: a lime ring one AP wide grows 1, 2, then 3 AP past the button in three
/// stepped frames (`PULSE_FRAME_MS` each, 150 ms in all, within `MOTION_BASE`). `None` at rest. Pure.
pub fn pulse_grow(elapsed: Option<u32>) -> Option<u32> {
    match elapsed? / PULSE_FRAME_MS {
        frame @ 0..=2 => Some(frame + 1),
        _ => None,
    }
}

/// The play pill's width over its height (D-020).
const PILL_RATIO: f32 = 1.4;

/// How long one pulse frame lasts.
const PULSE_FRAME_MS: u32 = 50;

#[derive(IntoElement)]
pub struct PlayerControl {
    id: SharedString,
    transport: Transport,
    shuffle: bool,
    repeat: Repeat,
    disabled: bool,
    play_size: f32,
    play_preview: Preview,
    on_play: Option<OnClick>,
    on_shuffle: Option<OnClick>,
    on_previous: Option<OnClick>,
    on_next: Option<OnClick>,
    on_repeat: Option<OnClick>,
}

impl PlayerControl {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            transport: Transport::Stopped,
            shuffle: false,
            repeat: Repeat::Off,
            disabled: false,
            play_size: CONTROL_H_LARGE,
            play_preview: Preview::Live,
            on_play: None,
            on_shuffle: None,
            on_previous: None,
            on_next: None,
            on_repeat: None,
        }
    }

    pub fn transport(mut self, transport: Transport) -> Self {
        self.transport = transport;
        self
    }

    pub fn shuffle(mut self, on: bool) -> Self {
        self.shuffle = on;
        self
    }

    pub fn repeat(mut self, repeat: Repeat) -> Self {
        self.repeat = repeat;
        self
    }

    /// Empty queue: everything disabled.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The play button's side in dp (40 in the player bar, 56 on the stage).
    pub fn play_size(mut self, side: f32) -> Self {
        self.play_size = side;
        self
    }

    pub fn play_preview(mut self, preview: Preview) -> Self {
        self.play_preview = preview;
        self
    }

    pub fn on_play(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_shuffle(
        mut self,
        handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_shuffle = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_previous(
        mut self,
        handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_previous = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_next(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_next = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn on_repeat(mut self, handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_repeat = Some(std::rc::Rc::new(handler));
        self
    }
}

/// Connects the callback, if any, to a button.
fn wired(button: IconButton, handler: Option<OnClick>) -> IconButton {
    match handler {
        Some(handler) => button.on_click(move |event, window, cx| handler(event, window, cx)),
        None => button,
    }
}

impl RenderOnce for PlayerControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = |suffix: &str| SharedString::from(format!("{}-{suffix}", self.id));
        let playing = self.transport == Transport::Playing;
        let swapping = crate::motion::since_change(id("glyph"), playing, SPRITE_FRAME_MIN_MS, window, cx);
        let play_icon = match (swapping, playing) {
            (Some(_), _) => sprite::ICON_PLAY_PAUSE,
            (None, true) => sprite::ICON_PAUSE,
            (None, false) => sprite::ICON_PLAY,
        };
        // Playback starting (not stopping, not the first draw) sends a ring out of the button.
        let pulse = crate::motion::since_change(id("pulse"), playing, 3 * PULSE_FRAME_MS, window, cx);
        let ring = if playing { pulse_grow(pulse) } else { None };
        let fill = crate::theme::md::c(crate::theme::md::scheme().surface_container_highest);
        let mut play = IconButton::new(id("play"), play_icon)
            .pill(self.play_size * PILL_RATIO, fill)
            .size(self.play_size)
            .disabled(self.disabled)
            .loading(self.transport == Transport::Loading)
            .preview(self.play_preview)
            .tooltip(
                if self.transport == Transport::Playing { "Pausa" } else { "Riproduci" },
                Some("Spazio"),
            );
        if let Some(handler) = self.on_play {
            play = play.on_click(move |e, w, c| handler(e, w, c));
        }
        let play = match ring {
            Some(grow) => div()
                .relative()
                .child(play)
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let ap = Ap::of(window);
                            let (origin, side) = (ap.n(grow), ap.n(2 * grow));
                            let grown = gpui::Bounds::new(
                                bounds.origin - gpui::point(origin, origin),
                                bounds.size + gpui::size(side, side),
                            );
                            paint_notch_ring(window, grown, NOTCH_1, ap, col(STATE_ON));
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .into_any_element(),
            None => play.into_any_element(),
        };
        let repeat_icon =
            if self.repeat == Repeat::One { sprite::ICON_REPEAT_ONE } else { sprite::ICON_REPEAT };
        div()
            .flex()
            .items_center()
            .gap(dp(SPACE_3))
            .child(wired(
                IconButton::new(id("shuffle"), sprite::ICON_SHUFFLE)
                    .selected(self.shuffle)
                    .disabled(self.disabled)
                    .tooltip("Casuale", Some("Ctrl S")),
                self.on_shuffle,
            ))
            .child(wired(
                IconButton::new(id("prev"), crate::md::icons::ICON_PREVIOUS_LINE)
                    .disabled(self.disabled)
                    .tooltip("Precedente", Some("Ctrl ←")),
                self.on_previous,
            ))
            .child(play)
            .child(wired(
                IconButton::new(id("next"), crate::md::icons::ICON_NEXT_LINE)
                    .disabled(self.disabled)
                    .tooltip("Successivo", Some("Ctrl →")),
                self.on_next,
            ))
            .child(wired(
                IconButton::new(id("repeat"), repeat_icon)
                    .selected(self.repeat != Repeat::Off)
                    .disabled(self.disabled)
                    .tooltip("Ripeti", Some("Ctrl R")),
                self.on_repeat,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_play_pulse_grows_a_ring_for_three_frames_and_then_rests() {
        assert_eq!(pulse_grow(None), None);
        assert_eq!(pulse_grow(Some(0)), Some(1));
        assert_eq!(pulse_grow(Some(PULSE_FRAME_MS)), Some(2));
        assert_eq!(pulse_grow(Some(2 * PULSE_FRAME_MS + 49)), Some(3));
        assert_eq!(pulse_grow(Some(3 * PULSE_FRAME_MS)), None);
        const { assert!(3 * PULSE_FRAME_MS <= psytify_design::tokens::motion::MOTION_BASE.ms) };
    }
}
