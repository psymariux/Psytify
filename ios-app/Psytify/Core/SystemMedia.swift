import AVFoundation
import MediaPlayer

/// The lock screen and the headphones: what plays is shown to the system, and its buttons go back to the core
/// (`PsytifyCore.media`). The core does not do this on iOS by itself (its system media link is Android's).
@MainActor
final class SystemMedia {
    private weak var store: CoreStore?
    private var wired = false

    init(store: CoreStore) {
        self.store = store
    }

    func update(_ playback: Playback?) {
        wire()
        let center = MPNowPlayingInfoCenter.default()
        guard let playback, let track = playback.snapshot.track else {
            center.nowPlayingInfo = nil
            return
        }
        if playback.snapshot.running {
            try? AVAudioSession.sharedInstance().setActive(true)
        }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: track.title,
            MPMediaItemPropertyArtist: track.artist,
            MPMediaItemPropertyPlaybackDuration: Double(track.durationMs) / 1000,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(playback.snapshot.positionMs) / 1000,
            MPNowPlayingInfoPropertyPlaybackRate: playback.snapshot.running ? 1.0 : 0.0,
        ]
        if let album = track.album {
            info[MPMediaItemPropertyAlbumTitle] = album
        }
        center.nowPlayingInfo = info
    }

    private func send(_ command: MediaCommand) {
        store?.core?.media(command: command)
    }

    private func wire() {
        guard !wired else { return }
        wired = true
        let center = MPRemoteCommandCenter.shared()
        _ = center.playCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.send(.play) }
            return .success
        }
        _ = center.pauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.send(.pause) }
            return .success
        }
        _ = center.togglePlayPauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.send(.toggle) }
            return .success
        }
        _ = center.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.send(.next) }
            return .success
        }
        _ = center.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.send(.previous) }
            return .success
        }
        _ = center.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let milliseconds = UInt64(max(0, event.positionTime) * 1000)
            Task { @MainActor in self?.send(.seekTo(positionMs: milliseconds)) }
            return .success
        }
    }
}
