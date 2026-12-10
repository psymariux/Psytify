import SwiftUI

// Geist and Geist Mono are bundled (design/assets/fonts, D-012) and listed in `UIAppFonts`; their
// PostScript names are the ones below. The roles, sizes and weights are the generated tokens.

extension PsytifyTextRole {
    /// Geist (or Geist Mono) at the role's size and weight; it grows with the system's text size.
    var font: Font {
        let name: String
        if mono {
            name = "GeistMono-Regular"
        } else if weight >= 600 {
            name = "Geist-SemiBold"
        } else if weight >= 500 {
            name = "Geist-Medium"
        } else {
            name = "Geist-Regular"
        }
        return Font.custom(name, size: size, relativeTo: mono ? .caption : .body)
    }
}

extension View {
    /// Sets the text in a semantic role (colour is the screen's).
    func role(_ role: PsytifyTextRole, _ color: Color = PsytifyPalette.textPrimary) -> some View {
        self
            .font(role.font)
            .foregroundStyle(color)
            .lineSpacing(max(0, role.line - role.size * 1.2))
    }
}
