import SwiftUI

/// A round icon button with a 44 pt target (D-013).
struct RoundIconButton: View {
    let symbol: String
    let label: String
    var color: Color = PsytifyPalette.textPrimary
    var fill: Color?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: PsytifyLayout.icon + 4, weight: .regular))
                .foregroundStyle(color)
                .frame(width: PsytifyLayout.controlLarge, height: PsytifyLayout.controlLarge)
                .background(fill ?? Color.clear, in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}

/// The play pill (D-020): a filled pill wider than tall, the only filled control of the transport, in a surface
/// one step above its ground. Never white, never lit.
struct PlayPill: View {
    let state: PlayerState
    var width: CGFloat = 56
    var height: CGFloat = 40
    var ground: Color = PsytifyScheme.surfaceBright
    let action: () -> Void

    private var symbol: String {
        switch state {
        case .playing: return "pause.fill"
        default: return "play.fill"
        }
    }

    private var label: String {
        switch state {
        case .playing: return "Metti in pausa"
        default: return "Riproduci"
        }
    }

    var body: some View {
        Button(action: action) {
            ZStack {
                Capsule().fill(ground)
                if case .loading = state {
                    ProgressView().tint(PsytifyPalette.textPrimary)
                } else {
                    Image(systemName: symbol)
                        .font(.system(size: 18, weight: .regular))
                        .foregroundStyle(PsytifyPalette.textPrimary)
                }
            }
            .frame(width: width, height: height)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}

/// A text button: a filled pill (`primary`, the surface step above the ground) or an outlined one.
struct PillButton: View {
    let title: String
    var symbol: String?
    var primary = true
    var enabled = true
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: PsytifyLayout.s2) {
                if let symbol {
                    Image(systemName: symbol).font(.system(size: 14))
                }
                Text(title).role(PsytifyText.trackTitle, PsytifyPalette.textPrimary)
            }
            .foregroundStyle(PsytifyPalette.textPrimary)
            .padding(.horizontal, PsytifyLayout.s5)
            .frame(minHeight: PsytifyLayout.controlLarge)
            .background {
                if primary {
                    Capsule().fill(PsytifyScheme.surfaceBright)
                } else {
                    Capsule().strokeBorder(PsytifyPalette.border, lineWidth: PsytifyShape.hairline)
                }
            }
            .contentShape(Capsule())
            .opacity(enabled ? 1 : 0.4)
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
    }
}

/// A short crescent: what marks the open tab (D-020: it marks a place, not the playing track).
struct Crescent: Shape {
    func path(in rect: CGRect) -> Path {
        let moon = Path(ellipseIn: rect)
        let bite = Path(ellipseIn: rect.offsetBy(dx: rect.width * 0.3, dy: -rect.height * 0.25))
        return moon.subtracting(bite)
    }
}

/// «1:05» or «1:02:03».
func clock(_ milliseconds: Double) -> String {
    let total = Int(max(0, milliseconds) / 1000)
    let hours = total / 3600
    let minutes = (total % 3600) / 60
    let seconds = total % 60
    if hours > 0 {
        return String(format: "%d:%02d:%02d", hours, minutes, seconds)
    }
    return String(format: "%d:%02d", minutes, seconds)
}
