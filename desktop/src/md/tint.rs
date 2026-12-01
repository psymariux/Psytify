//! Per-cover colour, as the reference design paints it (`rememberPaletteColor`: the last colour held, the new one faded in
//! over `tween(500)`). A [`Tinted`] asks the core once per cover for its `ArtworkTheme` (palette, schemes and a
//! pre-blurred 96 px backdrop, computed off the UI thread and cached by the core), turns the backdrop into a
//! texture once, and gives the colours of the moment: frames are asked only while a fade runs.

use std::sync::Arc;
use std::time::Instant;

use gpui::{AppContext, BorrowAppContext, Context, Entity, RenderImage, Window};
use psytify_core::artwork::ArtworkTheme;
use psytify_design::m3;
use psytify_design::tokens::color::Rgba;

use crate::core_model::CoreModel;
use crate::theme::md;

/// The colours a screen takes from its cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint {
    /// The Spotify-style player gradient's top (ends in `PLAYER_BACKDROP`).
    pub player: Rgba,
    /// Detail-page header colour.
    pub immersive: Rgba,
    /// The Home ambient glow (dark theme shaping applied).
    pub glow: Rgba,
    /// The cover scheme's primary (dark), for accents on immersive screens.
    pub primary: Rgba,
}

impl Tint {
    /// Before any cover: the reference design's grey fallbacks.
    pub fn neutral() -> Self {
        let scheme = md::scheme();
        Self {
            player: scheme.surface_container_highest,
            immersive: m3::color::PLAYER_BACKDROP,
            glow: scheme.surface_container,
            primary: scheme.primary,
        }
    }

    /// A fixed accent colours the app: the same everywhere, whatever plays (computed from the cached scheme).
    fn fixed() -> Self {
        let scheme = md::scheme();
        Self {
            player: md::lerp(scheme.primary_container, scheme.primary, 0.4),
            immersive: scheme.primary_container,
            glow: scheme.primary_container,
            primary: scheme.primary,
        }
    }

    fn of(theme: &ArtworkTheme) -> Self {
        Self {
            player: theme.player,
            immersive: theme.immersive,
            glow: theme.glow_dark().unwrap_or_else(|| md::scheme().surface_container),
            primary: theme.dark.primary,
        }
    }

    fn lerp(self, to: Self, t: f32) -> Self {
        Self {
            player: md::lerp(self.player, to.player, t),
            immersive: md::lerp(self.immersive, to.immersive, t),
            glow: md::lerp(self.glow, to.glow, t),
            primary: md::lerp(self.primary, to.primary, t),
        }
    }
}

/// `FastOutSlowIn`, close enough for a colour: cubic ease-out.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// One cover's theme, held by a view.
pub struct Tinted {
    url: Option<String>,
    backdrop: Option<Arc<RenderImage>>,
    /// Textures replaced, dropped from the atlas at the next draw.
    retired: Vec<Arc<RenderImage>>,
    from: Tint,
    to: Tint,
    since: Option<Instant>,
    /// Bumped at every new cover: an answer for an older one is ignored.
    epoch: u64,
}

impl Default for Tinted {
    fn default() -> Self {
        Self::new()
    }
}

impl Tinted {
    pub fn new() -> Self {
        let neutral = Tint::neutral();
        Self {
            url: None,
            backdrop: None,
            retired: Vec::new(),
            from: neutral,
            to: neutral,
            since: None,
            epoch: 0,
        }
    }

    /// Follows the cover `url`: on a change asks the core for its theme; the view `V` is updated through
    /// `slot` when it arrives.
    pub fn follow<V: 'static>(
        &mut self,
        url: Option<&str>,
        core: &Entity<CoreModel>,
        slot: fn(&mut V) -> &mut Tinted,
        cx: &mut Context<V>,
    ) {
        if self.url.as_deref() == url {
            return;
        }
        self.url = url.map(str::to_owned);
        self.epoch += 1;
        let epoch = self.epoch;
        let Some(url) = url else { return };
        let Some(answer) = core.read(cx).artwork_theme(url.to_owned()) else { return };
        cx.spawn(async move |this, cx| {
            let theme = answer.await.ok().flatten();
            let backdrop = match theme.clone() {
                Some(theme) => {
                    cx.background_spawn(async move {
                        crate::covers::square_texture(theme.backdrop.side, &theme.backdrop.rgba)
                    })
                    .await
                }
                None => None,
            };
            this.update(cx, |view, cx| {
                let reduced = crate::motion::reduced(cx);
                let tinted = slot(view);
                if tinted.epoch == epoch {
                    tinted.arrive(theme.as_deref(), backdrop, reduced);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn arrive(&mut self, theme: Option<&ArtworkTheme>, backdrop: Option<Arc<RenderImage>>, reduced: bool) {
        let now = Instant::now();
        let target = theme.map_or_else(Tint::neutral, Tint::of);
        self.from = self.tint_at(now);
        self.to = target;
        self.since = if reduced || self.from == target { None } else { Some(now) };
        if let Some(old) = std::mem::replace(&mut self.backdrop, backdrop) {
            self.retired.push(old);
        }
    }

    fn tint_at(&self, now: Instant) -> Tint {
        match self.since {
            Some(since) => {
                let t = now.saturating_duration_since(since).as_secs_f32() * 1000.0
                    / m3::motion::COLOR_FADE_MS as f32;
                self.from.lerp(self.to, ease(t))
            }
            None => self.to,
        }
    }

    /// The colours to draw now; while the fade runs it asks the window for the next frame.
    pub fn tint(&mut self, window: &mut Window) -> Tint {
        // A fixed accent: the cover tints nothing, no fade.
        if crate::accent::fixed().is_some() {
            for image in self.retired.drain(..) {
                let _ = window.drop_image(image);
            }
            return Tint::fixed();
        }
        let now = Instant::now();
        if let Some(since) = self.since {
            if now.saturating_duration_since(since).as_millis() >= u128::from(m3::motion::COLOR_FADE_MS) {
                self.since = None;
            } else {
                window.request_animation_frame();
            }
        }
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        self.tint_at(now)
    }

    /// The blurred cover, once it has arrived.
    pub fn backdrop(&self) -> Option<Arc<RenderImage>> {
        // A fixed accent: no cover shows through.
        if crate::accent::fixed().is_some() {
            return None;
        }
        self.backdrop.clone()
    }
}

/// Covers whose colours are kept for the object pages' headers.
const CACHE_LEN: usize = 48;

enum Slot {
    Pending,
    Ready(Option<Tint>),
}

/// The colours of the covers that headers show (album, playlist, artist, profile), asked from the core once
/// per cover and kept for the last [`CACHE_LEN`] covers (LRU). A header reads it while drawing: an unknown
/// cover starts the request and the windows redraw when it arrives.
pub struct ThemeCache {
    core: Entity<CoreModel>,
    slots: Vec<(String, Slot)>,
}

impl gpui::Global for ThemeCache {}

impl ThemeCache {
    pub fn install(cx: &mut gpui::App, core: Entity<CoreModel>) {
        cx.set_global(Self { core, slots: Vec::new() });
    }

    /// The colours of `url`, once known (`None` while asking or for a cover without a theme).
    pub fn lookup(url: &str, cx: &mut gpui::App) -> Option<Tint> {
        if !cx.has_global::<Self>() {
            return None;
        }
        let core = cx.update_global(|cache: &mut Self, _| {
            if let Some(ix) = cache.slots.iter().position(|(key, _)| key == url) {
                let entry = cache.slots.remove(ix);
                let found = match &entry.1 {
                    Slot::Ready(tint) => Some(*tint),
                    Slot::Pending => Some(None),
                };
                cache.slots.push(entry);
                return Err(found.flatten());
            }
            if cache.slots.len() >= CACHE_LEN {
                // The oldest finished entry goes; a pending one stays until it lands.
                if let Some(ix) = cache.slots.iter().position(|(_, slot)| matches!(slot, Slot::Ready(_))) {
                    cache.slots.remove(ix);
                }
            }
            cache.slots.push((url.to_owned(), Slot::Pending));
            Ok(cache.core.clone())
        });
        let core = match core {
            Ok(core) => core,
            Err(found) => return found,
        };
        let answer = core.read(cx).artwork_theme(url.to_owned())?;
        let url = url.to_owned();
        cx.spawn(async move |cx| {
            let theme = answer.await.ok().flatten();
            cx.update(|cx| {
                cx.update_global(|cache: &mut Self, _| {
                    if let Some((_, slot)) = cache.slots.iter_mut().find(|(key, _)| *key == url) {
                        *slot = Slot::Ready(theme.as_deref().map(Tint::of));
                    }
                });
                cx.refresh_windows();
            });
        })
        .detach();
        None
    }
}

/// The colour of a header for `url`, faded in over 500 ms from the page colour when it arrives (`id` keeps
/// the fade's clock). `None` before it is known.
pub fn header_tint(
    id: impl Into<gpui::ElementId>,
    url: Option<&str>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Option<(Rgba, f32)> {
    // A fixed accent colours every header the same.
    if crate::accent::fixed().is_some() && md::artwork_glow() {
        return Some((Tint::fixed().immersive, 1.0));
    }
    // AMOLED: no colour from the artwork.
    let url = url.filter(|_| md::artwork_glow());
    let tint = url.and_then(|url| ThemeCache::lookup(url, cx));
    let elapsed = crate::motion::since_change(id, tint.is_some(), m3::motion::COLOR_FADE_MS, window, cx);
    let tint = tint?;
    let t = elapsed.map_or(1.0, |ms| ease(ms as f32 / m3::motion::COLOR_FADE_MS as f32));
    Some((tint.immersive, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fade_starts_from_where_it_is_and_lands_on_the_target() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.5) > 0.5, "ease-out is ahead at half time");
        let a = Tint::neutral();
        let b = Tint { player: Rgba::rgb(200, 0, 0), ..a };
        assert_eq!(a.lerp(b, 1.0), b);
        assert_eq!(a.lerp(b, 0.0), a);
    }
}
