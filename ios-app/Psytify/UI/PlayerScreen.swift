import SwiftUI

/// The full-screen player after D-023: the cover large at `hero` corners on the black stage, the title, the
/// artist, a thin straight seek line with the mono times at both ends, then one row: heart, shuffle, light
/// previous, the play pill (D-020), light next, repeat. No glow, no shadow (D-019). Lyrics, the clip, the queue
/// and the long-press menus are not in this first version.
struct PlayerScreen: View {
    @EnvironmentObject private var store: CoreStore
    let onClose: () -> Void

    var body: some View {
        ZStack {
            PsytifyPalette.background.ignoresSafeArea()
            if let playback = store.playback, let track = playback.snapshot.track {
                VStack(spacing: 0) {
                    topBar
                    Spacer(minLength: PsytifyLayout.s4)
                    CoverImage(url: track.coverUrl, side: 640, radius: PsytifyShape.hero)
                        .frame(maxWidth: 340)
                        .padding(.horizontal, PsytifyLayout.s6)
                    Spacer(minLength: PsytifyLayout.s4)
                    foot(playback, track)
                }
                .padding(.bottom, PsytifyLayout.s4)
            } else {
                VStack {
                    topBar
                    Spacer()
                    Text("Niente in riproduzione.").role(PsytifyText.body, PsytifyPalette.textSecondary)
                    Spacer()
                }
            }
        }
        .onChange(of: store.playback?.snapshot.track == nil) { _, empty in
            if empty { onClose() }
        }
    }

    private var topBar: some View {
        HStack {
            RoundIconButton(symbol: "chevron.down", label: "Chiudi il lettore", action: onClose)
            Spacer()
            Text("IN RIPRODUZIONE").role(PsytifyText.metadata, PsytifyPalette.textSecondary)
            Spacer()
            Color.clear.frame(width: PsytifyLayout.controlLarge, height: PsytifyLayout.controlLarge)
        }
        .padding(.horizontal, PsytifyLayout.s3)
        .padding(.top, PsytifyLayout.s2)
    }

    private func foot(_ playback: Playback, _ track: TrackItem) -> some View {
        let snapshot = playback.snapshot
        return VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            VStack(alignment: .leading, spacing: 2) {
                Text(track.title).role(PsytifyText.sectionTitle).lineLimit(2)
                Text(track.artist).role(PsytifyText.body, PsytifyPalette.textSecondary).lineLimit(1)
                statusLine(snapshot.state)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)

            TimelineView(.periodic(from: .now, by: 0.25)) { context in
                let position = playback.positionMs(at: context.date)
                let duration = Double(track.durationMs)
                VStack(spacing: 0) {
                    SeekLine(position: position, duration: duration) { milliseconds in
                        store.send(.seekTo(positionMs: UInt64(max(0, milliseconds))))
                    }
                    HStack {
                        Text(clock(position)).role(PsytifyText.numeric, PsytifyPalette.textSecondary)
                        Spacer()
                        Text(clock(duration)).role(PsytifyText.numeric, PsytifyPalette.textSecondary)
                    }
                    .accessibilityHidden(true)
                }
            }

            transport(snapshot)
        }
        .padding(.horizontal, PsytifyLayout.s5)
    }

    @ViewBuilder
    private func statusLine(_ state: PlayerState) -> some View {
        switch state {
        case .loading:
            Text("Caricamento…").role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
        case let .failed(message):
            Text(message).role(PsytifyText.secondaryBody, PsytifyScheme.error).lineLimit(3)
        default:
            EmptyView()
        }
    }

    private func transport(_ snapshot: PlaybackSnapshot) -> some View {
        HStack(spacing: 0) {
            RoundIconButton(
                symbol: snapshot.liked ? "heart.fill" : "heart",
                label: snapshot.liked ? "Togli dai brani che ti piacciono" : "Aggiungi ai brani che ti piacciono"
            ) {
                store.core?.toggleLike()
            }
            .frame(maxWidth: .infinity)
            RoundIconButton(
                symbol: "shuffle",
                label: snapshot.shuffle ? "Casuale attivo" : "Casuale",
                color: snapshot.shuffle ? PsytifyPalette.accentWarm : PsytifyPalette.textSecondary
            ) {
                store.send(.toggleShuffle)
            }
            .frame(maxWidth: .infinity)
            RoundIconButton(symbol: "backward.end", label: "Brano precedente", color: PsytifyPalette.textSecondary) {
                store.send(.previous)
            }
            .frame(maxWidth: .infinity)
            PlayPill(state: snapshot.state, width: 76, height: 52, ground: PsytifyPalette.surfaceElevated) {
                store.send(.toggle)
            }
            .frame(maxWidth: .infinity)
            RoundIconButton(symbol: "forward.end", label: "Brano successivo", color: PsytifyPalette.textSecondary) {
                store.send(.next)
            }
            .disabled(!snapshot.hasNext)
            .frame(maxWidth: .infinity)
            RoundIconButton(
                symbol: snapshot.repeat == .one ? "repeat.1" : "repeat",
                label: repeatLabel(snapshot.repeat),
                color: snapshot.repeat == .off ? PsytifyPalette.textSecondary : PsytifyPalette.accentWarm
            ) {
                store.send(.cycleRepeat)
            }
            .frame(maxWidth: .infinity)
        }
    }

    private func repeatLabel(_ mode: RepeatMode) -> String {
        switch mode {
        case .off: return "Ripeti"
        case .all: return "Ripeti tutto"
        case .one: return "Ripeti questo brano"
        }
    }
}

/// A thin straight seek line with a round thumb. Dragging shows where the seek will land; letting go sends it.
private struct SeekLine: View {
    let position: Double
    let duration: Double
    let onSeek: (Double) -> Void
    @State private var dragged: Double?

    var body: some View {
        GeometryReader { geometry in
            let width = geometry.size.width
            let shown = dragged ?? position
            let fraction = duration > 0 ? min(max(shown / duration, 0), 1) : 0
            ZStack(alignment: .leading) {
                Capsule().fill(PsytifyPalette.border).frame(height: 3)
                Capsule().fill(PsytifyPalette.textPrimary).frame(width: width * fraction, height: 3)
                Circle()
                    .fill(PsytifyPalette.textPrimary)
                    .frame(width: 12, height: 12)
                    .offset(x: width * fraction - 6)
            }
            .frame(maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { value in
                        let ratio = min(max(value.location.x / max(width, 1), 0), 1)
                        dragged = Double(ratio) * duration
                    }
                    .onEnded { value in
                        let ratio = min(max(value.location.x / max(width, 1), 0), 1)
                        dragged = nil
                        if duration > 0 {
                            onSeek(Double(ratio) * duration)
                        }
                    }
            )
        }
        .frame(height: 32)
        .accessibilityElement()
        .accessibilityLabel("Posizione")
        .accessibilityValue("\(clock(position)) di \(clock(duration))")
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: onSeek(min(position + 10_000, duration))
            case .decrement: onSeek(max(position - 10_000, 0))
            @unknown default: break
            }
        }
    }
}
