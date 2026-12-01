//! The «Liquid Glass» surfaces (`crate::style`). GPUI has no live backdrop blur, so the glass is drawn from
//! what is already blurred: the playing cover's 96 px backdrop (`Core::artwork_theme`), toned once per cover
//! off the UI thread (`m3::glass::backdrop`: more saturation, luminance capped so text stays readable) and
//! kept as one texture in [`Glass`], a global.
//!
//! - The window paints it under everything ([`window_backdrop`]), cover-fitted to the window.
//! - A floating surface ([`pane`]: the capsule player, menus, dialogs, notices) paints the same texture
//!   cropped to its own place in the window, with its corner radius, so it looks cut from the same sheet,
//!   then a tint, a light rim and a specular top edge. Panels lying on the window ([`panel_fill`]) need
//!   no crop: the backdrop is already under them.
//!
//! Nothing runs per frame: a new cover asks for one redraw of the windows, and its 500 ms cross-fade asks
//! for frames only while it runs (a cut with reduced motion).

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, Bounds, BoxShadow, Corners, Div, Entity, Hsla, ParentElement, Pixels, RenderImage, Styled, Window,
    canvas, div, point, px, size,
};
use psytify_design::m3::{self, glass as tokens};

use crate::core_model::CoreModel;
use crate::theme::{dp, raw};

/// The backdrop texture and its cross-fade.
#[derive(Default)]
pub struct Glass {
    /// The cover followed (`None`: the fallback).
    url: Option<String>,
    /// Bumped at every new cover: an answer for an older one is ignored.
    epoch: u64,
    /// Whether the cover has been asked for at least once.
    started: bool,
    /// The accent colour the backdrop is toned to (`None`: the cover as it is).
    tint: Option<psytify_design::tokens::color::Rgba>,
    current: Option<Arc<RenderImage>>,
    /// The texture fading out, and when the fade began.
    previous: Option<(Arc<RenderImage>, Instant)>,
    /// Textures no longer painted, dropped from the atlas at the next draw of the window.
    retired: Vec<Arc<RenderImage>>,
}

impl gpui::Global for Glass {}

/// What a draw paints: the texture, and the one fading out with how far the fade is (0..1).
#[derive(Clone, Default)]
pub struct Layers {
    pub current: Option<Arc<RenderImage>>,
    pub previous: Option<Arc<RenderImage>>,
    /// Opacity of `current` over `previous`.
    pub t: f32,
}

fn texture(rgba: Vec<u8>) -> Option<Arc<RenderImage>> {
    crate::covers::square_texture(tokens::BACKDROP_SIDE, &rgba)
}

/// Follows the playing cover (`url`; `None` gives the fallback glow). Call while the glass style is on; a
/// cover already followed costs a comparison.
pub fn follow(url: Option<&str>, core: &Entity<CoreModel>, cx: &mut App) {
    let glass = cx.default_global::<Glass>();
    // A fixed accent tones the cover's backdrop towards its colour (the glass itself is unchanged).
    let tint = crate::accent::current().accent_index().and_then(crate::accent::swatch);
    if glass.started && glass.url.as_deref() == url && glass.tint == tint {
        return;
    }
    glass.started = true;
    glass.tint = tint;
    glass.url = url.map(str::to_owned);
    glass.epoch += 1;
    let epoch = glass.epoch;
    let answer = url.and_then(|url| core.read(cx).artwork_theme(url.to_owned()));
    cx.spawn(async move |cx| {
        let theme = match answer {
            Some(answer) => answer.await.ok().flatten(),
            None => None,
        };
        let image = cx
            .background_executor()
            .spawn(async move {
                let rgba = match theme {
                    Some(theme) => match tint {
                        Some(tint) => {
                            tokens::backdrop_tinted(theme.backdrop.side, &theme.backdrop.rgba, tint)
                        }
                        None => tokens::backdrop(theme.backdrop.side, &theme.backdrop.rgba),
                    },
                    None => tokens::fallback(),
                };
                texture(rgba)
            })
            .await;
        cx.update(|cx| {
            let reduced = crate::motion::reduced(cx);
            let glass = cx.default_global::<Glass>();
            if glass.epoch != epoch {
                return;
            }
            let old = std::mem::replace(&mut glass.current, image);
            if let Some((fading, _)) = glass.previous.take() {
                glass.retired.push(fading);
            }
            match old {
                Some(old) if !reduced => glass.previous = Some((old, Instant::now())),
                Some(old) => glass.retired.push(old),
                None => {}
            }
            // Every view redraws once with the new texture (cached ones too: a menu open in a page).
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Called once per draw of a window, before its surfaces: drops the retired textures, ends the fade (one
/// more full redraw, so no cached view keeps the old texture), asks for the next frame while it fades.
pub fn frame(window: &mut Window, cx: &mut App) -> Layers {
    let Some(glass) = cx.try_global::<Glass>() else { return Layers::default() };
    let fade_ms = m3::motion::COLOR_FADE_MS as f32;
    let t =
        glass.previous.as_ref().map_or(1.0, |(_, since)| since.elapsed().as_secs_f32() * 1000.0 / fade_ms);
    let (done, has_retired) = (t >= 1.0 && glass.previous.is_some(), !glass.retired.is_empty());
    if done || has_retired {
        let glass = cx.global_mut::<Glass>();
        for image in glass.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        if done {
            if let Some((old, _)) = glass.previous.take() {
                glass.retired.push(old);
            }
            // Not inside this draw: right after it.
            cx.defer(|cx| cx.refresh_windows());
        }
    }
    let glass = cx.global::<Glass>();
    let previous = glass.previous.as_ref().map(|(image, _)| image.clone());
    if previous.is_some() {
        window.request_animation_frame();
    }
    Layers { current: glass.current.clone(), previous, t: ease(t) }
}

/// The layers as they are now, for surfaces drawn by other views (no frame bookkeeping).
pub fn layers(cx: &App) -> Layers {
    let Some(glass) = cx.try_global::<Glass>() else { return Layers::default() };
    let fade_ms = m3::motion::COLOR_FADE_MS as f32;
    let t =
        glass.previous.as_ref().map_or(1.0, |(_, since)| since.elapsed().as_secs_f32() * 1000.0 / fade_ms);
    Layers {
        current: glass.current.clone(),
        previous: glass.previous.as_ref().map(|(image, _)| image.clone()),
        t: ease(t),
    }
}

/// Cubic ease-out, as the colour fades.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// The square backdrop cover-fitted to the window (logical pixels from the window's origin).
pub fn cover_box(viewport: gpui::Size<Pixels>) -> Bounds<Pixels> {
    let side = viewport.width.max(viewport.height);
    Bounds::new(point((viewport.width - side) / 2.0, (viewport.height - side) / 2.0), size(side, side))
}

/// Paints `image` cropped to `bounds`, as the window shows it there, with `radius`.
fn paint_crop(image: &Arc<RenderImage>, bounds: Bounds<Pixels>, radius: Pixels, window: &mut Window) {
    let cover = cover_box(window.viewport_size());
    let _ = window.paint_image(bounds, cover, Corners::all(radius), image.clone(), 0, false);
}

/// The backdrop as wide as the window, behind everything.
pub fn window_backdrop(layers: &Layers) -> Div {
    let paint = |image: Option<Arc<RenderImage>>| {
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                if let Some(image) = &image {
                    // The whole texture, clipped by the window: no sub-texel crop, so the window and the
                    // surfaces cropped from it line up.
                    let cover = cover_box(window.viewport_size());
                    let _ = window.paint_image(cover, cover, Corners::default(), image.clone(), 0, false);
                }
            },
        )
        .absolute()
        .size_full()
    };
    let mut root = div().absolute().top_0().left_0().size_full();
    if let Some(previous) = layers.previous.clone() {
        root = root.child(paint(Some(previous)));
    }
    root.child(div().absolute().size_full().opacity(layers.t).child(paint(layers.current.clone())))
}

/// The kind of glass surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// A surface over the content: capsule player, menu, dialog, notice.
    Float,
    /// A small floating chip.
    Chip,
}

/// The combined tint of a floating surface: the shade then the frost, as one fill.
fn float_tint() -> Hsla {
    let (shade, frost) = (tokens::FLOAT_SHADE, tokens::FLOAT_FILL);
    let (a1, a2) = (f32::from(shade.a()) / 255.0, f32::from(frost.a()) / 255.0);
    let a = 1.0 - (1.0 - a1) * (1.0 - a2);
    let channel = |s: u8, f: u8| {
        if a <= 0.0 { 0.0 } else { (f32::from(s) * a1 * (1.0 - a2) + f32::from(f) * a2) / (255.0 * a) }
    };
    gpui::Rgba {
        r: channel(shade.r(), frost.r()),
        g: channel(shade.g(), frost.g()),
        b: channel(shade.b(), frost.b()),
        a,
    }
    .into()
}

/// The glass of a floating surface, to put first in it (`absolute`, its full size, `radius` dp corners): the
/// backdrop cropped to its place, the tint, the rim and the specular edge, and a soft shadow. The surface's
/// content goes after it (`relative`) and the surface itself has no fill.
pub fn pane(kind: Pane, radius: f32, cx: &App) -> Div {
    let layers = layers(cx);
    let r = dp(radius);
    let crop = |image: Option<Arc<RenderImage>>| {
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if let Some(image) = &image {
                    paint_crop(image, bounds, r, window);
                }
            },
        )
        .absolute()
        .size_full()
    };
    let mut glass = div().absolute().top_0().left_0().size_full().rounded(r);
    if kind == Pane::Float {
        glass = glass.shadow(vec![BoxShadow {
            color: raw(tokens::SHADOW),
            offset: point(px(0.0), dp(tokens::SHADOW_Y)),
            blur_radius: dp(tokens::SHADOW_BLUR),
            spread_radius: px(0.0),
            inset: false,
        }]);
    }
    if let Some(previous) = layers.previous.clone() {
        glass = glass.child(crop(Some(previous)));
    }
    glass
        .child(div().absolute().size_full().opacity(layers.t).child(crop(layers.current.clone())))
        .child(edges(radius, float_tint()))
}

/// The tint and the rim of a glass surface (one quad), and its specular top edge.
fn edges(radius: f32, fill: Hsla) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(dp(radius))
        .bg(fill)
        .border(dp(1.0))
        .border_color(rim())
        .child(specular(radius))
}

/// The specular top edge: a strip only as tall as the corner, so a software renderer does not shade the
/// whole surface again for a 1 dp line (GPUI shades a border quad over its full area).
pub fn specular(radius: f32) -> Div {
    let r = dp(radius);
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(r)
        .rounded_t(r)
        .border_t(dp(1.0))
        .border_color(raw(tokens::SPECULAR))
}

/// The rim's colour: the panels draw it as the border of their own fill (no extra quad).
pub fn rim() -> Hsla {
    raw(tokens::RIM)
}

/// A panel lying on the window (sidebar, page, side panel): its glass fill. `page`: the content panel,
/// barely frosted.
pub fn panel_fill(page: bool) -> Hsla {
    raw(if page { tokens::PAGE_FILL } else { tokens::PANEL_FILL })
}

/// The fill of a chip at rest in glass: frosted, with the rim (`None` in the other styles).
pub fn chip_fill() -> Option<(Hsla, Hsla)> {
    crate::style::glass().then(|| (raw(tokens::PANEL_FILL), raw(tokens::RIM)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backdrop_covers_the_window_centred() {
        let cover = cover_box(size(px(1600.0), px(900.0)));
        assert_eq!(cover.size.width, px(1600.0));
        assert_eq!(cover.size.height, px(1600.0));
        assert_eq!(cover.origin.x, px(0.0));
        assert_eq!(cover.origin.y, px(-350.0));
    }

    #[test]
    fn the_float_tint_is_the_shade_then_the_frost() {
        let tint = gpui::Rgba::from(float_tint());
        let (a1, a2) =
            (f32::from(tokens::FLOAT_SHADE.a()) / 255.0, f32::from(tokens::FLOAT_FILL.a()) / 255.0);
        // Over black and over white, one fill gives what the two layers give.
        for base in [0.0_f32, 1.0] {
            let two = (base * (1.0 - a1)) * (1.0 - a2) + a2;
            let one = base * (1.0 - tint.a) + tint.r * tint.a;
            assert!((two - one).abs() < 1e-4, "base {base}: {two} vs {one}");
        }
        assert!(ease(1.0) == 1.0 && ease(0.0) == 0.0);
    }
}
