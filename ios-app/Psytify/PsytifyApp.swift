import AVFoundation
import SwiftUI

@main
struct PsytifyApp: App {
    @StateObject private var store = CoreStore()
    @StateObject private var nav = Navigation()
    @Environment(\.scenePhase) private var scenePhase

    init() {
        // Music keeps playing with the screen locked: the category is `playback` (and `UIBackgroundModes`
        // has `audio`). The session is activated when a track starts (`SystemMedia`).
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default)
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(store)
                .environmentObject(nav)
                .preferredColorScheme(.dark)
                .tint(PsytifyPalette.accentWarm)
                .task { store.start() }
                .onChange(of: scenePhase) { _, phase in
                    store.setVisible(phase == .active)
                }
        }
    }
}
