//! The 3D scene of the full screen (D-057): the turntable, the sleeve and the title of the song as solid things on the
//! table, under one sun that crosses it with the song. Chosen by the listener (`stage_face`), alive only while it shows:
//! closed, its thread, its device and its pictures are gone.
//!
//! `table` says what stands where and what is under the pointer, `letters` makes the title solid, `engine` traces the
//! light on a thread of its own, and [`Scene`] shows what it hands over: the whole table, each new one fading over the one
//! before, and the record over it. Linux only for now (Vulkan, the crate GPUI draws with there); elsewhere the choice is
//! not offered.

#[cfg(all(target_os = "linux", feature = "scene"))]
mod engine;
#[cfg(not(all(target_os = "linux", feature = "scene")))]
#[path = "absent.rs"]
mod engine;
#[cfg(any(test, all(target_os = "linux", feature = "scene")))]
mod letters;
mod table;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, RenderImage, Styled, Task, Window, canvas, div, px,
};
use gpui::{Bounds, Corners, point, size};
use image::{Frame, RgbaImage};
use psytify_design::tokens::color::Rgba;
use smallvec::SmallVec;
use uuid::Uuid;

use crate::motion::Tween;
use engine::Engine;
pub use table::{Board, Paint, Table, Touch, View};

/// Pixels of the picture, at most: on a larger window it is stretched a little.
const LARGEST: f32 = 2_400_000.0;
/// How long a new table takes to fade over the one before: after a jump, and when only the light has moved.
const JUMP_MS: u32 = 260;
const LIGHT_MS: u32 = 2_200;

/// The scene could not start on this computer: it is not offered again.
static ABSENT: AtomicBool = AtomicBool::new(false);

/// Whether the scene can be chosen here.
pub fn offered() -> bool {
    cfg!(all(target_os = "linux", feature = "scene")) && !ABSENT.load(Ordering::Relaxed)
}

/// Whether the title can stand on the table as letters; else it is printed beside it.
pub fn writes(title: &str) -> bool {
    #[cfg(all(target_os = "linux", feature = "scene"))]
    {
        letters::writes(title, crate::theme::GABARITO_BLACK)
    }
    #[cfg(not(all(target_os = "linux", feature = "scene")))]
    {
        let _ = title;
        false
    }
}

/// Pixels as the window wants them: blue, green, red, how opaque.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Picture {
    pub fn of(image: &RenderImage) -> Option<Self> {
        let side = image.size(0);
        let (width, height) = (u32::try_from(side.width.0).ok()?, u32::try_from(side.height.0).ok()?);
        let data = image.as_bytes(0)?.to_vec();
        (data.len() == (width * height * 4) as usize && width > 0 && height > 0).then_some(Self {
            width,
            height,
            data,
        })
    }

    /// One colour, for a song without a cover.
    pub fn plain(color: Rgba) -> Self {
        Self { width: 1, height: 1, data: vec![color.b(), color.g(), color.r(), 255] }
    }

    fn into_image(self) -> Option<Arc<RenderImage>> {
        let image = RgbaImage::from_raw(self.width, self.height, self.data)?;
        Some(Arc::new(RenderImage::new(SmallVec::from_elem(Frame::new(image), 1))))
    }

    /// The picture and its halves, down to a pixel.
    #[cfg_attr(not(all(target_os = "linux", feature = "scene")), allow(dead_code))]
    fn smaller(&self) -> Vec<Vec<u8>> {
        let (mut width, mut height) = (self.width as usize, self.height as usize);
        let mut levels = vec![self.data.clone()];
        while width > 1 || height > 1 {
            let (w, h) = ((width / 2).max(1), (height / 2).max(1));
            let from = levels.last().map_or(&self.data, |level| level);
            let mut to = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                for x in 0..w {
                    let (x1, y1) = ((x * 2 + 1).min(width - 1), (y * 2 + 1).min(height - 1));
                    for channel in 0..4 {
                        let at = |x: usize, y: usize| u32::from(from[(y * width + x) * 4 + channel]);
                        let sum = at(x * 2, y * 2) + at(x1, y * 2) + at(x * 2, y1) + at(x1, y1);
                        to.push(u8::try_from((sum + 2) / 4).unwrap_or(u8::MAX));
                    }
                }
            }
            levels.push(to);
            (width, height) = (w, h);
        }
        levels
    }
}

/// What belongs to a song: it changes with it, or when something better of it has come.
#[cfg_attr(not(all(target_os = "linux", feature = "scene")), allow(dead_code))]
#[derive(Clone)]
pub struct Set {
    pub song: Uuid,
    pub title: Arc<str>,
    pub cover: Arc<Picture>,
    /// How rough the grooves are, from the rim to the label.
    pub grooves: Vec<u8>,
    /// Psytify's mark, printed on the deck.
    pub mark: Arc<Picture>,
}

/// What the thread hands over.
#[derive(Default)]
pub struct Drawn {
    pub table: Option<Picture>,
    /// The record, and its box in the table.
    pub record: Option<(Picture, [u32; 4])>,
}

/// A table on screen, or on its way there.
struct Shown {
    image: Arc<RenderImage>,
    fade: Tween,
}

/// The scene in the window.
pub struct Scene {
    engine: Engine,
    set: Option<Arc<Set>>,
    /// The table seen and the one that fades over it.
    tables: Vec<Shown>,
    record: Option<(Arc<RenderImage>, [u32; 4])>,
    /// The size of the pictures shown.
    size: (u32, u32),
    /// Pictures that have left the screen, to take out of the window's atlas.
    gone: Vec<Arc<RenderImage>>,
    /// The song shown has changed: the next table comes at once.
    jumped: bool,
    _wake: Task<()>,
}

impl Scene {
    /// Starts the scene for the view `cx`, which is told when there is something new to show.
    pub fn open<V: 'static>(cx: &mut Context<V>) -> Option<Self> {
        let bell = Arc::new(tokio::sync::Notify::new());
        let theirs = Arc::clone(&bell);
        let Some(engine) = Engine::start(move || theirs.notify_one()) else {
            ABSENT.store(true, Ordering::Relaxed);
            return None;
        };
        let wake = cx.spawn(async move |view, cx| {
            loop {
                bell.notified().await;
                if view.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Some(Self {
            engine,
            set: None,
            tables: Vec::new(),
            record: None,
            size: (0, 0),
            gone: Vec::new(),
            jumped: true,
            _wake: wake,
        })
    }

    /// The picture's view for a window of `window` device pixels whose part free of bars is `free`.
    pub fn view(window: (f32, f32), free: [f32; 4]) -> View {
        let shrink = (LARGEST / (window.0 * window.1).max(1.0)).sqrt().min(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = |v: f32| (v * shrink).round().max(16.0) as u32;
        View { size: (whole(window.0), whole(window.1)), free: free.map(|v| v * shrink) }
    }

    /// The song's things as they are now: `true` when the scene has them already.
    pub fn has(&self, same: impl Fn(&Set) -> bool) -> bool {
        self.set.as_deref().is_some_and(same)
    }

    pub fn give(&mut self, set: Set) {
        self.jumped |= self.set.as_ref().is_none_or(|have| have.song != set.song);
        self.set = Some(Arc::new(set));
    }

    /// What to draw from now on, and what has been drawn so far. `false` when the scene has failed.
    pub fn follow(&mut self, table: Table, playing: bool, still: bool) -> bool {
        if self.engine.failed() {
            ABSENT.store(true, Ordering::Relaxed);
            return false;
        }
        if let Some(set) = &self.set {
            self.engine.want(set, table, playing, still);
        }
        let Drawn { table, record } = self.engine.take();
        let now = Instant::now();
        if let Some(picture) = table {
            self.size = (picture.width, picture.height);
            if let Some(image) = picture.into_image() {
                let mut fade = Tween::at(if self.tables.is_empty() { 1.0 } else { 0.0 });
                fade.set(
                    1.0,
                    if still {
                        0
                    } else if self.jumped {
                        JUMP_MS
                    } else {
                        LIGHT_MS
                    },
                    now,
                );
                self.jumped = false;
                // Never more than two: one that comes while another fades takes its place.
                if self.tables.len() > 1 {
                    let under = self.tables.remove(0);
                    self.gone.push(under.image);
                    if let Some(under) = self.tables.first_mut() {
                        under.fade = Tween::at(1.0);
                    }
                }
                self.tables.push(Shown { image, fade });
            }
        }
        if let Some((picture, place)) = record
            && let Some(image) = picture.into_image()
            && let Some((old, _)) = self.record.replace((image, place))
        {
            self.gone.push(old);
        }
        true
    }

    /// There is something to look at.
    pub fn ready(&self) -> bool {
        !self.tables.is_empty()
    }

    /// The pictures, over the whole window. While a table fades over another the window keeps drawing.
    pub fn paint(&mut self, opacity: f32, window: &mut Window) -> AnyElement {
        for image in self.gone.drain(..) {
            let _ = window.drop_image(image);
        }
        let now = Instant::now();
        if self.tables.len() > 1 && !self.tables[1].fade.running(now) {
            let under = self.tables.remove(0);
            let _ = window.drop_image(under.image);
        }
        crate::motion::keep_running(window, self.tables.iter().any(|table| table.fade.running(now)));
        let whole = [0, 0, self.size.0, self.size.1];
        let mut stack = div().absolute().top_0().left_0().size_full().opacity(opacity);
        for table in &self.tables {
            stack = stack.child(layer(&table.image, whole, self.size, table.fade.value(now)));
        }
        if let Some((image, place)) = &self.record {
            stack = stack.child(layer(image, *place, self.size, 1.0));
        }
        stack.into_any_element()
    }

    /// The pictures leave the window with the scene.
    pub fn close(mut self, window: &mut Window) {
        let record = self.record.take().map(|(image, _)| image);
        for image in self.gone.drain(..).chain(self.tables.drain(..).map(|table| table.image)).chain(record) {
            let _ = window.drop_image(image);
        }
    }
}

/// A picture at its `place` in a scene of `size` pixels, which fills the window's height: while the window changes size
/// the last one stays, whole and in the middle.
fn layer(image: &Arc<RenderImage>, place: [u32; 4], scene: (u32, u32), opacity: f32) -> gpui::Div {
    let image = Arc::clone(image);
    let paint = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let scale = f32::from(bounds.size.height) / scene.1.max(1) as f32;
            let left = (f32::from(bounds.size.width) - scene.0 as f32 * scale) / 2.0;
            let [x, y, w, h] = place.map(|v| v as f32 * scale);
            let at = Bounds::new(bounds.origin + point(px(left + x), px(y)), size(px(w), px(h)));
            let _ = window.paint_image(at, at, Corners::default(), image, 0, false);
        },
    )
    .size_full();
    div().absolute().top_0().left_0().size_full().opacity(opacity).child(paint)
}

/// A colour as light (linear).
pub fn light(color: Rgba) -> [f32; 3] {
    [color.r(), color.g(), color.b()].map(|channel| {
        let c = f32::from(channel) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_halves_down_to_a_pixel() {
        let picture = Picture { width: 5, height: 2, data: (0..40).collect() };
        let sizes: Vec<_> = picture.smaller().iter().map(Vec::len).collect();
        assert_eq!(sizes, [40, 2 * 4, 4]);
        let plain = Picture { width: 4, height: 4, data: [9, 8, 7, 255].repeat(16) };
        assert!(plain.smaller().iter().all(|level| level[..4] == [9, 8, 7, 255]));
    }

    #[test]
    fn a_large_window_is_drawn_smaller_and_stretched() {
        let view = Scene::view((1440.0, 900.0), [0.0, 60.0, 1440.0, 734.0]);
        assert_eq!((view.size, view.free[3]), ((1440, 900), 734.0));
        let view = Scene::view((3840.0, 2160.0), [0.0, 60.0, 3840.0, 1994.0]);
        assert!(view.size.0 * view.size.1 <= 2_410_000 && view.size.0 > 2000, "{:?}", view.size);
        assert!((view.size.0 as f32 / view.size.1 as f32 - 16.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn light_is_linear() {
        assert_eq!(light(Rgba::rgb(255, 0, 255)), [1.0, 0.0, 1.0]);
        assert!((light(Rgba::rgb(128, 128, 128))[0] - 0.2158).abs() < 0.001);
    }
}
