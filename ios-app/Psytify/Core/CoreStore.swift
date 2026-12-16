import UIKit
import Foundation
import SwiftUI

/// A playback snapshot and when it arrived. The core does not publish the position while a track runs:
/// it is the published one plus the time since arrival (the rule of the core's `Clock::at`).
struct Playback: Equatable {
    let snapshot: PlaybackSnapshot
    let receivedAt: Date

    func positionMs(at now: Date = Date()) -> Double {
        var position = Double(snapshot.positionMs)
        if snapshot.running {
            position += now.timeIntervalSince(receivedAt) * 1000
        }
        let duration = Double(snapshot.track?.durationMs ?? 0)
        if duration > 0 {
            position = min(position, duration)
        }
        return max(position, 0)
    }
}

/// A short message for the person, as the core worded it.
struct Notice: Identifiable, Equatable {
    let id = UUID()
    let text: String
    let error: Bool
}

/// A downloaded `.ipa` package ready to be handed to AltStore / SideStore via the share sheet.
struct ShareableUpdate: Identifiable, Equatable {
    let id = UUID()
    let url: URL
}

/// The process's one core, and its domains as published values. The core's callbacks come from the
/// bridge's thread: they are handed to the main actor here.
@MainActor
final class CoreStore: ObservableObject {
    @Published private(set) var core: PsytifyCore?
    @Published private(set) var startError: String?
    @Published private(set) var playback: Playback?
    @Published private(set) var home: HomeSnapshot?
    @Published private(set) var account: AccountSnapshot?
    @Published private(set) var failure: String?
    @Published private(set) var notice: Notice?
    @Published private(set) var update: UpdateLine?
    @Published private(set) var offeredUpdateTag: String?
    @Published var installableUpdate: ShareableUpdate?
    /// The text of the search field; kept here so a past search tapped on a page can fill it.
    @Published var query = ""

    private var bridge: CoreBridge?
    private var systemMedia: SystemMedia?
    private var visible = true
    private var noticeTask: Task<Void, Never>?

    /// Starts the core once, off the main thread.
    func start() {
        guard core == nil, bridge == nil else { return }
        let bridge = CoreBridge(store: self)
        self.bridge = bridge
        self.systemMedia = SystemMedia(store: self)
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Psytify", isDirectory: true)
        try? FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let path = support.path
        Task.detached(priority: .userInitiated) {
            do {
                let core = try PsytifyCore.start(dataDir: path, downloadsDir: nil, listener: bridge)
                await self.started(core)
            } catch {
                await self.failedToStart(String(describing: error))
            }
        }
    }

    private func started(_ core: PsytifyCore) {
        self.core = core
        core.setVisible(visible: visible)
        core.home(action: .ensure)
    }

    private func failedToStart(_ reason: String) {
        startError = reason
    }

    func setVisible(_ visible: Bool) {
        self.visible = visible
        core?.setVisible(visible: visible)
        if visible {
            core?.home(action: .ensure)
        }
    }

    func send(_ action: PlaybackAction) {
        core?.playback(action: action)
    }

    func retryStart() {
        core?.retryStart()
    }

    func downloadUpdate() {
        offeredUpdateTag = nil
        core?.settings(action: .downloadUpdate)
    }

    func dismissUpdate() {
        offeredUpdateTag = nil
        core?.settings(action: .dismissUpdate)
    }

    func installPendingUpdate() {
        guard let path = core?.updatePackage() else { return }
        installableUpdate = ShareableUpdate(url: URL(fileURLWithPath: path))
    }

    /// Shows `text` for a few seconds.
    func say(_ text: String, error: Bool = false) {
        let notice = Notice(text: text, error: error)
        self.notice = notice
        noticeTask?.cancel()
        noticeTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 3_500_000_000)
            guard !Task.isCancelled else { return }
            if self?.notice == notice {
                self?.notice = nil
            }
        }
    }

    // The bridge's callbacks, on the main actor.

    fileprivate func receive(playback snapshot: PlaybackSnapshot, at date: Date) {
        let value = Playback(snapshot: snapshot, receivedAt: date)
        playback = value
        systemMedia?.update(value)
    }

    fileprivate func receive(home snapshot: HomeSnapshot) {
        home = snapshot
    }

    fileprivate func receive(account snapshot: AccountSnapshot) {
        account = snapshot
    }

    fileprivate func receive(failure reason: String?) {
        failure = reason
    }

    fileprivate func receive(open route: Route) {
        // Pages the core asks to open (a catalogue artist now on the server).
        NotificationCenter.default.post(name: .psytifyOpenRoute, object: route)
    }

    fileprivate func receive(settings snapshot: SettingsSnapshot) {
        update = snapshot.update
        if case .check = snapshot.update.control {
            offeredUpdateTag = nil
        }
    }

    fileprivate func receive(updateOffered tag: String) {
        offeredUpdateTag = tag
    }

    fileprivate func receive(installUpdate path: String) {
        installableUpdate = ShareableUpdate(url: URL(fileURLWithPath: path))
    }
}

extension Notification.Name {
    /// The core asked the app to open a page; the object is the `Route`.
    static let psytifyOpenRoute = Notification.Name("dev.psytify.openRoute")
}

/// Receives the core's changes, on a thread of the bridge, and hands them to the main actor. The domains the
/// first version of the iOS app has no screen for (downloads, settings, lyrics, clip, DJ, Wrapped, updates) are ignored.
final class CoreBridge: CoreListener, @unchecked Sendable {
    private weak var store: CoreStore?

    init(store: CoreStore) {
        self.store = store
    }

    func playbackChanged(playback: PlaybackSnapshot) {
        let date = Date()
        Task { @MainActor [weak self] in self?.store?.receive(playback: playback, at: date) }
    }

    func homeChanged(home: HomeSnapshot) {
        Task { @MainActor [weak self] in self?.store?.receive(home: home) }
    }

    func nowPlaying(now: NowPlaying?) {}

    func notice(text: String, error: Bool) {
        Task { @MainActor [weak self] in self?.store?.say(text, error: error) }
    }

    func `open`(route: Route) {
        Task { @MainActor [weak self] in self?.store?.receive(open: route) }
    }

    func coreFailed(reason: String?) {
        Task { @MainActor [weak self] in self?.store?.receive(failure: reason) }
    }

    func accountChanged(account: AccountSnapshot) {
        Task { @MainActor [weak self] in self?.store?.receive(account: account) }
    }

    func openBrowser(url: String) -> Bool {
        guard let address = URL(string: url) else { return false }
        DispatchQueue.main.async {
            UIApplication.shared.open(address)
        }
        return true
    }

    func showDialog(dialog: DialogView) {}

    func downloadsChanged(downloads: DownloadsSnapshot) {}

    func marksChanged(marks: SocialMarks) {}

    func settingsChanged(settings: SettingsSnapshot) {
        Task { @MainActor [weak self] in self?.store?.receive(settings: settings) }
    }

    func lyricsChanged(lyrics: LyricsSnapshot) {}

    func videoChanged(video: VideoSnapshot) {}

    func djChanged(dj: DjSnapshot) {}

    func wrappedChanged(wrapped: WrappedSnapshot) {}

    func connectChanged(connect: ConnectSnapshot) {}

    func installUpdate(path: String) {
        Task { @MainActor [weak self] in self?.store?.receive(installUpdate: path) }
    }

    func updateOffered(tag: String) {
        Task { @MainActor [weak self] in self?.store?.receive(updateOffered: tag) }
    }
}
