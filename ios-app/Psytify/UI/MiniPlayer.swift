import SwiftUI

/// The mini player (D-020): a calm card on `surface-container-high` with `tile` corners, no shadow; the progress
/// is a thin line on its bottom edge, inset by the corner radius. The play pill and the light «next» are the only
/// controls; a tap on the card opens the full player.
struct MiniPlayer: View {
    @EnvironmentObject private var store: CoreStore
    let onOpen: () -> Void

    var body: some View {
        if let playback = store.playback, let track = playback.snapshot.track {
            HStack(spacing: PsytifyLayout.s3) {
                Button(action: onOpen) {
                    HStack(spacing: PsytifyLayout.s3) {
                        CoverImage(url: track.coverUrl)
                            .frame(width: 44, height: 44)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(track.title).role(PsytifyText.trackTitle).lineLimit(1)
                            Text(subtitle(playback, track))
                                .role(PsytifyText.secondaryBody, subtitleColor(playback))
                                .lineLimit(1)
                        }
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(track.title), \(track.artist)")
                .accessibilityHint("Apre il lettore")

                PlayPill(state: playback.snapshot.state) { store.send(.toggle) }
                RoundIconButton(symbol: "forward.end", label: "Brano successivo", color: PsytifyPalette.textSecondary) {
                    store.send(.next)
                }
                .disabled(!playback.snapshot.hasNext)
            }
            .padding(.horizontal, PsytifyLayout.s3)
            .padding(.vertical, PsytifyLayout.s2)
            .background(PsytifyScheme.surfaceContainerHigh, in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous))
            .overlay(alignment: .bottom) {
                ProgressLine(playback: playback)
                    .padding(.horizontal, PsytifyShape.tile)
            }
        }
    }

    private func subtitle(_ playback: Playback, _ track: TrackItem) -> String {
        switch playback.snapshot.state {
        case .loading: return "Caricamento…"
        case let .failed(message): return message
        default: return track.artist
        }
    }

    private func subtitleColor(_ playback: Playback) -> Color {
        if case .failed = playback.snapshot.state {
            return PsytifyScheme.error
        }
        return PsytifyPalette.textSecondary
    }
}

/// A 2 pt line: the played part in `text-primary`, the rest in `border`.
private struct ProgressLine: View {
    let playback: Playback

    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.5)) { context in
            let duration = Double(playback.snapshot.track?.durationMs ?? 0)
            let fraction = duration > 0 ? min(1, playback.positionMs(at: context.date) / duration) : 0
            GeometryReader { geometry in
                ZStack(alignment: .leading) {
                    Capsule().fill(PsytifyPalette.border)
                    Capsule()
                        .fill(PsytifyPalette.textPrimary)
                        .frame(width: geometry.size.width * fraction)
                }
            }
            .frame(height: 2)
        }
        .accessibilityHidden(true)
    }
}
