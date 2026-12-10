import SwiftUI
import UIKit

/// A round icon button with a 44 pt target (D-013).
struct RoundIconButton: View {
    let symbol: String
    let label: String
    var color: Color = PsytifyPalette.textPrimary
    var fill: Color?
    let action: () -> Void
    @State private var taps = 0

    var body: some View {
        Button {
            taps += 1
            action()
        } label: {
            Image(systemName: symbol)
                .font(.system(size: PsytifyLayout.icon + 4, weight: .regular))
                .foregroundStyle(color)
                .frame(width: PsytifyLayout.controlLarge, height: PsytifyLayout.controlLarge)
                .background(fill ?? Color.clear, in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.selection, trigger: taps)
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
    @State private var taps = 0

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
        Button {
            taps += 1
            action()
        } label: {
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
        .sensoryFeedback(.impact(weight: .light), trigger: taps)
        .accessibilityLabel(label)
    }
}

/// A text button on the system's button styles: a prominent capsule (`primary`, the surface step above the
/// ground) or a bordered one. Both are the native `Button`, so they get the system's press state, Dynamic Type
/// and the focus ring of an external keyboard.
struct PillButton: View {
    let title: String
    var symbol: String?
    var primary = true
    var enabled = true
    let action: () -> Void

    var body: some View {
        if primary {
            button
                .buttonStyle(.borderedProminent)
                .tint(PsytifyScheme.surfaceBright)
                .buttonBorderShape(.capsule)
                .controlSize(.large)
        } else {
            button
                .buttonStyle(.bordered)
                .tint(PsytifyPalette.textSecondary)
                .buttonBorderShape(.capsule)
                .controlSize(.large)
        }
    }

    private var button: some View {
        Button(action: action) {
            HStack(spacing: PsytifyLayout.s2) {
                if let symbol {
                    Image(systemName: symbol).font(.system(size: 14))
                }
                Text(title).role(PsytifyText.trackTitle, PsytifyPalette.textPrimary)
            }
            .foregroundStyle(PsytifyPalette.textPrimary)
        }
        .disabled(!enabled)
    }
}

/// The system share sheet (`UIActivityViewController`) for a piece of text.
struct ActivitySheet: UIViewControllerRepresentable {
    let text: String

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [text], applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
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
