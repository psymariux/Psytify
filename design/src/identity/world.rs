//! The worlds of the desktop (D-057, «Meridiana»): hand-tuned colours, one at a time on screen.
//!
//! The everyday window is quiet: porcelain by day, warm black lacquer by night, the same for every record. The world is
//! the colour of what lies on it: the head of a page, the key to press, the row that plays. In full screen it is the
//! table itself: by day it fills the window, by night it is what the lamp lights ([`Light::Full`]).
//! A cover never gives its own colour to the interface. It chooses the closest world ([`of_cover`]), so a badly
//! printed sleeve cannot make an ugly window, and every pair of text and ground is measured by the tests below.

use crate::m3::Scheme;
use crate::tokens::color::Rgba;

const fn hex(rgb: u32) -> Rgba {
    Rgba::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// One world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct World {
    /// The value saved in `config.json`.
    pub key: &'static str,
    /// The name shown in Settings.
    pub label: &'static str,
    /// The table in full light, and the lit things on a quiet window. Light enough for ink text.
    pub ground: Rgba,
    /// The hard shadow on the ground.
    pub shade: Rgba,
    /// Text on the ground: near black, with the world's own hue.
    pub ink: Rgba,
    /// Second text on the ground. Never a grey.
    pub deep: Rgba,
    /// The action and what is chosen on the ground itself: keys, progress, hearts.
    pub mark: Rgba,
    /// The same on porcelain, by day.
    pub accent: Rgba,
    /// The same by night, on black lacquer.
    pub glow: Rgba,
}

/// Psytify's own: the persimmon it is named after in the mascot, Kaki.
pub const KAKI: World = World {
    key: "psytify",
    label: "Kaki",
    ground: hex(0xF87A3A),
    shade: hex(0xD0531B),
    ink: hex(0x1E0A03),
    deep: hex(0x4E1804),
    mark: hex(0x821B05),
    accent: hex(0xC84400),
    glow: hex(0xFF8C56),
};
pub const GOLD: World = World {
    key: "yellow",
    label: "Oro",
    ground: hex(0xF7C041),
    shade: hex(0xD99A1C),
    ink: hex(0x1C1405),
    deep: hex(0x5A4007),
    mark: hex(0xA8330C),
    accent: hex(0x9C5600),
    glow: hex(0xFAC54F),
};
pub const BRICK: World = World {
    key: "red",
    label: "Mattone",
    ground: hex(0xEA6B5E),
    shade: hex(0xBF4539),
    ink: hex(0x1F0403),
    deep: hex(0x4C0A08),
    mark: hex(0x780C0D),
    accent: hex(0xC02C26),
    glow: hex(0xFA9184),
};
pub const ROSE: World = World {
    key: "pink",
    label: "Rosa",
    ground: hex(0xF590A8),
    shade: hex(0xD3607C),
    ink: hex(0x28050F),
    deep: hex(0x5F0F2B),
    mark: hex(0x980E38),
    accent: hex(0xC32A61),
    glow: hex(0xFCA2B7),
};
pub const WISTERIA: World = World {
    key: "violet",
    label: "Glicine",
    ground: hex(0xBE98E9),
    shade: hex(0x966BC4),
    ink: hex(0x1A0628),
    deep: hex(0x431760),
    mark: hex(0x5E1684),
    accent: hex(0x803DBB),
    glow: hex(0xD1B0F8),
};
pub const BLUE: World = World {
    key: "blue",
    label: "Blu",
    ground: hex(0x839EF4),
    shade: hex(0x5773D0),
    ink: hex(0x060E32),
    deep: hex(0x1C2A6C),
    mark: hex(0x24309A),
    accent: hex(0x3D55CF),
    glow: hex(0xA6BAFA),
};
pub const SKY: World = World {
    key: "azure",
    label: "Cielo",
    ground: hex(0x63B5F2),
    shade: hex(0x3389C9),
    ink: hex(0x03162A),
    deep: hex(0x083153),
    mark: hex(0x0A428E),
    accent: hex(0x006CAA),
    glow: hex(0x83C8FD),
};
pub const LAGOON: World = World {
    key: "mint",
    label: "Laguna",
    ground: hex(0x4CC3B4),
    shade: hex(0x249384),
    ink: hex(0x021C1A),
    deep: hex(0x063D3A),
    mark: hex(0x04504C),
    accent: hex(0x0F7369),
    glow: hex(0x67D7C8),
};
pub const LEAF: World = World {
    key: "green",
    label: "Foglia",
    ground: hex(0x7CCA6B),
    shade: hex(0x4E9C42),
    ink: hex(0x051909),
    deep: hex(0x0C3C15),
    mark: hex(0x0A5228),
    accent: hex(0x39792A),
    glow: hex(0x92DA82),
};
/// For covers without colour: black and white looks its best on sand, with one kaki key.
pub const SAND: World = World {
    key: "sand",
    label: "Sabbia",
    ground: hex(0xE4D3B2),
    shade: hex(0xC1AB82),
    ink: hex(0x1E1710),
    deep: hex(0x57462D),
    mark: hex(0xB8380C),
    accent: hex(0xC84400),
    glow: hex(0xEFE0C4),
};

/// In the order of the swatches in Settings: Psytify's own first, then around the wheel, sand last.
pub const WORLDS: [World; 10] = [KAKI, GOLD, BRICK, ROSE, WISTERIA, BLUE, SKY, LAGOON, LEAF, SAND];

/// The world saved under `key`. Keys are those of the accents before D-057, so an old choice still reads.
pub fn by_key(key: &str) -> Option<usize> {
    let key = if key == "orange" { KAKI.key } else { key };
    WORLDS.iter().position(|world| world.key == key)
}

/// The light in the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Light {
    /// A porcelain window: the world is the colour of what lies on it.
    #[default]
    Day,
    /// Warm black lacquer.
    Night,
    /// Night with a black room, for OLED screens.
    Black,
    /// The world is the table and fills the window: the full screen by day, the yearly story, and whatever is lit on a
    /// quiet window. Not a choice in Settings.
    Full,
}

/// What things are made of under one light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Planes {
    /// What fills the window.
    pub room: Rgba,
    /// Text and second text, on the room and on the slabs alike.
    pub text: Rgba,
    pub soft: Rgba,
    /// Lacquer: the sidebar, lists, cards, the player bar.
    pub slab: Rgba,
    /// A step above a slab: menus over it, a row under the pointer when it must be opaque.
    pub raised: Rgba,
    /// The lower edge of a slab.
    pub lip: Rgba,
    /// The hard shadow on the room.
    pub shadow: Rgba,
    /// The pool of light round the turntable in full screen: the sun on the table by day, the lamp in the room by
    /// night. What lies in it is painted as by day, and its shadow is the world's own.
    pub pool: Rgba,
    /// The chosen row on a slab.
    pub chosen: Rgba,
    /// The part of a song still to play, on a slab.
    pub rest: Rgba,
    /// The action colour, and text or glyphs on it.
    pub mark: Rgba,
    pub on_mark: Rgba,
    /// The lower edge of a key in the action colour.
    pub mark_lip: Rgba,
}

/// White lacquer: warm, never paper white.
const SLAB_DAY: Rgba = hex(0xFEFDFA);
const RAISED_DAY: Rgba = hex(0xF5F0EA);
/// Porcelain, a step under it: it lets the slabs stand out and the covers be the only colour.
const ROOM_DAY: Rgba = hex(0xEAE6DE);
const LIP_DAY: Rgba = hex(0xD9D1C7);
const SHADOW_DAY: Rgba = hex(0xD6CEC3);
const TEXT_DAY: Rgba = hex(0x201713);
const SOFT_DAY: Rgba = hex(0x66584C);
const REST_DAY: Rgba = hex(0x99897B);
/// Black lacquer: a black with the warmth of the wood under it, never blue, never grey.
const ROOM_NIGHT: Rgba = hex(0x110D0C);
const SLAB_NIGHT: Rgba = hex(0x27211E);
const RAISED_NIGHT: Rgba = hex(0x362F2B);
const LIP_NIGHT: Rgba = hex(0x080605);
const SHADOW_NIGHT: Rgba = hex(0x040303);
const TEXT_NIGHT: Rgba = hex(0xF6EFE6);
const SOFT_NIGHT: Rgba = hex(0xBCB1A4);
const REST_NIGHT: Rgba = hex(0x877A70);
const SLAB_BLACK: Rgba = hex(0x1A1512);
const RAISED_BLACK: Rgba = hex(0x2A231F);

/// Between two colours at `t`, in sRGB.
const fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    const fn channel(a: u8, b: u8, t: f32) -> u8 {
        (a as f32 + (b as f32 - a as f32) * t + 0.5) as u8
    }
    Rgba::rgb(channel(a.r(), b.r(), t), channel(a.g(), b.g(), t), channel(a.b(), b.b(), t))
}

const BLACK: Rgba = hex(0x000000);

impl World {
    /// The planes of this world under `light`.
    pub const fn planes(&self, light: Light) -> Planes {
        let glow_lip = mix(self.glow, BLACK, 0.38);
        match light {
            Light::Day => Planes {
                room: ROOM_DAY,
                text: TEXT_DAY,
                soft: SOFT_DAY,
                slab: SLAB_DAY,
                raised: RAISED_DAY,
                lip: LIP_DAY,
                shadow: SHADOW_DAY,
                pool: self.ground,
                chosen: mix(SLAB_DAY, self.ground, 0.24),
                rest: REST_DAY,
                mark: self.accent,
                on_mark: SLAB_DAY,
                mark_lip: mix(self.accent, BLACK, 0.34),
            },
            Light::Full => Planes {
                room: self.ground,
                text: self.ink,
                soft: self.deep,
                slab: SLAB_DAY,
                raised: RAISED_DAY,
                lip: mix(LIP_DAY, self.ground, 0.22),
                shadow: self.shade,
                pool: mix(self.ground, SLAB_DAY, 0.34),
                chosen: mix(SLAB_DAY, self.ground, 0.30),
                rest: REST_DAY,
                mark: self.mark,
                on_mark: SLAB_DAY,
                mark_lip: mix(self.mark, BLACK, 0.38),
            },
            Light::Night => Planes {
                room: ROOM_NIGHT,
                text: TEXT_NIGHT,
                soft: SOFT_NIGHT,
                slab: SLAB_NIGHT,
                raised: RAISED_NIGHT,
                lip: LIP_NIGHT,
                shadow: SHADOW_NIGHT,
                pool: self.ground,
                chosen: mix(SLAB_NIGHT, self.glow, 0.16),
                rest: REST_NIGHT,
                mark: self.glow,
                on_mark: self.ink,
                mark_lip: glow_lip,
            },
            Light::Black => Planes {
                room: BLACK,
                text: TEXT_NIGHT,
                soft: SOFT_NIGHT,
                slab: SLAB_BLACK,
                raised: RAISED_BLACK,
                lip: BLACK,
                shadow: BLACK,
                pool: self.ground,
                chosen: mix(SLAB_BLACK, self.glow, 0.16),
                rest: REST_NIGHT,
                mark: self.glow,
                on_mark: self.ink,
                mark_lip: glow_lip,
            },
        }
    }

    /// Every Material role of the interface in this world under `light`. Fills one step above their plane
    /// (`surface_container_high`, `surface_container_highest`) and hairlines are the text colour let down, so the
    /// same control sits as well on the room as on a slab.
    pub const fn scheme(&self, light: Light) -> Scheme {
        let p = self.planes(light);
        let day = matches!(light, Light::Day | Light::Full);
        let (text, soft) = (p.text, p.soft);
        let (error, on_error) = if day { (hex(0x86083A), SLAB_DAY) } else { (hex(0xFF9DBB), hex(0x2B0413)) };
        Scheme {
            primary: p.mark,
            on_primary: p.on_mark,
            primary_container: p.chosen,
            on_primary_container: text,
            inverse_primary: if day { self.glow } else { self.mark },
            secondary: soft,
            on_secondary: p.slab,
            secondary_container: p.raised,
            on_secondary_container: text,
            tertiary: soft,
            on_tertiary: p.slab,
            tertiary_container: p.raised,
            on_tertiary_container: text,
            background: p.room,
            on_background: text,
            surface: p.slab,
            on_surface: text,
            surface_variant: p.raised,
            on_surface_variant: soft,
            surface_tint: p.mark,
            inverse_surface: if day { text } else { SLAB_DAY },
            inverse_on_surface: if day { SLAB_DAY } else { TEXT_DAY },
            error,
            on_error,
            error_container: mix(p.slab, error, 0.16),
            on_error_container: text,
            outline: soft,
            outline_variant: text.with_alpha(if day { 38 } else { 34 }),
            scrim: BLACK,
            surface_bright: p.raised,
            surface_dim: p.lip,
            surface_container: p.slab,
            surface_container_high: text.with_alpha(if day { 18 } else { 20 }),
            surface_container_highest: text.with_alpha(if day { 30 } else { 36 }),
            surface_container_low: p.slab,
            surface_container_lowest: p.slab,
            primary_fixed: self.ground,
            primary_fixed_dim: self.shade,
            on_primary_fixed: self.ink,
            on_primary_fixed_variant: self.deep,
            secondary_fixed: p.raised,
            secondary_fixed_dim: p.lip,
            on_secondary_fixed: text,
            on_secondary_fixed_variant: soft,
            tertiary_fixed: p.raised,
            tertiary_fixed_dim: p.lip,
            on_tertiary_fixed: text,
            on_tertiary_fixed_variant: soft,
        }
    }
}

/// sRGB to OKLab, where a distance is how different two colours look.
fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
    let l = (0.412_221_5 * r + 0.536_332_5 * g + 0.051_446 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_397 * b).cbrt();
    let s = (0.088_302_5 * r + 0.281_718_8 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_3 * l + 0.793_617_8 * m - 0.004_072 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904 * l + 0.782_771_8 * m - 0.808_675_8 * s,
    ]
}

/// Cells per side of the copy a cover is read from.
const CELLS: usize = 48;
/// Colours fainter than this do not count towards a hue.
const FAINT: f32 = 0.04;
/// A cover whose mean colour is under this has none.
const COLOURLESS: f32 = 0.006;
/// How far, in degrees, a hue still speaks for a world.
const REACH: f32 = 26.0;
/// A ground closer than this to the sleeve's edge would swallow it.
const VANISH: f32 = 0.17;

/// The world of a cover (index in [`WORLDS`]): the closest to its strongest colour, unless the edge of the sleeve
/// would vanish in it. A cover without colour gets [`SAND`]. `rgba` holds `side` x `side` pixels; anything else
/// gets Psytify's own.
pub fn of_cover(side: usize, rgba: &[u8]) -> usize {
    if side == 0 || rgba.len() < side * side * 4 {
        return 0;
    }
    let (mut hues, mut rim, mut edge) = ([0.0_f32; 36], [0.0_f32; 3], 0.0_f32);
    for y in 0..CELLS {
        for x in 0..CELLS {
            let at = |c: usize| (c * side + side / 2) / CELLS;
            let i = (at(y).min(side - 1) * side + at(x).min(side - 1)) * 4;
            let lab = oklab([rgba[i], rgba[i + 1], rgba[i + 2]].map(|c| f32::from(c) / 255.0));
            // A dark colour is seen as black before it is seen as a hue.
            let seen = if lab[0] < 0.25 { 0.3 } else { 1.0 };
            let strength = (lab[1].hypot(lab[2]) - FAINT).max(0.0) * seen;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let bin = ((lab[2].atan2(lab[1]).to_degrees() + 360.0) / 10.0) as usize % 36;
            hues[bin] += strength;
            if x < 3 || y < 3 || x >= CELLS - 3 || y >= CELLS - 3 {
                (0..3).for_each(|k| rim[k] += lab[k]);
                edge += 1.0;
            }
        }
    }
    let all: f32 = hues.iter().sum();
    if all / ((CELLS * CELLS) as f32) < COLOURLESS {
        return WORLDS.len() - 1;
    }
    let rim = rim.map(|v| v / edge);
    let mut best = (f32::MIN, 0);
    // Sand is only for covers without colour.
    for (ix, world) in WORLDS.iter().enumerate().take(WORLDS.len() - 1) {
        let g = oklab([world.ground.r(), world.ground.g(), world.ground.b()].map(|c| f32::from(c) / 255.0));
        let hue = g[2].atan2(g[1]).to_degrees();
        let own = hues
            .iter()
            .enumerate()
            .map(|(bin, weight)| {
                let away = (bin as f32 * 10.0 + 5.0 - hue + 540.0).rem_euclid(360.0) - 180.0;
                weight * (-(away / REACH).powi(2)).exp()
            })
            .sum::<f32>()
            / all;
        let from_edge = (0..3).map(|k| (g[k] - rim[k]).powi(2)).sum::<f32>().sqrt();
        let score = own - 1.3 * (1.0 - from_edge / VANISH).max(0.0);
        if score > best.0 {
            best = (score, ix);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast::{AA_LARGE, AA_TEXT, UI_COMPONENT, contrast_ratio, relative_luminance};

    const LIGHTS: [Light; 4] = [Light::Day, Light::Night, Light::Black, Light::Full];

    /// `over` as it is seen on `ground`.
    fn seen(over: Rgba, ground: Rgba) -> Rgba {
        mix(ground, over.with_alpha(255), f32::from(over.a()) / 255.0)
    }

    #[test]
    fn keys_are_unique_and_an_old_accent_still_reads() {
        for (i, world) in WORLDS.iter().enumerate() {
            assert_eq!(by_key(world.key), Some(i), "{}", world.label);
        }
        assert_eq!(by_key("orange"), Some(0));
        assert_eq!(by_key("cover"), None);
        for accent in crate::m3::accent::ACCENTS {
            assert!(by_key(accent.key).is_some(), "{}", accent.key);
        }
    }

    #[test]
    fn text_reads_on_the_room_the_slabs_and_every_lit_thing() {
        for world in WORLDS {
            for light in LIGHTS {
                let (p, s) = (world.planes(light), world.scheme(light));
                let name = format!("{} {light:?}", world.label);
                for ground in [p.room, p.slab, p.raised, p.chosen] {
                    assert!(contrast_ratio(s.on_surface, ground) >= AA_TEXT, "text, {name}");
                }
                for ground in [p.room, p.slab, p.raised] {
                    assert!(contrast_ratio(s.on_surface_variant, ground) >= AA_TEXT, "second text, {name}");
                }
                // A control's own fill, on the room and on a slab.
                for ground in [p.room, p.slab] {
                    for fill in [s.surface_container_high, s.surface_container_highest] {
                        assert!(contrast_ratio(s.on_surface, seen(fill, ground)) >= AA_TEXT, "fill, {name}");
                    }
                }
                assert!(contrast_ratio(p.on_mark, p.mark) >= AA_TEXT, "key, {name}");
                assert!(contrast_ratio(p.mark, p.slab) >= AA_TEXT, "mark on a slab, {name}");
                assert!(contrast_ratio(p.mark, p.room) >= UI_COMPONENT, "mark on the room, {name}");
                assert!(contrast_ratio(s.error, p.slab) >= AA_TEXT, "error on a slab, {name}");
                assert!(contrast_ratio(s.error, p.room) >= UI_COMPONENT, "error on the room, {name}");
                assert!(contrast_ratio(s.on_error, s.error) >= AA_TEXT, "on error, {name}");
                assert!(contrast_ratio(s.inverse_on_surface, s.inverse_surface) >= AA_TEXT, "tip, {name}");
                assert!(contrast_ratio(p.rest, p.slab) >= UI_COMPONENT, "song still to play, {name}");
            }
            // The world itself, lit: a hero by night, the full-screen player.
            assert!(contrast_ratio(world.ink, world.ground) >= AA_TEXT, "{}", world.label);
            assert!(contrast_ratio(world.deep, world.ground) >= AA_TEXT, "{}", world.label);
            assert!(contrast_ratio(world.mark, world.ground) >= AA_LARGE, "{}", world.label);
        }
    }

    #[test]
    fn things_stand_out_from_the_room() {
        for world in WORLDS {
            for light in [Light::Day, Light::Night, Light::Full] {
                let p = world.planes(light);
                assert!(contrast_ratio(p.slab, p.room) >= 1.2, "{} {light:?}", world.label);
                assert!(relative_luminance(p.shadow) < relative_luminance(p.room), "{}", world.label);
                assert!(relative_luminance(p.lip) < relative_luminance(p.slab), "{}", world.label);
            }
        }
    }

    fn plain(rgb: [u8; 3]) -> Vec<u8> {
        (0..64 * 64).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect()
    }

    /// A cover with a white edge and a field of one colour.
    fn framed(rgb: [u8; 3]) -> Vec<u8> {
        (0..64 * 64)
            .flat_map(|i| {
                let (x, y) = (i % 64, i / 64);
                let inside = (8..56).contains(&x) && (8..56).contains(&y);
                let c = if inside { rgb } else { [250, 250, 250] };
                [c[0], c[1], c[2], 255]
            })
            .collect()
    }

    #[test]
    fn a_cover_gets_the_closest_world() {
        for (rgb, world) in [
            ([40, 120, 220], SKY),
            ([30, 150, 70], LEAF),
            ([230, 70, 120], ROSE),
            ([250, 200, 30], GOLD),
            ([140, 50, 190], WISTERIA),
            ([20, 160, 150], LAGOON),
        ] {
            assert_eq!(WORLDS[of_cover(64, &framed(rgb))].label, world.label, "{rgb:?}");
        }
    }

    #[test]
    fn a_grey_cover_gets_sand_and_a_broken_one_psytify() {
        for grey in [[0, 0, 0], [128, 128, 128], [255, 255, 255]] {
            assert_eq!(WORLDS[of_cover(64, &plain(grey))], SAND);
        }
        assert_eq!(of_cover(64, &[0; 12]), 0);
        assert_eq!(of_cover(0, &[]), 0);
    }

    #[test]
    fn a_sleeve_never_lies_on_its_own_colour() {
        for world in WORLDS.iter().take(WORLDS.len() - 1) {
            let g = world.ground;
            let picked = WORLDS[of_cover(64, &plain([g.r(), g.g(), g.b()]))];
            assert_ne!(picked.label, world.label, "a cover all in {}", world.label);
        }
    }
}
