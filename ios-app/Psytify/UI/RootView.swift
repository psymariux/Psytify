import SwiftUI

/// The phone shell: the system tab bar over one navigation stack per tab, the mini player above the bar and,
/// over all of it, the full player as a sheet.
struct RootView: View {
    @EnvironmentObject private var store: CoreStore
    @EnvironmentObject private var nav: Navigation
    @State private var playerOpen = false

    var body: some View {
        ZStack {
            PsytifyPalette.background.ignoresSafeArea()
            if store.core == nil {
                StartView()
            } else {
                shell
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .psytifyOpenRoute)) { note in
            if let route = note.object as? Route {
                nav.open(route)
            }
        }
        .sheet(isPresented: $playerOpen) {
            PlayerScreen(onClose: { playerOpen = false })
                .environmentObject(store)
                .environmentObject(nav)
                .presentationDragIndicator(.visible)
                .presentationBackground(PsytifyPalette.background)
        }
        .sheet(item: $nav.shareItem) { item in
            ActivitySheet(text: item.text)
                .presentationDetents([.medium, .large])
                .presentationDragIndicator(.visible)
        }
    }

    private var shell: some View {
        TabView(selection: Binding(get: { nav.selected }, set: { nav.select($0) })) {
            ForEach(AppTab.allCases) { tab in
                TabRoot(tab: tab, openPlayer: { playerOpen = true })
                    .tabItem { Label(tab.title, systemImage: tab.symbol) }
                    .tag(tab)
            }
        }
        .sensoryFeedback(.selection, trigger: nav.selected)
    }
}

/// The first seconds, or why the core did not start.
private struct StartView: View {
    @EnvironmentObject private var store: CoreStore

    var body: some View {
        VStack(spacing: PsytifyLayout.s4) {
            if let reason = store.startError {
                Text("Il core non è partito.").role(PsytifyText.sectionTitle)
                Text(reason)
                    .role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
                    .multilineTextAlignment(.center)
                    .lineLimit(6)
            } else {
                ProgressView().tint(PsytifyPalette.textSecondary)
                Text("Avvio di Psytify…").role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
            }
        }
        .padding(PsytifyLayout.s5)
    }
}

/// One tab: its own stack of pages. The pages the core can show (album, artist, playlist, liked, downloads…)
/// are all `PageScreen`; the tab's first screen is its own. The mini player and the core's messages sit in a
/// bottom inset, so they stay above the tab bar and the lists scroll clear of them.
private struct TabRoot: View {
    @EnvironmentObject private var nav: Navigation
    let tab: AppTab
    let openPlayer: () -> Void

    var body: some View {
        NavigationStack(path: nav.binding(for: tab)) {
            first
                .navigationDestination(for: Route.self) { route in
                    PageScreen(route: route)
                }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            BottomStack(openPlayer: openPlayer)
        }
    }

    @ViewBuilder
    private var first: some View {
        switch tab {
        case .home: HomeScreen()
        case .search: SearchScreen()
        case .library: LibraryScreen()
        case .profile: ProfileScreen()
        }
    }
}

/// A page the core built, below the system's back bar (a swipe from the edge goes back).
private struct PageScreen: View {
    let route: Route
    @State private var title = ""

    var body: some View {
        PageList(route: route)
            .onTitle { title = $0 }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
    }
}

/// What sits above the tab bar: the core's messages and the mini player.
private struct BottomStack: View {
    @EnvironmentObject private var store: CoreStore
    let openPlayer: () -> Void

    var body: some View {
        VStack(spacing: PsytifyLayout.s2) {
            NoticeBanner()
            if let reason = store.failure {
                CoreProblem(reason: reason)
            }
            if store.playback?.snapshot.track != nil {
                MiniPlayer(onOpen: openPlayer)
            }
        }
        .padding(.horizontal, PsytifyLayout.s3)
        .padding(.bottom, PsytifyLayout.s1)
    }
}

/// The core's brief messages above the bar.
private struct NoticeBanner: View {
    @EnvironmentObject private var store: CoreStore

    var body: some View {
        if let notice = store.notice {
            Text(notice.text)
                .role(PsytifyText.secondaryBody, notice.error ? PsytifyScheme.onErrorContainer : PsytifyPalette.textPrimary)
                .padding(.horizontal, PsytifyLayout.s4)
                .padding(.vertical, PsytifyLayout.s3)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    notice.error ? PsytifyScheme.errorContainer : PsytifyScheme.surfaceContainerHigh,
                    in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous)
                )
                .accessibilityAddTraits(.updatesFrequently)
        }
    }
}

/// The core stopped and did not start again: «Riprova».
private struct CoreProblem: View {
    @EnvironmentObject private var store: CoreStore
    let reason: String

    var body: some View {
        HStack(spacing: PsytifyLayout.s3) {
            Text(reason)
                .role(PsytifyText.secondaryBody, PsytifyScheme.onErrorContainer)
                .lineLimit(3)
            Spacer(minLength: 0)
            Button {
                store.retryStart()
            } label: {
                Text("Riprova").role(PsytifyText.trackTitle, PsytifyPalette.textPrimary)
            }
            .buttonStyle(.bordered)
            .buttonBorderShape(.capsule)
            .tint(PsytifyScheme.onErrorContainer)
        }
        .padding(PsytifyLayout.s4)
        .background(PsytifyScheme.errorContainer, in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous))
    }
}
