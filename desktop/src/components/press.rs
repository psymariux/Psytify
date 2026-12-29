//! The feedback sound of a press: every clickable element of the app takes its handler through
//! [`Press::on_press`], which plays «Stile 1» before the handler runs.

use std::time::{Duration, Instant};

use gpui::{App, ClickEvent, Global, StatefulInteractiveElement, Window};

/// Nested clickable elements hear one click, and so does a fast double press.
const MIN_INTERVAL: Duration = Duration::from_millis(45);

struct ClickSound {
    /// Reads the preference and asks the core for the sound.
    play: Box<dyn Fn(&App)>,
    last: Option<Instant>,
}

impl Global for ClickSound {}

/// Without this (tests, gallery) presses are silent.
pub fn install(cx: &mut App, play: impl Fn(&App) + 'static) {
    cx.set_global(ClickSound { play: Box::new(play), last: None });
}

fn click(cx: &mut App) {
    if !cx.has_global::<ClickSound>() {
        return;
    }
    let now = Instant::now();
    let sound = cx.global_mut::<ClickSound>();
    if sound.last.is_some_and(|last| now.duration_since(last) < MIN_INTERVAL) {
        return;
    }
    sound.last = Some(now);
    (cx.global::<ClickSound>().play)(cx);
}

pub trait Press: StatefulInteractiveElement {
    /// [`StatefulInteractiveElement::on_click`], with the sound.
    fn on_press(self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click(move |event, window, cx| {
            click(cx);
            handler(event, window, cx);
        })
    }
}

impl<T: StatefulInteractiveElement> Press for T {}
