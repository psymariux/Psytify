//! The record (D-057): what comes out of a sleeve. A disc is drawn once, off the UI thread, and kept as a texture;
//! only its label ever turns, because the light on a turning record stands still.
//!
//! Its grooves are true. The record of an album has a smooth band where each of its tracks ends, as long as they
//! really are; the record of a song is as rough as the song is loud, from its own audio (`core::player::solco`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, Bounds, Corners, ElementId, Hsla, IntoElement, ParentElement, PathBuilder,
    Pixels, Point, RenderImage, RenderOnce, SharedString, Styled, Window, canvas, div, fill, point, px, size,
};
use image::{Frame, Rgba, RgbaImage};
use psytify_core::player::solco::{BINS, Solco};
use psytify_design::identity::lacquer::{GROOVE_IN, GROOVE_OUT, LABEL, LEAN, RECORD, SLEEVE, THROW_CARD};
use psytify_design::tokens::motion::MOTION_TRACK;
use smallvec::SmallVec;

use super::tile::{Cover, LiveCover};
use crate::theme::{dp, md};
use crate::world::Look;

/// What is cut in a record: how rough each of [`BINS`] rings is (0 to 1), from the rim to the label.
#[derive(Clone)]
pub struct Cut {
    /// The same cut has the same name: it is drawn once.
    name: u64,
    rings: Arc<[f32]>,
}

/// How rough a ring is when nothing is known of its sound.
const EVEN: f32 = 0.42;

fn name_of(rings: &[f32]) -> u64 {
    // FNV-1a over what the eye can tell apart.
    rings.iter().fold(0xcbf2_9ce4_8422_2325, |hash, ring| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let step = (ring.clamp(0.0, 1.0) * 63.0) as u64;
        (hash ^ step).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Cut {
    fn of(rings: Vec<f32>) -> Self {
        Self { name: name_of(&rings), rings: rings.into() }
    }

    /// A record nobody has heard: even grooves.
    pub fn plain() -> Self {
        thread_local! {
            static PLAIN: Cut = Cut::of(vec![EVEN; BINS]);
        }
        PLAIN.with(Clone::clone)
    }

    /// An album: a smooth band where each track ends, in proportion to how long they are.
    pub fn album(tracks: &[Duration]) -> Self {
        let total: f32 = tracks.iter().map(Duration::as_secs_f32).sum();
        if tracks.len() < 2 || total <= 0.0 {
            return Self::plain();
        }
        let mut rings = vec![EVEN; BINS];
        let mut so_far = 0.0;
        for track in &tracks[..tracks.len() - 1] {
            so_far += track.as_secs_f32();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let end = ((so_far / total) * BINS as f32) as usize;
            for ring in rings.iter_mut().skip(end.saturating_sub(1)).take(3) {
                *ring = 0.0;
            }
        }
        Self::of(rings)
    }

    /// A song: as rough as it is loud. Where it was never heard the groove is even.
    pub fn song(groove: Option<&Solco>) -> Self {
        groove.map_or_else(Self::plain, |groove| {
            Self::of(groove.heights(BINS, true).into_iter().map(|height| height.unwrap_or(EVEN)).collect())
        })
    }
}

impl Cut {
    /// How rough each ring is, from the rim to the label, for whoever cuts it elsewhere (the 3D scene).
    pub fn bytes(&self) -> Vec<u8> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bytes = self.rings.iter().map(|ring| (ring.clamp(0.0, 1.0) * 255.0) as u8).collect();
        bytes
    }
}

/// The light on the grooves comes from here (radians, 0 to the right, clockwise): the upper left.
const LIGHT: f32 = -2.42;

/// Samples of a groove's profile for each pixel of the radius.
const FINE: usize = 4;

/// What a groove `far` pixels from the centre of a disc of `half` gives back: its own light, and how much of the
/// lamp's it returns.
fn profile(far: f32, half: f32, cut: &[f32]) -> (f32, f32) {
    // Rings thinner than two pixels would shimmer.
    let pitch = (half / 150.0).max(2.2);
    let hash = |i: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (i as u32).wrapping_mul(2_654_435_761);
        f32::from((n >> 16) as u16) / f32::from(u16::MAX)
    };
    let d = far / half;
    if d > GROOVE_OUT {
        // The bevelled rim catches the light first.
        return (0.03 + 0.10 * ((d - GROOVE_OUT) / (1.0 - GROOVE_OUT)).powi(3), 0.5);
    }
    if d <= GROOVE_IN {
        return (0.012, 0.35);
    }
    let t = (GROOVE_OUT - d) / (GROOVE_OUT - GROOVE_IN);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bin = ((t * cut.len() as f32) as usize).min(cut.len().saturating_sub(1));
    let rough = cut.get(bin).copied().unwrap_or(EVEN);
    let ring = hash(far / pitch) - 0.5;
    if rough <= 0.0 {
        // Between two tracks the vinyl is smooth: dark, with a clean glint.
        (0.004, 0.28)
    } else {
        (0.018 + 0.085 * rough * rough + ring * 0.030, 0.35 + 0.85 * rough + ring * 0.42)
    }
}

/// A disc of `side` pixels, in BGRA. Outside the circle it is empty: the caller rounds it.
fn press(side: u32, cut: &[f32]) -> RgbaImage {
    let half = side as f32 / 2.0;
    // The grooves change only along the radius: they are softened there, over one pixel, and read back for each.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let len = (half.ceil() as usize + 3) * FINE;
    let sharp: Vec<(f32, f32)> =
        (0..len + FINE).map(|i| profile((i as f32 + 0.5) / FINE as f32, half, cut)).collect();
    let soft: Vec<(f32, f32)> = (0..len)
        .map(|i| {
            let near = &sharp[i.saturating_sub(FINE / 2)..=i + FINE / 2];
            let sum = near.iter().fold((0.0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
            (sum.0 / near.len() as f32, sum.1 / near.len() as f32)
        })
        .collect();
    RgbaImage::from_fn(side, side, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
        let far = dx.hypot(dy);
        if far > half + 1.5 {
            return Rgba([0, 0, 0, 0]);
        }
        // Two blades of light, opposite, as on any grooved disc under one lamp; a faint pair across.
        let along = |light: f32, sharp: i32| {
            let c = (dy.atan2(dx) - light).cos();
            (c * c).powi(sharp)
        };
        let blade = 0.20 * along(LIGHT, 9) + 0.30 * along(LIGHT, 46) + 0.05 * along(LIGHT + 1.15, 30);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (own, back) = soft[((far * FINE as f32) as usize).min(len - 1)];
        let light = (own + blade * back).max(0.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let channel = |base: f32, tint: f32| (base + light * tint).clamp(0.0, 255.0) as u8;
        Rgba([channel(17.0, 224.0), channel(19.0, 240.0), channel(23.0, 255.0), 255])
    })
}

/// The smallest and the largest side a disc is drawn at, in device pixels. In between it is drawn at the size it is
/// shown: a scaled one would show rings that are not there.
const SIDES: (u32, u32) = (48, 1600);
/// Textures kept, at most: a page of tiles shares one, a head and the player have their own.
const KEPT: usize = 10;

fn side_for(device_px: f32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let side = device_px.round().max(0.0) as u32;
    side.clamp(SIDES.0, SIDES.1)
}

/// The texture of a disc (`None` while it is being drawn) and when it was last used.
type Pressed = (Option<Arc<RenderImage>>, u64);

#[derive(Default)]
struct Pressings {
    /// By cut and side.
    ready: HashMap<(u64, u32), Pressed>,
    clock: u64,
    retired: Vec<Arc<RenderImage>>,
}

thread_local! {
    static PRESSINGS: RefCell<Pressings> = RefCell::default();
}

fn texture(image: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(SmallVec::from_elem(Frame::new(image), 1)))
}

/// The texture of `cut` for a disc `device_px` across. The first time it is drawn elsewhere, and meanwhile the
/// nearest one there is stands in for it.
fn pressing(cut: &Cut, device_px: f32, cx: &mut App) -> Option<Arc<RenderImage>> {
    let side = side_for(device_px);
    let key = (cut.name, side);
    let (here, asked, stand_in) = PRESSINGS.with_borrow_mut(|all| {
        all.clock += 1;
        let clock = all.clock;
        let entry = all.ready.get_mut(&key).map(|(image, used)| {
            *used = clock;
            image.clone()
        });
        let stand_in = || {
            let mut near: Vec<_> =
                all.ready.iter().filter_map(|(key, (image, _))| Some((key, image.clone()?))).collect();
            near.sort_by_key(|((name, at), _)| (*name != cut.name, at.abs_diff(side)));
            near.first().map(|(_, image)| Arc::clone(image))
        };
        match entry {
            Some(Some(image)) => (Some(image), true, None),
            Some(None) => (None, true, stand_in()),
            None => (None, false, stand_in()),
        }
    });
    if here.is_some() {
        return here;
    }
    if !asked {
        PRESSINGS.with_borrow_mut(|all| {
            let clock = all.clock;
            all.ready.insert(key, (None, clock));
        });
        let rings = Arc::clone(&cut.rings);
        cx.spawn(async move |cx| {
            let image = cx.background_spawn(async move { texture(press(side, &rings)) }).await;
            PRESSINGS.with_borrow_mut(|all| {
                let clock = all.clock;
                all.ready.insert(key, (Some(image), clock));
                while all.ready.len() > KEPT {
                    let oldest = all.ready.iter().min_by_key(|(_, (_, used))| *used).map(|(key, _)| *key);
                    let Some(oldest) = oldest else { break };
                    if let Some((Some(image), _)) = all.ready.remove(&oldest) {
                        all.retired.push(image);
                    }
                }
            });
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }
    stand_in
}

/// The texture of a record `device_px` across, for whoever paints it by hand (`turntable`).
pub fn disc(cut: &Cut, device_px: f32, cx: &mut App) -> Option<Arc<RenderImage>> {
    pressing(cut, device_px, cx)
}

/// Drops from the atlas the textures no longer kept (to call while painting).
fn drain(window: &mut Window) {
    for image in PRESSINGS.with_borrow_mut(|all| std::mem::take(&mut all.retired)) {
        // The only possible error is «unknown image»: nothing to recover.
        let _ = window.drop_image(image);
    }
}

/// A portrait's radius over its record's.
const PORTRAIT: f32 = 0.60;

/// Paints a disc in `bounds`: the texture, then its label (radius over the record's, colour of its edge) with its
/// picture, and the hole.
pub fn paint_record(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    disc: Option<&Arc<RenderImage>>,
    label: Option<&Arc<RenderImage>>,
    (heart, rim): (f32, Hsla),
) {
    drain(window);
    let radius = bounds.size.width / 2.0;
    let centre = bounds.center();
    let vinyl: Hsla = gpui::rgb(0x0017_1311).into();
    let round = |window: &mut Window, r: Pixels, color: Hsla| {
        window.paint_quad(fill(Bounds::centered_at(centre, size(r * 2.0, r * 2.0)), color).corner_radii(r));
    };
    match disc {
        Some(disc) => {
            let _ = window.paint_image(bounds, bounds, Corners::all(radius), Arc::clone(disc), 0, false);
        }
        None => round(window, radius, vinyl),
    }
    round(window, radius * heart, rim);
    if let Some(label) = label {
        let r = radius * heart * 0.93;
        let at = Bounds::centered_at(centre, size(r * 2.0, r * 2.0));
        let _ = window.paint_image(at, at, Corners::all(r), Arc::clone(label), 0, false);
    }
    // A portrait has no hole in its face.
    if heart < PORTRAIT {
        round(window, (radius * 0.028).max(px(1.5)), vinyl);
    }
}

/// A record `side` dp across, still, with a cover as its label.
#[derive(IntoElement)]
pub struct Record {
    side: f32,
    cut: Cut,
    label: Option<SharedString>,
    rim: Hsla,
    /// The label's radius over the record's.
    heart: f32,
}

impl Record {
    pub fn new(side: f32) -> Self {
        Self { side, cut: Cut::plain(), label: None, rim: md::c(md::planes().mark), heart: LABEL }
    }

    pub fn cut(mut self, cut: Cut) -> Self {
        self.cut = cut;
        self
    }

    /// The cover on its label.
    pub fn label(mut self, url: Option<SharedString>) -> Self {
        self.label = url;
        self
    }

    /// The label is an artist's portrait: larger, so the face is read.
    pub fn portrait(mut self) -> Self {
        self.heart = PORTRAIT;
        self
    }

    /// The colour round its label, when it is not the action colour of the window's world.
    pub fn rim(mut self, rim: Hsla) -> Self {
        self.rim = rim;
        self
    }
}

impl RenderOnce for Record {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let device_px = f32::from(dp(self.side)) * window.scale_factor();
        let disc = pressing(&self.cut, device_px, cx);
        let label = self.label.as_deref().and_then(|url| {
            crate::covers::Covers::art(url, cx).map(|art| art.for_device_px(device_px * self.heart))
        });
        let (rim, heart) = (self.rim, self.heart);
        div().flex_none().size(dp(self.side)).child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    paint_record(window, bounds, disc.as_ref(), label.as_ref(), (heart, rim))
                },
            )
            .size_full(),
        )
    }
}

/// How far out of its sleeve a record is, over the side of the sleeve: under the pointer, and in a page's head.
pub const OUT_HOVER: f32 = 0.30;
pub const OUT_HEAD: f32 = 0.42;

/// A shadow this long (pixels) or shorter is swept with copies of the thing; a longer one is one shape, or its steps
/// would show.
const SWEEP_COPIES: f32 = 8.0;

fn paint_polygon(window: &mut Window, corners: &[Point<Pixels>], color: Hsla) {
    let mut path = PathBuilder::fill();
    path.add_polygon(corners, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The copies that sweep a short shadow, a pixel apart.
fn copies(sweep: Point<Pixels>) -> impl Iterator<Item = Point<Pixels>> {
    let long = f32::from(sweep.x).hypot(f32::from(sweep.y));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = long.ceil().max(1.0) as u16;
    (1..=count).map(move |i| sweep * (f32::from(i) / f32::from(count)))
}

/// The shadow of a disc along `sweep`.
pub fn paint_disc_shadow(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: Pixels,
    sweep: Point<Pixels>,
    color: Hsla,
) {
    let long = f32::from(sweep.x).hypot(f32::from(sweep.y));
    let mut disc = |centre: Point<Pixels>| {
        let bounds = Bounds::centered_at(centre, size(radius * 2.0, radius * 2.0));
        window.paint_quad(fill(bounds, color).corner_radii(radius));
    };
    if long <= SWEEP_COPIES {
        copies(sweep).for_each(|step| disc(centre + step));
        return;
    }
    disc(centre + sweep);
    // The band between where it is and where its shadow ends.
    let across = point(-sweep.y * (f32::from(radius) / long), sweep.x * (f32::from(radius) / long));
    paint_polygon(
        window,
        &[centre + across, centre + across + sweep, centre - across + sweep, centre - across],
        color,
    );
}

/// The shadow of a sleeve along `sweep`.
pub fn paint_sleeve_shadow(window: &mut Window, sleeve: Bounds<Pixels>, sweep: Point<Pixels>, color: Hsla) {
    let long = f32::from(sweep.x).hypot(f32::from(sweep.y));
    if long < 0.5 {
        return;
    }
    if long <= SWEEP_COPIES {
        for step in copies(sweep) {
            window.paint_quad(fill(sleeve + step, color).corner_radii(dp(SLEEVE)));
        }
        return;
    }
    let (left, right) = (sleeve.left(), sleeve.right());
    let (top, bottom) = (sleeve.top(), sleeve.bottom());
    let to = |x: Pixels, y: Pixels| point(x, y) + sweep;
    let outline = if sweep.x >= px(0.0) {
        [point(left, bottom), to(left, bottom), to(right, bottom), to(right, top), point(right, top)]
    } else {
        [point(right, bottom), to(right, bottom), to(left, bottom), to(left, top), point(left, top)]
    };
    paint_polygon(window, &outline, color);
}

/// How dark the sleeve's shadow is on its own record.
const ON_VINYL: f32 = 0.50;

/// The shadow a sleeve throws on the record that comes out on its right: the part of the disc the light does not reach.
pub fn paint_on_record(
    window: &mut Window,
    sleeve: Bounds<Pixels>,
    centre: Point<Pixels>,
    radius: Pixels,
    sweep: Point<Pixels>,
) {
    let corners = shaded_part(
        (f32::from(sleeve.right()), f32::from(sleeve.top())),
        (f32::from(centre.x), f32::from(centre.y), f32::from(radius)),
        (f32::from(sweep.x), f32::from(sweep.y)),
    );
    if corners.len() > 2 {
        let corners: Vec<_> = corners.into_iter().map(|(x, y)| point(px(x), px(y))).collect();
        paint_polygon(window, &corners, gpui::black().opacity(ON_VINYL));
    }
}

/// The outline of the part of a disc (`x`, `y`, radius) in the shadow of a sleeve with its upper right corner at
/// `corner`, swept by `sweep`. Empty when the shadow falls the other way. Pure.
fn shaded_part(corner: (f32, f32), (cx, cy, r): (f32, f32, f32), sweep: (f32, f32)) -> Vec<(f32, f32)> {
    const STEPS: u8 = 12;
    if sweep.0 < 0.5 || r <= 0.0 {
        return Vec::new();
    }
    let mut above = Vec::new();
    let mut below = Vec::new();
    for i in 0..=STEPS {
        let along = f32::from(i) / f32::from(STEPS);
        let x = corner.0 + sweep.0 * along;
        let half = (r * r - (x - cx) * (x - cx)).max(0.0).sqrt();
        // The upper edge of the shadow goes down with the light; the disc ends before its lower one.
        let top = (cy - half).max(corner.1 + sweep.1 * along);
        if top < cy + half {
            above.push((x, top));
            below.push((x, cy + half));
        }
    }
    above.extend(below.into_iter().rev());
    above
}

/// What lies under a sleeve: its shadow, its record as far out as `out`, and their shadows on each other and on the
/// table. It covers the sleeve's place and paints past it; the sleeve goes over it.
#[derive(IntoElement)]
pub struct UnderSleeve {
    side: f32,
    out: f32,
    /// How far the sleeve throws its shadow, in dp.
    throw: f32,
    shade: Hsla,
    cut: Cut,
    label: Option<SharedString>,
    rim: Hsla,
}

impl UnderSleeve {
    pub fn new(side: f32, out: f32, label: Option<SharedString>) -> Self {
        let planes = md::planes();
        Self {
            side,
            out,
            throw: THROW_CARD,
            shade: md::c(planes.shadow),
            cut: Cut::plain(),
            label,
            rim: md::c(planes.mark),
        }
    }

    pub fn throw(mut self, throw: f32) -> Self {
        self.throw = throw;
        self
    }

    pub fn shade(mut self, shade: Hsla) -> Self {
        self.shade = shade;
        self
    }

    pub fn cut(mut self, cut: Cut) -> Self {
        self.cut = cut;
        self
    }

    pub fn rim(mut self, rim: Hsla) -> Self {
        self.rim = rim;
        self
    }
}

impl RenderOnce for UnderSleeve {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { side, out, throw, shade, cut, label, rim } = self;
        let across = f32::from(dp(side * RECORD * 2.0));
        let device_px = across * window.scale_factor();
        let is_out = out > 0.004;
        let disc = is_out.then(|| pressing(&cut, device_px, cx)).flatten();
        let label = label.filter(|_| is_out).and_then(|url| {
            crate::covers::Covers::art(&url, cx).map(|art| art.for_device_px(device_px * LABEL))
        });
        canvas(
            |_, _, _| (),
            move |sleeve, (), window, _| {
                let sweep = point(dp(throw), dp(throw * LEAN));
                let radius = px(across / 2.0);
                let centre = point(
                    sleeve.left() + sleeve.size.width * (0.5 + out),
                    sleeve.top() + sleeve.size.height * 0.5,
                );
                if is_out {
                    paint_disc_shadow(window, centre, radius, sweep * 0.8, shade);
                }
                paint_sleeve_shadow(window, sleeve, sweep, shade);
                if is_out {
                    let bounds = Bounds::centered_at(centre, size(radius * 2.0, radius * 2.0));
                    paint_record(window, bounds, disc.as_ref(), label.as_ref(), (LABEL, rim));
                    paint_on_record(window, sleeve, centre, radius, sweep);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// A sleeve and its record lying on the table: the one object of a page's head. `out` is how far the record is out.
#[derive(IntoElement)]
pub struct SleeveAndRecord {
    side: f32,
    out: f32,
    cut: Cut,
    cover: Option<SharedString>,
    /// What stands for the cover when there is none ([`SleeveAndRecord::front`]).
    art: Option<AnyElement>,
    look: &'static Look,
    /// The colour of its shadow, when it does not lie on the table.
    shade: Option<Hsla>,
    /// Printed on the sleeve when it has no cover.
    name: SharedString,
}

impl SleeveAndRecord {
    pub fn new(side: f32, cover: Option<SharedString>) -> Self {
        Self {
            side,
            out: OUT_HEAD,
            cut: Cut::plain(),
            cover,
            art: None,
            look: crate::world::lit(),
            shade: None,
            name: SharedString::default(),
        }
    }

    pub fn out(mut self, out: f32) -> Self {
        self.out = out;
        self
    }

    pub fn cut(mut self, cut: Cut) -> Self {
        self.cut = cut;
        self
    }

    /// Whose it is: printed on the sleeve when it has no cover.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    /// The front of the sleeve, drawn by someone else (a name printed on it): it stands for the cover.
    pub fn front(mut self, front: impl IntoElement) -> Self {
        self.art = Some(front.into_any_element());
        self
    }

    /// Painted in another world.
    pub fn look(mut self, look: &'static Look) -> Self {
        self.look = look;
        self
    }

    /// It lies on a slab: its shadow is of this colour.
    pub fn shade(mut self, shade: Hsla) -> Self {
        self.shade = Some(shade);
        self
    }

    /// The width it takes, in dp.
    pub fn width(side: f32, out: f32) -> f32 {
        let across = side * RECORD * 2.0;
        ((side - across) / 2.0 + side * out + across).max(side)
    }
}

/// How far a sleeve throws its shadow, over its side: it is thin, the light is low.
const SLEEVE_THROW: f32 = 0.05;

impl RenderOnce for SleeveAndRecord {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let planes = &self.look.planes;
        let shade = self.shade.unwrap_or_else(|| md::c(planes.shadow));
        let under = UnderSleeve::new(self.side, self.out, self.cover.clone())
            .throw(self.side * SLEEVE_THROW)
            .shade(shade)
            .cut(self.cut)
            .rim(md::c(planes.mark));
        let sleeve = self.art.unwrap_or_else(|| {
            Cover::new(self.side).url(self.cover).named(self.name).radius(SLEEVE).into_any_element()
        });
        div().relative().flex_none().w(dp(Self::width(self.side, self.out))).h(dp(self.side)).child(
            div()
                .relative()
                .size(dp(self.side))
                .child(under)
                .child(div().relative().size_full().child(sleeve)),
        )
    }
}

/// The sleeve of what is playing, with its record: out while it plays, back in when it stops, in and out again when the
/// song changes. It lies on a slab.
#[derive(IntoElement)]
pub struct LiveSleeve {
    id: ElementId,
    side: f32,
    url: Option<SharedString>,
    playing: bool,
    look: &'static Look,
}

/// How far out the record is while it plays, and while it waits, over the side of the sleeve.
const LIVE_OUT: (f32, f32) = (0.40, 0.12);
/// How long it takes to go in and come out again when the song changes.
const TURN_MS: u32 = 620;
/// The shadow it throws on its slab, in dp.
const LIVE_THROW: f32 = 3.0;

impl LiveSleeve {
    pub fn new(id: impl Into<ElementId>, side: f32, url: Option<SharedString>, playing: bool) -> Self {
        Self { id: id.into(), side, url, playing, look: crate::world::look() }
    }

    pub fn look(mut self, look: &'static Look) -> Self {
        self.look = look;
        self
    }

    /// The width it takes, in dp.
    pub fn width(side: f32) -> f32 {
        SleeveAndRecord::width(side, LIVE_OUT.0)
    }
}

fn fingerprint(url: Option<&str>) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    hasher.finish()
}

impl RenderOnce for LiveSleeve {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let rest = if self.playing { LIVE_OUT.0 } else { LIVE_OUT.1 };
        let out =
            crate::motion::follow(ElementId::from((self.id.clone(), "out")), rest, MOTION_TRACK, window, cx);
        let song = fingerprint(self.url.as_deref());
        let turn = crate::motion::since_change(
            ElementId::from((self.id.clone(), "song")),
            song,
            TURN_MS,
            window,
            cx,
        );
        let dip = turn.map_or(0.0, |ms| (ms as f32 / TURN_MS as f32 * std::f32::consts::PI).sin());
        let planes = &self.look.planes;
        let under = UnderSleeve::new(self.side, out * (1.0 - dip), self.url.clone())
            .throw(LIVE_THROW)
            .shade(md::c(planes.lip))
            .rim(md::c(planes.mark));
        let cover = LiveCover::new((self.id, "art"), self.side, self.url).radius(SLEEVE);
        div().relative().flex_none().w(dp(Self::width(self.side))).h(dp(self.side)).child(
            div()
                .relative()
                .size(dp(self.side))
                .child(under)
                .child(div().relative().size_full().child(cover)),
        )
    }
}

/// The room a record needs to be told from a disc of black: under this a sleeve stays closed.
pub const LEAST_SIDE: f32 = 84.0;

/// Where the needle rests on a record, over its radius, `t` of the way through its side. Pure.
pub fn needle_at(t: f32) -> f32 {
    GROOVE_OUT - (GROOVE_OUT - GROOVE_IN) * t.clamp(0.0, 1.0)
}

/// The share of a side played when the needle is `r` of the radius from the centre. Pure, the inverse of
/// [`needle_at`].
pub fn played_at(r: f32) -> f32 {
    ((GROOVE_OUT - r) / (GROOVE_OUT - GROOVE_IN)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_album_has_a_smooth_band_where_each_track_ends() {
        let minutes = |m: u64| Duration::from_secs(60 * m);
        let cut = Cut::album(&[minutes(3), minutes(6), minutes(3)]);
        let smooth: Vec<usize> = (0..BINS).filter(|ix| cut.rings[*ix] <= 0.0).collect();
        assert!(smooth.contains(&(BINS / 4)) && smooth.contains(&(BINS * 3 / 4)), "{smooth:?}");
        assert!(smooth.len() <= 6, "only between tracks: {smooth:?}");
        assert_eq!(Cut::album(&[minutes(3)]).name, Cut::plain().name, "one track has no gap");
    }

    #[test]
    fn a_loud_song_and_a_quiet_one_are_two_records() {
        let loud = Cut::song(Some(&Solco::sample(|_| 1.0)));
        let quiet = Cut::song(Some(&Solco::sample(|_| 0.2)));
        assert_ne!(loud.name, quiet.name);
        assert_eq!(Cut::song(None).name, Cut::plain().name);
    }

    #[test]
    fn a_disc_is_empty_outside_dark_inside_and_lit_from_the_upper_left() {
        let disc = press(192, &[EVEN; BINS]);
        assert_eq!(disc.get_pixel(0, 0).0[3], 0);
        let sum = |x: u32, y: u32| disc.get_pixel(x, y).0[..3].iter().map(|c| u32::from(*c)).sum::<u32>();
        let area = |cx: u32, cy: u32| {
            (cx - 4..cx + 4)
                .flat_map(|x| (cy - 4..cy + 4).map(move |y| (x, y)))
                .map(|(x, y)| sum(x, y))
                .sum::<u32>()
        };
        assert!(area(48, 54) > 2 * area(140, 46), "the blade of light");
    }

    #[test]
    fn a_sleeve_shades_the_near_side_of_its_record_only() {
        // A sleeve of side 100 with its record 42 out: the disc is centred at 92, 50.
        let part = shaded_part((100.0, 0.0), (92.0, 50.0, 48.5), (6.0, 4.0));
        assert!(part.len() > 6);
        for (x, y) in &part {
            assert!((100.0..=106.0).contains(x), "{x}");
            assert!((x - 92.0).hypot(y - 50.0) <= 48.5 + 0.1, "inside the disc: {x} {y}");
        }
        // Towards the end of a song the light comes from the other side.
        assert!(shaded_part((100.0, 0.0), (92.0, 50.0, 48.5), (-6.0, 4.0)).is_empty());
    }

    #[test]
    fn the_needle_goes_in_and_comes_back() {
        assert!(needle_at(0.0) > needle_at(1.0));
        for t in [0.0, 0.25, 0.8, 1.0] {
            assert!((played_at(needle_at(t)) - t).abs() < 1e-4);
        }
        assert!((played_at(1.0)).abs() < 1e-6, "past the rim is the start");
    }

    #[test]
    fn a_disc_is_drawn_at_the_size_it_is_shown() {
        assert_eq!(side_for(436.4), 436);
        assert_eq!(side_for(12.0), SIDES.0);
        assert_eq!(side_for(4000.0), SIDES.1);
    }
}
