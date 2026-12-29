//! What stands on the table and from where it is seen: the numbers the shader reads, and what is under the pointer. Pure.
//!
//! The scene was composed at 1440 x 900 with the title bar and the player bar over it; [`View::camera`] keeps that
//! composition in whatever room is free between the bars, at any size and shape of the window.

use std::f32::consts::{PI, TAU};

pub type Point = [f32; 3];

/// The vectors the shader is given: see the head of `table.wgsl`.
pub const NUMBERS: usize = 18;

/// The record: its centre, its height on the platter, and the radius of its rim, its grooves and its label.
const SPINDLE: Point = [-0.55, 0.74, 0.04];
const RECORD_TOP: f32 = 0.90;
const RIM: f32 = 1.5;
const GROOVES: (f32, f32) = (1.45, 0.62);
const LABEL: f32 = 0.5;
/// The sleeve: its centre, how it is turned, how it leans, and half its side.
const SLEEVE: Point = [-3.75, 1.60, -1.25];
const SLEEVE_YAW: f32 = 0.24;
const SLEEVE_LEAN: f32 = 0.20;
const SLEEVE_HALF: f32 = 1.575;
/// The room the letters have on the table, in its units: they stand in its middle.
pub const ROOM: (f32, f32) = (10.6, 3.5);
/// Where the letters stand: the middle of their room, beside the sleeve and behind the deck, how thick they are and how
/// they are turned.
const LETTERS: Point = [2.05, -0.02, -7.6];
const LETTERS_DEEP: f32 = 1.05;
const LETTERS_YAW: f32 = -0.06;

/// The lamp's pool by night: its centre on the table and its half axes. Everything stands in it, and it ends before the
/// foot of the picture, where the line being sung is read on the dark room.
const LAMP: [f32; 4] = [0.2, -4.0, 9.4, 6.15];

/// The eye and what it looks at.
const EYE: Point = [-0.5, 3.75, 9.6];
const AT: Point = [-0.35, 1.35, -0.9];
/// The composition: the room it was drawn in, how many pixels a unit is at a distance of one, and how far the eye's axis
/// is from the middle of the room.
const DRAWN: (f32, f32) = (1440.0, 734.0);
const SCALE: f32 = 1427.0;
const RISE: f32 = -40.0;

/// The colours of a world, as light (linear, 0 to 1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    pub ground: Point,
    /// The table in the shade.
    pub shade: Point,
    /// The keys and the slipmat.
    pub accent: Point,
    pub letters: Point,
    /// The room round the lamp; `None` by day, when the sun is on the whole table.
    pub room: Option<Point>,
}

/// The picture, in its pixels: its size and the part of it no bar covers (left, top, width, height).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub size: (u32, u32),
    pub free: [f32; 4],
}

/// The board the title's letters are cut from: its size on the table and the air under their feet. No letters: nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Board {
    pub wide: f32,
    pub tall: f32,
    pub foot: f32,
}

/// Everything the light needs to know.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Table {
    pub view: View,
    pub paint: Paint,
    /// How far the song is, 0 to 1: the needle, and the sun.
    pub progress: f32,
    pub letters: Board,
}

/// What of the scene can be touched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    /// The label stops and starts the record.
    Label,
    /// The grooves take the needle: the share of the song there.
    Groove(f32),
    /// The sleeve goes back to the page.
    Sleeve,
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: Point) -> Point {
    let long = dot(a, a).sqrt().max(1e-6);
    a.map(|v| v / long)
}

/// A point in the frame of something turned by `yaw` and leaning back by `lean`, as the shader's `into`.
fn into(p: Point, yaw: f32, lean: f32) -> Point {
    let (s, c) = yaw.sin_cos();
    let [x, y, z] = [c * p[0] - s * p[2], p[1], s * p[0] + c * p[2]];
    let (s, c) = lean.sin_cos();
    [x, c * y - s * z, s * y + c * z]
}

pub struct Camera {
    fwd: Point,
    right: Point,
    up: Point,
    /// The tangent of half the angle seen from top to bottom.
    half: f32,
    /// Where the eye's axis meets the picture, from its middle, in halves of its height.
    axis: (f32, f32),
    size: (f32, f32),
}

impl View {
    pub fn camera(&self) -> Camera {
        let size = (self.size.0.max(1) as f32, self.size.1.max(1) as f32);
        let [x, y, w, h] = self.free;
        let scale = (w / DRAWN.0).min(h / DRAWN.1).max(0.05);
        let fwd = unit(sub(AT, EYE));
        let right = unit(cross(fwd, [0.0, 1.0, 0.0]));
        let middle = (x + w / 2.0, y + h / 2.0 + RISE * scale);
        Camera {
            fwd,
            right,
            up: cross(right, fwd),
            half: size.1 / 2.0 / (SCALE * scale),
            axis: ((middle.0 - size.0 / 2.0) / (size.1 / 2.0), (middle.1 - size.1 / 2.0) / (size.1 / 2.0)),
            size,
        }
    }

    /// What is under a pixel of the picture.
    pub fn touch(&self, x: f32, y: f32) -> Option<Touch> {
        let ray = self.camera().ray(x, y);
        // Where the ray meets the plane of the record.
        let far = (RECORD_TOP - EYE[1]) / ray[1];
        if ray[1] < 0.0 && far > 0.0 {
            let away = (EYE[0] + ray[0] * far - SPINDLE[0]).hypot(EYE[2] + ray[2] * far - SPINDLE[2]);
            if away < LABEL {
                return Some(Touch::Label);
            }
            if away < RIM {
                // On the rim and between the grooves and the label there is no music, as on the flat record.
                let to = (GROOVES.0 - away) / (GROOVES.0 - GROOVES.1);
                return (0.0..=1.0).contains(&to).then_some(Touch::Groove(to));
            }
        }
        let (from, ray) =
            (into(sub(EYE, SLEEVE), SLEEVE_YAW, SLEEVE_LEAN), into(ray, SLEEVE_YAW, SLEEVE_LEAN));
        let far = (0.03 - from[2]) / ray[2];
        let on = |axis: usize| (from[axis] + ray[axis] * far).abs() < SLEEVE_HALF;
        (far > 0.0 && on(0) && on(1)).then_some(Touch::Sleeve)
    }

    /// The box of the record in the picture, in whole pixels: left, top, width, height.
    pub fn record_box(&self) -> [u32; 4] {
        self.box_of(RIM + 0.01, 3.0)
    }

    /// The box of the label.
    pub fn label_box(&self) -> [u32; 4] {
        self.box_of(LABEL + 0.01, 2.0)
    }

    fn box_of(&self, radius: f32, air: f32) -> [u32; 4] {
        let camera = self.camera();
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for i in 0..32 {
            let (s, c) = (i as f32 / 32.0 * TAU).sin_cos();
            for y in [RECORD_TOP - 0.03, RECORD_TOP + 0.007] {
                let (x, y) = camera.project([SPINDLE[0] + s * radius, y, SPINDLE[2] + c * radius]);
                lo = (lo.0.min(x - air), lo.1.min(y - air));
                hi = (hi.0.max(x + air), hi.1.max(y + air));
            }
        }
        let (w, h) = camera.size;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = |v: f32, end: f32| v.clamp(0.0, end) as u32;
        let (x, y) = (whole(lo.0, w - 1.0), whole(lo.1, h - 1.0));
        [x, y, (whole(hi.0, w)).saturating_sub(x).max(1), (whole(hi.1, h)).saturating_sub(y).max(1)]
    }
}

impl Camera {
    /// The pixel a point is seen at.
    fn project(&self, p: Point) -> (f32, f32) {
        let d = sub(p, EYE);
        let z = dot(d, self.fwd).max(0.01) * self.half;
        let half = self.size.1 / 2.0;
        (
            (dot(d, self.right) / z + self.axis.0) * half + self.size.0 / 2.0,
            (self.axis.1 - dot(d, self.up) / z) * half + half,
        )
    }

    /// The direction seen at a pixel.
    fn ray(&self, x: f32, y: f32) -> Point {
        let half = self.size.1 / 2.0;
        let across = ((x - self.size.0 / 2.0) / half - self.axis.0) * self.half;
        let down = ((y - half) / half - self.axis.1) * self.half;
        unit([0, 1, 2].map(|i| self.fwd[i] + self.right[i] * across - self.up[i] * down))
    }
}

/// Where the light comes from, in degrees round the table and above it: it crosses with the song, low at the ends.
pub fn sun(progress: f32) -> (f32, f32) {
    let t = progress.clamp(0.0, 1.0);
    (-62.0 + 124.0 * t, 27.0 + 25.0 * (t * PI).sin())
}

impl Table {
    /// The numbers of the shader: `turn` is the record's angle, `level` how loud the bass is (0 to 1).
    pub fn numbers(&self, turn: f32, level: f32) -> [[f32; 4]; NUMBERS] {
        let camera = self.view.camera();
        let (round, high) = sun(self.progress);
        let Paint { ground, shade, accent, letters, room } = self.paint;
        // What the shade leaves of the ground's light, never so much that a shadow would not be seen.
        let left = [0, 1, 2].map(|i| (shade[i] / ground[i].max(1e-4)).min(0.92));
        let Board { wide, tall, foot } = self.letters;
        // Bits: the deck, the stand, the letters, the sleeve.
        let parts = 1 + 2 + 16 + if wide > 0.0 { 4 } else { 0 };
        let four = |p: Point, w: f32| [p[0], p[1], p[2], w];
        let mut p = [[0.0; 4]; NUMBERS];
        p[0] = four(EYE, 2.0 * camera.half.atan().to_degrees());
        p[1] = four(AT, if room.is_some() { 1.0 } else { 0.0 });
        p[2] = [round, high, 0.010, turn % TAU];
        p[3] = four(ground, 1.0);
        p[4] = four(left, 0.0);
        p[5] = [self.progress.clamp(0.0, 1.0), level.clamp(0.0, 1.0), camera.axis.0, camera.axis.1];
        #[allow(clippy::cast_precision_loss)]
        let parts = parts as f32;
        p[6] = four(accent, parts);
        p[7] = four(SLEEVE, SLEEVE_YAW);
        p[8] = four(letters, 0.0);
        p[9] = [LETTERS[0], LETTERS[1] - foot, LETTERS[2], wide];
        p[10] = [tall, LETTERS_DEEP, LETTERS_YAW, 1.0];
        p[11] = [SLEEVE_LEAN, 0.0, 1.0, 0.0];
        p[14] = LAMP;
        p[16] = four(room.unwrap_or(ground), 0.0);
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(w: u32, h: u32) -> View {
        View { size: (w, h), free: [0.0, 60.0, w as f32, h as f32 - 166.0] }
    }

    #[test]
    fn what_is_drawn_at_a_point_is_what_is_touched_there() {
        for (w, h) in [(1440, 900), (960, 600), (2560, 1440), (1200, 1400)] {
            let view = view(w, h);
            let camera = view.camera();
            let on = |x: f32, z: f32| {
                let (x, y) = camera.project([SPINDLE[0] + x, RECORD_TOP, SPINDLE[2] + z]);
                view.touch(x, y)
            };
            assert_eq!(on(0.0, 0.1), Some(Touch::Label), "{w} x {h}");
            let Some(Touch::Groove(middle)) = on(-1.035, 0.0) else {
                unreachable!("the grooves at {w} x {h}")
            };
            assert!((middle - 0.5).abs() < 0.02, "{middle}");
            assert_eq!((on(1.48, 0.0), on(0.56, 0.0)), (None, None), "the rim and the wax by the label");
            let (x, y) = camera.project(SLEEVE);
            assert_eq!(view.touch(x, y), Some(Touch::Sleeve));
            assert_eq!(view.touch(w as f32 - 4.0, h as f32 * 0.6), None, "the bare table");
        }
    }

    #[test]
    fn the_composition_stays_between_the_bars() {
        for (w, h) in [(1440, 900), (960, 600), (1920, 1080), (2560, 1440), (1000, 1200)] {
            let view = view(w, h);
            let camera = view.camera();
            // The deck's front corners, the sleeve's top and the far end of the letters.
            for p in [[-2.35, 0.2, 1.82], [2.35, 0.2, 1.82], [-5.2, 3.1, -1.2], [7.4, 0.0, -7.6]] {
                let (x, y) = camera.project(p);
                assert!(x > 0.0 && x < w as f32, "{p:?} at {x} in {w} x {h}");
                assert!(y > 60.0 && y < h as f32 - 106.0, "{p:?} at {y} in {w} x {h}");
            }
        }
    }

    #[test]
    fn the_label_is_in_the_record_and_the_record_in_the_picture() {
        let view = view(1440, 900);
        let ([x, y, w, h], [lx, ly, lw, lh]) = (view.record_box(), view.label_box());
        assert!(x < lx && y < ly && x + w > lx + lw && y + h > ly + lh);
        assert!(x + w <= 1440 && y + h <= 900 && w > 300 && h > 100, "{w} x {h}");
    }

    #[test]
    fn by_night_everything_stands_in_the_lamp() {
        let [x, z, across, deep] = LAMP;
        let half = ROOM.0 / 2.0;
        for at in [
            (LETTERS[0] - half, LETTERS[2]),
            (LETTERS[0] + half, LETTERS[2]),
            (SLEEVE[0] - SLEEVE_HALF, SLEEVE[2]),
            (-2.35, 1.82),
            (2.35, 1.82),
        ] {
            assert!(((at.0 - x) / across).hypot((at.1 - z) / deep) < 1.0, "{at:?}");
        }
        // The line being sung is under the pool, in the last 50 pixels over the bar.
        let view = view(1440, 900);
        let (_, foot) = view.camera().project([x, 0.0, z + deep]);
        assert!(foot < 900.0 - 106.0 - 52.0, "{foot}");
    }

    #[test]
    fn the_light_crosses_the_table_with_the_song() {
        assert!(sun(0.0).0 < sun(0.5).0 && sun(0.5).0 < sun(1.0).0);
        assert!(sun(0.5).1 > sun(0.0).1, "high at noon");
        assert_eq!(sun(2.0), sun(1.0));
    }

    #[test]
    fn a_title_that_cannot_stand_leaves_its_place_empty() {
        let letters = |wide| {
            Table { letters: Board { wide, ..Board::default() }, ..Table::default() }.numbers(0.0, 0.0)[6][3]
        };
        assert_eq!(letters(8.0) - letters(0.0), 4.0);
    }
}
