//! `PsytifyIdentity.swift`: the canonical identity of `psytify_design::identity` for SwiftUI (the palette, the
//! fixed Psytify scheme, the Moonlit radii of D-017, the 4 pt spacing scale and control sizes of D-013, the
//! semantic type roles with their line heights, and the timing tokens). Generated like the Kotlin tokens: the
//! iOS app never copies a value by hand, and a screen reads a colour, a radius or a role from here.

use std::fmt::Write;

use psytify_design::identity::typography::{self, Family, Role};
use psytify_design::identity::{motion, palette, scheme, shape, space};
use psytify_design::tokens::color::Rgba;

use crate::m3::camel;

/// Where the generated file lives, from the repository root.
pub const IDENTITY_SWIFT: &str = "ios-app/Psytify/Design/PsytifyIdentity.swift";

/// Where the launch screen's background colour lives (read by `UILaunchScreen` in `ios-app/project.yml`), from
/// the repository root.
pub const LAUNCH_BACKGROUND: &str = "ios-app/Psytify/Assets.xcassets/LaunchBackground.colorset/Contents.json";

/// `page-title` -> `pageTitle`; `surface_container_high` -> `surfaceContainerHigh`.
fn lower_camel(name: &str) -> String {
    camel(&name.replace('-', "_"))
}

fn color_literal(c: Rgba) -> String {
    let [r, g, b, a] = c.bytes();
    format!("Color(argb: 0x{a:02X}{r:02X}{g:02X}{b:02X})")
}

/// A Swift floating point literal (`36.0`).
fn number(value: f32) -> String {
    format!("{value:?}")
}

const SHAPES: &[(&str, f32)] = &[
    ("none", shape::NONE),
    ("xs", shape::XS),
    ("s", shape::S),
    ("m", shape::M),
    ("soft", shape::SOFT),
    ("tile", shape::TILE),
    ("hero", shape::HERO),
    ("pill", shape::PILL),
];

const LAYOUT: &[(&str, f32)] = &[
    ("s1", space::S1),
    ("s2", space::S2),
    ("s3", space::S3),
    ("s4", space::S4),
    ("s5", space::S5),
    ("s6", space::S6),
    ("s7", space::S7),
    ("s8", space::S8),
    ("gridGutter", space::GRID_GUTTER),
    ("row", space::ROW),
    ("rowCompact", space::ROW_COMPACT),
    ("control", space::CONTROL),
    ("controlLarge", space::CONTROL_LARGE),
    ("icon", space::ICON),
    ("iconSmall", space::ICON_SMALL),
];

/// The roles a SwiftUI screen sets text in (the Japanese fallback is the system font inside Geist text, D-012).
const ROLES: &[Role] = &[
    typography::DISPLAY,
    typography::PAGE_TITLE,
    typography::SECTION_TITLE,
    typography::TRACK_TITLE,
    typography::BODY,
    typography::SECONDARY_BODY,
    typography::METADATA,
    typography::NUMERIC,
];

const TIMINGS: &[motion::Timing] =
    &[motion::MICRO, motion::HOVER, motion::COMPONENT, motion::PANEL, motion::PAGE, motion::ARTWORK];

fn role_literal(role: &Role) -> String {
    let mono = matches!(role.family, Family::GeistMono);
    format!(
        "PsytifyTextRole(size: {}, line: {}, weight: {}, mono: {mono})",
        number(role.size),
        number(role.line),
        role.weight
    )
}

/// The Swift source of `PsytifyIdentity.swift`.
pub fn swift_identity() -> String {
    let mut out = String::new();
    out.push_str(
        "// Generated from psytify-design (design/src/identity) by `cargo run -p psytify-mobile-gen --bin swift-tokens`.\n\
         // Do not edit: change the Rust tokens and run the generator again.\n\
         import SwiftUI\n\n\
         extension Color {\n    \
         /// An sRGB colour from `0xAARRGGBB`.\n    \
         init(argb: UInt32) {\n        \
         self.init(\n            \
         .sRGB,\n            \
         red: Double((argb >> 16) & 0xFF) / 255,\n            \
         green: Double((argb >> 8) & 0xFF) / 255,\n            \
         blue: Double(argb & 0xFF) / 255,\n            \
         opacity: Double((argb >> 24) & 0xFF) / 255\n        \
         )\n    }\n}\n\n",
    );

    out.push_str("/// The canonical colour tokens (Constitution, section 3).\nenum PsytifyPalette {\n");
    for (name, c) in palette::ALL {
        let _ =
            writeln!(out, "    static let {} = {}", lower_camel(&name.replace('_', "-")), color_literal(c));
    }
    out.push_str("}\n\n");

    out.push_str(
        "/// The fixed dark Psytify scheme (`identity::scheme`): every Material 3 role, named as the Android app names it.\n\
         enum PsytifyScheme {\n",
    );
    for (role, c) in scheme::SCHEME.roles() {
        let _ = writeln!(out, "    static let {} = {}", camel(role), color_literal(c));
    }
    out.push_str("}\n\n");

    out.push_str(
        "/// Corner radii in points (D-013, D-017): `soft` small art in lists, `tile` artwork tiles, `hero` the big\n\
         /// covers, `pill` buttons and the capsule (larger than any half height). `hairline` is in points too.\n\
         enum PsytifyShape {\n",
    );
    for (name, value) in SHAPES {
        let _ = writeln!(out, "    static let {name}: CGFloat = {}", number(*value));
    }
    let _ = writeln!(out, "    static let hairline: CGFloat = {}", number(shape::HAIRLINE));
    out.push_str("}\n\n");

    out.push_str("/// The 4 pt spacing scale, the grid gutter and the control and row sizes (D-013).\nenum PsytifyLayout {\n");
    for (name, value) in LAYOUT {
        let _ = writeln!(out, "    static let {name}: CGFloat = {}", number(*value));
    }
    out.push_str("}\n\n");

    out.push_str(
        "/// One semantic type role: size and line height in points, weight (100...900), Geist Mono or Geist.\n\
         struct PsytifyTextRole {\n    let size: CGFloat\n    let line: CGFloat\n    let weight: Int\n    let mono: Bool\n}\n\n\
         /// The semantic type roles (Constitution, section 4) with their line heights (D-013); colour is the screen's.\n\
         enum PsytifyText {\n",
    );
    for role in ROLES {
        let _ = writeln!(out, "    static let {} = {}", lower_camel(role.name), role_literal(role));
    }
    out.push_str("}\n\n");

    out.push_str("/// The timing tokens (Constitution, section 6): defaults in milliseconds, the entrance rise and the one easing.\nenum PsytifyTiming {\n");
    for timing in TIMINGS {
        let _ =
            writeln!(out, "    static let {}Ms: Double = {}", lower_camel(timing.name), timing.default_ms);
    }
    let _ = writeln!(out, "    static let enterRise: CGFloat = {}", number(motion::ENTER_RISE));
    let _ = writeln!(out, "    static let staggerMs: Double = {}", motion::STAGGER_MS);
    let [a, b, c, d] = motion::FAST_OUT_SLOW_IN;
    let _ = writeln!(
        out,
        "    static let fastOutSlowIn = (x1: {}, y1: {}, x2: {}, y2: {})",
        number(a),
        number(b),
        number(c),
        number(d)
    );
    out.push_str("}\n");
    out
}

/// The asset catalogue colour of the launch screen: the canonical `background`, so the first frame is the app's
/// canvas and not a white flash.
pub fn launch_background_colorset() -> String {
    let [r, g, b, _] = palette::BACKGROUND.bytes();
    format!(
        "{{\n  \"colors\" : [\n    {{\n      \"color\" : {{\n        \"color-space\" : \"srgb\",\n        \"components\" : {{\n          \"alpha\" : \"1.000\",\n          \"blue\" : \"0x{b:02X}\",\n          \"green\" : \"0x{g:02X}\",\n          \"red\" : \"0x{r:02X}\"\n        }}\n      }},\n      \"idiom\" : \"universal\"\n    }}\n  ],\n  \"info\" : {{\n    \"author\" : \"xcode\",\n    \"version\" : 1\n  }}\n}}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_moonlit_radii_and_the_palette_are_there() {
        let swift = swift_identity();
        assert!(swift.contains("    static let soft: CGFloat = 10.0"));
        assert!(swift.contains("    static let tile: CGFloat = 16.0"));
        assert!(swift.contains("    static let hero: CGFloat = 20.0"));
        assert!(swift.contains("    static let pill: CGFloat = 1000.0"));
        assert!(swift.contains("    static let background = Color(argb: 0xFF0B0B0C)"));
        assert!(swift.contains("    static let accentWarm = Color(argb: 0xFFFF8552)"));
        assert!(swift.contains("    static let surfaceElevated = Color(argb: 0xFF252528)"));
    }

    #[test]
    fn the_scheme_is_the_identity_scheme() {
        let swift = swift_identity();
        assert!(swift.contains("    static let primary = Color(argb: 0xFFFF8552)"));
        assert!(swift.contains("    static let surfaceContainerHigh = Color(argb: 0xFF1D1D20)"));
        assert_eq!(swift.matches("Color(argb: 0x").count(), 7 + scheme::SCHEME.roles().len());
    }

    #[test]
    fn the_launch_colour_is_the_background() {
        let json = launch_background_colorset();
        assert!(json.contains("\"red\" : \"0x0B\""));
        assert!(json.contains("\"blue\" : \"0x0C\""));
    }

    #[test]
    fn roles_carry_size_line_weight_and_family() {
        let swift = swift_identity();
        assert!(swift.contains(
            "    static let display = PsytifyTextRole(size: 36.0, line: 42.0, weight: 600, mono: false)"
        ));
        assert!(swift.contains(
            "    static let metadata = PsytifyTextRole(size: 12.0, line: 16.0, weight: 400, mono: false)"
        ));
        assert!(swift.contains("    static let componentMs: Double = 210"));
    }
}
