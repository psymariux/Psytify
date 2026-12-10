import AVFoundation
import SwiftUI
import UIKit

@main
struct PsytifyApp: App {
    @StateObject private var store = CoreStore()
    @StateObject private var nav = Navigation()
    @Environment(\.scenePhase) private var scenePhase

    init() {
        // Music keeps playing with the screen locked: the category is `playback` (and `UIBackgroundModes`
        // has `audio`). The session is activated when a track starts (`SystemMedia`).
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default)
        Self.styleSystemBars()
    }

    /// The system's navigation and tab bars keep their native behaviour (large titles, blur, back swipe); only
    /// the type is Geist, and the colours come from the tokens.
    private static func styleSystemBars() {
        let text = UIColor(PsytifyPalette.textPrimary)
        func font(_ name: String, _ size: CGFloat, _ style: UIFont.TextStyle) -> UIFont {
            let base = UIFont(name: name, size: size) ?? UIFont.systemFont(ofSize: size, weight: .semibold)
            return UIFontMetrics(forTextStyle: style).scaledFont(for: base)
        }

        let navigation = UINavigationBarAppearance()
        navigation.configureWithDefaultBackground()
        navigation.titleTextAttributes = [.font: font("Geist-SemiBold", 17, .headline), .foregroundColor: text]
        navigation.largeTitleTextAttributes = [.font: font("Geist-SemiBold", 34, .largeTitle), .foregroundColor: text]
        let edge = UINavigationBarAppearance()
        edge.configureWithTransparentBackground()
        edge.titleTextAttributes = navigation.titleTextAttributes
        edge.largeTitleTextAttributes = navigation.largeTitleTextAttributes
        UINavigationBar.appearance().standardAppearance = navigation
        UINavigationBar.appearance().compactAppearance = navigation
        UINavigationBar.appearance().scrollEdgeAppearance = edge

        let tabs = UITabBarAppearance()
        tabs.configureWithDefaultBackground()
        let label: [NSAttributedString.Key: Any] = [.font: font("Geist-Medium", 10, .caption2)]
        for item in [tabs.stackedLayoutAppearance, tabs.inlineLayoutAppearance, tabs.compactInlineLayoutAppearance] {
            item.normal.titleTextAttributes = label
            item.selected.titleTextAttributes = label
        }
        UITabBar.appearance().standardAppearance = tabs
        UITabBar.appearance().scrollEdgeAppearance = tabs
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
