//! The turntable (D-057): the one object of the full screen. The sleeve of the song lies in a pool of light with its
//! record out of it, and the needle is where the song is: it crosses the record from the rim to the label while the
//! song plays, and it can be put on another groove.
//!
//! It is also a sundial. The light turns round the table with the song, so the shadows fall to the right at its start,
//! straight down in the middle and to the left at its end.
//!
//! This module draws it and knows where its parts are; `app::stage_view` says when.

use std::f32::consts::TAU;
use std::sync::Arc;

use gpui::{
    Bounds, Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, RenderImage, SharedString,
    StrokeOptions, Window, fill, point, px, size,
};
use image::{Frame, Rgba, RgbaImage};
use psytify_design::identity::lacquer::{GROOVE_IN, GROOVE_OUT, LABEL, RECORD};
use smallvec::SmallVec;

use super::record::{
    needle_at, paint_disc_shadow, paint_on_record, paint_record, paint_sleeve_shadow, played_at,
};
use crate::theme::{dp, md};
use crate::world::Look;

/// How far out of its sleeve the record lies, over the side of the sleeve: its whole label is out.
pub const OUT: f32 = 0.72;
/// The table's width over the side of the sleeve: sleeve, record and the foot of the arm.
pub const WIDTH: f32 = 1.76;

/// Where the arm turns, from the centre of the record and over its radius; and how long it is.
const PIVOT: (f32, f32) = (0.98, -0.86);
const ARM: f32 = 1.22;
/// Where the arm waits, off the record (radians, clockwise from the right).
const REST: f32 = 1.501;

/// The pool of light: its centre, from the corner of the sleeve, and its radius, over the side of the sleeve.
const POOL: (f32, f32) = (0.80, 0.5);
const POOL_R: f32 = 1.03;
/// How much the pool opens with the bass, at most.
const POOL_BEAT: f32 = 0.022;

/// The longest shadow, over the side of the sleeve, and how far the light turns to each side of the song's middle.
const SHADOW: f32 = 0.085;
const SWING: f32 = 1.0;

/// Where the table is, in window pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The sleeve.
    pub sleeve: Bounds<Pixels>,
    /// How far out the record is, over the side of the sleeve.
    pub out: f32,
}

impl Place {
    pub fn side(&self) -> f32 {
        f32::from(self.sleeve.size.width)
    }

    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        point(self.sleeve.origin.x + px(self.side() * x), self.sleeve.origin.y + px(self.side() * y))
    }

    pub fn radius(&self) -> f32 {
        self.side() * RECORD
    }

    pub fn centre(&self) -> Point<Pixels> {
        self.at(0.5 + self.out, 0.5)
    }

    /// The whole record.
    pub fn record(&self) -> Bounds<Pixels> {
        let across = px(self.radius() * 2.0);
        Bounds::centered_at(self.centre(), size(across, across))
    }

    fn pivot(&self) -> Point<Pixels> {
        let (centre, r) = (self.centre(), self.radius());
        point(centre.x + px(PIVOT.0 * r), centre.y + px(PIVOT.1 * r))
    }

    /// The share of the song under the pointer, on the grooves; `None` on the label, on the rim and outside.
    pub fn groove_at(&self, pointer: Point<Pixels>) -> Option<f32> {
        let far = self.far(pointer);
        (GROOVE_IN..=GROOVE_OUT).contains(&far).then(|| played_at(far))
    }

    /// Whether the pointer is on the label.
    pub fn on_label(&self, pointer: Point<Pixels>) -> bool {
        self.far(pointer) < LABEL
    }

    /// The share of the song for a needle held at the pointer, wherever it is.
    pub fn held_at(&self, pointer: Point<Pixels>) -> f32 {
        played_at(self.far(pointer))
    }

    /// How far the pointer is from the centre of the record, over its radius.
    fn far(&self, pointer: Point<Pixels>) -> f32 {
        let away = pointer - self.centre();
        f32::from(away.x).hypot(f32::from(away.y)) / self.radius().max(1.0)
    }
}

/// The way from the sleeve in the player bar to the table: `t` 0 to 1. The sleeve grows first, then the record comes
/// out of it. Pure.
pub fn on_the_way(from: Place, to: Place, t: f32) -> Place {
    let mix = |a: Pixels, b: Pixels| a + (b - a) * t;
    let side = mix(from.sleeve.size.width, to.sleeve.size.width);
    let sleeve = Bounds::new(
        point(mix(from.sleeve.origin.x, to.sleeve.origin.x), mix(from.sleeve.origin.y, to.sleeve.origin.y)),
        size(side, side),
    );
    let late = ((t - 0.35) / 0.65).clamp(0.0, 1.0);
    let late = late * late * (3.0 - 2.0 * late);
    Place { sleeve, out: from.out + (to.out - from.out) * late }
}

/// The arm's angle with the needle at `r` of the radius. Pure.
fn arm_at(r: f32) -> f32 {
    let far = PIVOT.0.hypot(PIVOT.1);
    let to_centre = (-PIVOT.1).atan2(-PIVOT.0);
    let open = ((far * far + ARM * ARM - r * r) / (2.0 * far * ARM)).clamp(-1.0, 1.0).acos();
    to_centre - open
}

/// The arm's angle `t` of the way through the song, `on` (0 to 1) of the way from its rest to the record. Pure.
pub fn arm_angle(t: f32, on: f32) -> f32 {
    REST + (arm_at(needle_at(t)) - REST) * on
}

/// Which way the shadows fall `t` of the way through the song, as a unit vector. Pure.
pub fn shade(t: f32) -> (f32, f32) {
    let turn = SWING * (0.5 - t.clamp(0.0, 1.0));
    // Straight down is the middle of the song.
    (turn.sin() * 1.35, turn.cos())
}

/// The pool of light round the table, `open` (0 to 1) of it, breathing with the `beat` (0 to 1).
pub fn paint_pool(window: &mut Window, place: &Place, color: Hsla, open: f32, beat: f32) {
    let r = px(place.side() * POOL_R * open * (1.0 + POOL_BEAT * beat));
    let bounds = Bounds::centered_at(place.at(POOL.0, POOL.1), size(r * 2.0, r * 2.0));
    window.paint_quad(fill(bounds, color).corner_radii(r));
}

/// The song's light: how far through it is, and how high the things stand (0 flat, 1 on the table).
#[derive(Clone, Copy, Debug)]
pub struct Sun {
    pub t: f32,
    pub high: f32,
}

/// Where the light pushes the sleeve's shadow.
fn sweep(place: &Place, sun: Sun) -> Point<Pixels> {
    let (dx, dy) = shade(sun.t);
    let long = place.side() * SHADOW * sun.high;
    point(px(dx * long), px(dy * long))
}

/// The shadows of the sleeve and of the record: each shape swept along the light, in one colour.
fn paint_shadows(window: &mut Window, place: &Place, sun: Sun, color: Hsla) {
    let sweep = sweep(place, sun);
    if place.out > 0.004 {
        paint_disc_shadow(window, place.centre(), px(place.radius()), sweep * 0.8, color);
    }
    paint_sleeve_shadow(window, place.sleeve, sweep, color);
}

/// The record on the table with its shadow and the sleeve's: the sleeve itself is an element over it.
pub fn paint_table(
    window: &mut Window,
    place: &Place,
    disc: Option<&Arc<RenderImage>>,
    label: Option<&Arc<RenderImage>>,
    look: &Look,
    sun: Sun,
) {
    paint_shadows(window, place, sun, md::c(look.planes.shadow));
    if place.out > 0.004 {
        paint_record(window, place.record(), disc, label, (LABEL, md::c(look.planes.mark)));
        paint_on_record(window, place.sleeve, place.centre(), px(place.radius()), sweep(place, sun));
    }
}

fn along(from: Point<Pixels>, angle: f32, far: f32) -> Point<Pixels> {
    point(from.x + px(angle.cos() * far), from.y + px(angle.sin() * far))
}

fn stroke(window: &mut Window, from: Point<Pixels>, to: Point<Pixels>, width: f32, color: Hsla) {
    let round = StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    };
    let mut path = PathBuilder::default().with_style(PathStyle::Stroke(round));
    path.move_to(from);
    path.line_to(to);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The arm at `angle`, raised by `lift` (0 on the record, 1 off it), over everything else on the table.
pub fn paint_arm(window: &mut Window, place: &Place, angle: f32, lift: f32, look: &Look, sun: Sun) {
    let planes = &look.planes;
    let r = place.radius();
    let pivot = place.pivot();
    let needle = along(pivot, angle, ARM * r);
    // The head is turned towards the groove.
    let head_turn = angle + 0.34;
    let neck = along(needle, head_turn, -0.17 * r);
    let tail = along(pivot, angle, -0.20 * r);
    let weight = along(pivot, angle, -0.27 * r);
    let (tube, head, heavy, foot) = (0.036 * r, 0.088 * r, 0.115 * r, 0.155 * r);

    let disc = |window: &mut Window, centre: Point<Pixels>, r: f32, color: Hsla| {
        let bounds = Bounds::centered_at(centre, size(px(r * 2.0), px(r * 2.0)));
        window.paint_quad(fill(bounds, color).corner_radii(px(r)));
    };

    // Its shadow on what is under it: the higher the arm, the farther.
    let (dx, dy) = shade(sun.t);
    let far = r * (0.045 + 0.05 * lift) * sun.high;
    let off = point(px(dx * far), px(dy * far));
    let dark = md::alpha(planes.text, 0.34);
    disc(window, pivot + off * 0.7, foot, dark);
    stroke(window, tail + off, neck + off, tube, dark);
    stroke(window, along(neck, head_turn, 0.03 * r) + off, needle + off, head, dark);

    // The foot: a key of lacquer with its lip.
    disc(window, pivot + point(px(0.0), dp(4.0)), foot, md::c(planes.lip));
    disc(window, pivot, foot, md::c(planes.slab));
    stroke(window, tail, weight, heavy, md::c(planes.text));
    stroke(window, tail, neck, tube, md::c(planes.slab));
    disc(window, pivot, foot * 0.52, md::c(planes.mark));
    disc(window, pivot, foot * 0.18, md::c(planes.slab));
    stroke(window, along(neck, head_turn, 0.03 * r), needle, head, md::c(planes.mark));
    disc(window, along(needle, head_turn, 0.012 * r), 0.016 * r, md::c(planes.slab));
}

/// The steps of a turn. A record makes one in 1.8 seconds: 30 steps each second.
pub const STEPS: u16 = 54;
/// The widest a turning label is kept, in device pixels.
const LABEL_MOST: f32 = 256.0;

/// The label of the song on the table, turned: each of the [`STEPS`] is made the first time it is needed and kept while
/// the record is on, so a turning record costs one picture every 33 ms and no work.
#[derive(Default)]
pub struct Turning {
    url: Option<SharedString>,
    side: u32,
    steps: Vec<Option<Arc<RenderImage>>>,
    retired: Vec<Arc<RenderImage>>,
}

impl Turning {
    /// The label turned to `step`, from the cover's picture `art`.
    pub fn step(
        &mut self,
        url: Option<&SharedString>,
        art: &RenderImage,
        across: f32,
        step: u16,
    ) -> Arc<RenderImage> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let side = across.clamp(16.0, LABEL_MOST) as u32;
        if self.url.as_ref() != url || self.side.abs_diff(side) > 2 || self.steps.is_empty() {
            self.clear();
            self.url = url.cloned();
            self.side = side;
            self.steps = vec![None; usize::from(STEPS)];
        }
        let side = self.side;
        let step = step % STEPS;
        let made = self.steps[usize::from(step)].get_or_insert_with(|| {
            let turned = turned(art, side, f32::from(step) / f32::from(STEPS) * TAU);
            Arc::new(RenderImage::new(SmallVec::from_elem(Frame::new(turned), 1)))
        });
        Arc::clone(made)
    }

    /// Forgets the label: its pictures leave the atlas at the next [`Turning::drain`].
    pub fn clear(&mut self) {
        self.url = None;
        self.retired.extend(std::mem::take(&mut self.steps).into_iter().flatten());
    }

    /// Frees what is no longer kept.
    pub fn drain(&mut self, window: &mut Window) {
        for image in self.retired.drain(..) {
            // The only possible error is «unknown image»: nothing to recover.
            let _ = window.drop_image(image);
        }
    }
}

/// The picture `side` pixels across, turned by `angle` round its centre: only the circle that a label shows.
fn turned(art: &RenderImage, side: u32, angle: f32) -> RgbaImage {
    let from = art.size(0);
    let (w, h) = (i32::from(from.width), i32::from(from.height));
    let bytes = art.as_bytes(0).unwrap_or_default();
    let half = side as f32 / 2.0;
    let (sin, cos) = angle.sin_cos();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pixel = |x: i32, y: i32| -> [f32; 4] {
        let (x, y) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
        let at = ((y * w + x) * 4) as usize;
        bytes.get(at..at + 4).map_or([0.0; 4], |p| [p[0], p[1], p[2], p[3]].map(f32::from))
    };
    RgbaImage::from_fn(side, side, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
        if dx.hypot(dy) > half + 1.0 || w == 0 || h == 0 {
            return Rgba([0; 4]);
        }
        let (u, v) = ((dx * cos + dy * sin) / half, (dy * cos - dx * sin) / half);
        let (sx, sy) = ((u + 1.0) / 2.0 * w as f32 - 0.5, (v + 1.0) / 2.0 * h as f32 - 0.5);
        #[allow(clippy::cast_possible_truncation)]
        let (x0, y0) = (sx.floor() as i32, sy.floor() as i32);
        let (tx, ty) = (sx - sx.floor(), sy - sy.floor());
        let (a, b) = (pixel(x0, y0), pixel(x0 + 1, y0));
        let (c, d) = (pixel(x0, y0 + 1), pixel(x0 + 1, y0 + 1));
        let mix = |i: usize| {
            let (up, down) = (a[i] + (b[i] - a[i]) * tx, c[i] + (d[i] - c[i]) * tx);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let out = (up + (down - up) * ty + 0.5) as u8;
            out
        };
        Rgba([mix(0), mix(1), mix(2), mix(3)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place { sleeve: Bounds::new(point(px(100.0), px(50.0)), size(px(400.0), px(400.0))), out: OUT }
    }

    /// The needle's distance from the centre over the radius, from the arm's angle.
    fn needle(angle: f32) -> f32 {
        (PIVOT.0 + ARM * angle.cos()).hypot(PIVOT.1 + ARM * angle.sin())
    }

    #[test]
    fn the_needle_is_where_the_song_is() {
        for t in [0.0, 0.25, 0.5, 1.0] {
            assert!((needle(arm_angle(t, 1.0)) - needle_at(t)).abs() < 1e-3, "{t}");
        }
        assert!(needle(arm_angle(0.4, 0.0)) > 1.05, "at rest it is off the record");
    }

    #[test]
    fn a_groove_under_the_pointer_is_a_moment_of_the_song() {
        let place = place();
        let centre = place.centre();
        assert!(place.on_label(centre));
        assert_eq!(place.groove_at(centre), None);
        for t in [0.02, 0.5, 0.98] {
            let at = point(centre.x + px(place.radius() * needle_at(t)), centre.y);
            let read = place.groove_at(at).expect("on the grooves");
            assert!((read - t).abs() < 1e-3, "{t} {read}");
        }
        assert_eq!(place.groove_at(point(centre.x + px(place.radius() * 1.1), centre.y)), None);
        assert!(place.held_at(point(centre.x + px(place.radius() * 3.0), centre.y)).abs() < 1e-6);
    }

    #[test]
    fn the_label_is_all_out_of_the_sleeve() {
        let place = place();
        let label = f32::from(place.centre().x) - place.radius() * LABEL;
        assert!(label >= f32::from(place.sleeve.origin.x) + place.side() - 1.0);
    }

    #[test]
    fn the_shadows_turn_with_the_song() {
        assert!(shade(0.0).0 > 0.5 && shade(1.0).0 < -0.5);
        assert!(shade(0.5).0.abs() < 1e-6);
        for t in [0.0, 0.3, 0.5, 0.8, 1.0] {
            assert!(shade(t).1 > 0.5, "always towards the listener");
        }
    }

    #[test]
    fn the_cover_goes_from_the_bar_to_the_table() {
        let bar =
            Place { sleeve: Bounds::new(point(px(30.0), px(700.0)), size(px(60.0), px(60.0))), out: 0.4 };
        assert_eq!(on_the_way(bar, place(), 0.0), bar);
        assert_eq!(on_the_way(bar, place(), 1.0), place());
        let half = on_the_way(bar, place(), 0.3);
        assert!(half.side() > 60.0 && half.side() < 400.0 && (half.out - 0.4).abs() < 1e-6);
    }

    #[test]
    fn a_label_turns_round_its_centre() {
        // A picture dark on the left and light on the right, a quarter turn later is dark at the top.
        let image = RgbaImage::from_fn(32, 32, |x, _| {
            if x < 16 { Rgba([0, 0, 0, 255]) } else { Rgba([250, 250, 250, 255]) }
        });
        let art = RenderImage::new(SmallVec::from_elem(Frame::new(image), 1));
        let quarter = turned(&art, 32, TAU / 4.0);
        assert!(quarter.get_pixel(16, 4).0[0] < 60 && quarter.get_pixel(16, 27).0[0] > 190);
        assert_eq!(quarter.get_pixel(0, 0).0[3], 0, "outside the label");
    }
}
