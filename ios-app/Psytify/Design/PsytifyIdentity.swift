// Generated from psytify-design (design/src/identity) by `cargo run -p psytify-mobile-gen --bin swift-tokens`.
// Do not edit: change the Rust tokens and run the generator again.
import SwiftUI

extension Color {
    /// An sRGB colour from `0xAARRGGBB`.
    init(argb: UInt32) {
        self.init(
            .sRGB,
            red: Double((argb >> 16) & 0xFF) / 255,
            green: Double((argb >> 8) & 0xFF) / 255,
            blue: Double(argb & 0xFF) / 255,
            opacity: Double((argb >> 24) & 0xFF) / 255
        )
    }
}

/// The canonical colour tokens (Constitution, section 3).
enum PsytifyPalette {
    static let background = Color(argb: 0xFF0B0B0C)
    static let surface = Color(argb: 0xFF151517)
    static let surfaceElevated = Color(argb: 0xFF252528)
    static let textPrimary = Color(argb: 0xFFEAE9E6)
    static let textSecondary = Color(argb: 0xFF929296)
    static let border = Color(argb: 0xFF343438)
    static let accentWarm = Color(argb: 0xFFFF8552)
}

/// The fixed dark Psytify scheme (`identity::scheme`): every Material 3 role, named as the Android app names it.
enum PsytifyScheme {
    static let primary = Color(argb: 0xFFFF8552)
    static let onPrimary = Color(argb: 0xFF0B0B0C)
    static let primaryContainer = Color(argb: 0xFF4A281B)
    static let onPrimaryContainer = Color(argb: 0xFFEAE9E6)
    static let inversePrimary = Color(argb: 0xFFA33F16)
    static let secondary = Color(argb: 0xFF929296)
    static let onSecondary = Color(argb: 0xFF0B0B0C)
    static let secondaryContainer = Color(argb: 0xFF252528)
    static let onSecondaryContainer = Color(argb: 0xFFEAE9E6)
    static let tertiary = Color(argb: 0xFFBEBEBE)
    static let onTertiary = Color(argb: 0xFF0B0B0C)
    static let tertiaryContainer = Color(argb: 0xFF343438)
    static let onTertiaryContainer = Color(argb: 0xFFEAE9E6)
    static let background = Color(argb: 0xFF0B0B0C)
    static let onBackground = Color(argb: 0xFFEAE9E6)
    static let surface = Color(argb: 0xFF151517)
    static let onSurface = Color(argb: 0xFFEAE9E6)
    static let surfaceVariant = Color(argb: 0xFF252528)
    static let onSurfaceVariant = Color(argb: 0xFF929296)
    static let surfaceTint = Color(argb: 0xFFFF8552)
    static let inverseSurface = Color(argb: 0xFFEAE9E6)
    static let inverseOnSurface = Color(argb: 0xFF0B0B0C)
    static let error = Color(argb: 0xFFF2789A)
    static let onError = Color(argb: 0xFF0B0B0C)
    static let errorContainer = Color(argb: 0xFF4C1B2A)
    static let onErrorContainer = Color(argb: 0xFFFFCEDA)
    static let outline = Color(argb: 0xFF929296)
    static let outlineVariant = Color(argb: 0xFF343438)
    static let scrim = Color(argb: 0xFF000000)
    static let surfaceBright = Color(argb: 0xFF343438)
    static let surfaceDim = Color(argb: 0xFF0B0B0C)
    static let surfaceContainer = Color(argb: 0xFF151517)
    static let surfaceContainerHigh = Color(argb: 0xFF1D1D20)
    static let surfaceContainerHighest = Color(argb: 0xFF252528)
    static let surfaceContainerLow = Color(argb: 0xFF101012)
    static let surfaceContainerLowest = Color(argb: 0xFF070708)
    static let primaryFixed = Color(argb: 0xFFFFD3C2)
    static let primaryFixedDim = Color(argb: 0xFFFF8552)
    static let onPrimaryFixed = Color(argb: 0xFF0B0B0C)
    static let onPrimaryFixedVariant = Color(argb: 0xFF5C2612)
    static let secondaryFixed = Color(argb: 0xFFBEBEBE)
    static let secondaryFixedDim = Color(argb: 0xFF929296)
    static let onSecondaryFixed = Color(argb: 0xFF0B0B0C)
    static let onSecondaryFixedVariant = Color(argb: 0xFF252528)
    static let tertiaryFixed = Color(argb: 0xFFEAE9E6)
    static let tertiaryFixedDim = Color(argb: 0xFFBEBEBE)
    static let onTertiaryFixed = Color(argb: 0xFF0B0B0C)
    static let onTertiaryFixedVariant = Color(argb: 0xFF343438)
}

/// Corner radii in points (D-013, D-017): `soft` small art in lists, `tile` artwork tiles, `hero` the big
/// covers, `pill` buttons and the capsule (larger than any half height). `hairline` is in points too.
enum PsytifyShape {
    static let none: CGFloat = 0.0
    static let xs: CGFloat = 2.0
    static let s: CGFloat = 4.0
    static let m: CGFloat = 8.0
    static let soft: CGFloat = 10.0
    static let tile: CGFloat = 16.0
    static let hero: CGFloat = 20.0
    static let pill: CGFloat = 1000.0
    static let hairline: CGFloat = 1.0
}

/// The 4 pt spacing scale, the grid gutter and the control and row sizes (D-013).
enum PsytifyLayout {
    static let s1: CGFloat = 4.0
    static let s2: CGFloat = 8.0
    static let s3: CGFloat = 12.0
    static let s4: CGFloat = 16.0
    static let s5: CGFloat = 24.0
    static let s6: CGFloat = 32.0
    static let s7: CGFloat = 48.0
    static let s8: CGFloat = 64.0
    static let gridGutter: CGFloat = 24.0
    static let row: CGFloat = 52.0
    static let rowCompact: CGFloat = 44.0
    static let control: CGFloat = 36.0
    static let controlLarge: CGFloat = 44.0
    static let icon: CGFloat = 18.0
    static let iconSmall: CGFloat = 16.0
}

/// One semantic type role: size and line height in points, weight (100...900), Geist Mono or Geist.
struct PsytifyTextRole {
    let size: CGFloat
    let line: CGFloat
    let weight: Int
    let mono: Bool
}

/// The semantic type roles (Constitution, section 4) with their line heights (D-013); colour is the screen's.
enum PsytifyText {
    static let display = PsytifyTextRole(size: 36.0, line: 42.0, weight: 600, mono: false)
    static let pageTitle = PsytifyTextRole(size: 26.0, line: 32.0, weight: 600, mono: false)
    static let sectionTitle = PsytifyTextRole(size: 18.0, line: 24.0, weight: 600, mono: false)
    static let trackTitle = PsytifyTextRole(size: 14.0, line: 20.0, weight: 500, mono: false)
    static let body = PsytifyTextRole(size: 14.0, line: 20.0, weight: 400, mono: false)
    static let secondaryBody = PsytifyTextRole(size: 13.0, line: 18.0, weight: 400, mono: false)
    static let metadata = PsytifyTextRole(size: 12.0, line: 16.0, weight: 400, mono: false)
    static let numeric = PsytifyTextRole(size: 12.0, line: 16.0, weight: 400, mono: true)
}

/// The timing tokens (Constitution, section 6): defaults in milliseconds, the entrance rise and the one easing.
enum PsytifyTiming {
    static let microMs: Double = 120
    static let hoverMs: Double = 160
    static let componentMs: Double = 210
    static let panelMs: Double = 280
    static let pageMs: Double = 330
    static let artworkMs: Double = 420
    static let enterRise: CGFloat = 6.0
    static let staggerMs: Double = 40
    static let fastOutSlowIn = (x1: 0.4, y1: 0.0, x2: 0.2, y2: 1.0)
}
