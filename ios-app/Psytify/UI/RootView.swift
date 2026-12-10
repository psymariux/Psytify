import SwiftUI

/// The phone shell: the chosen tab's screen, the mini player above the tab bar and, over all of it, the
/// full-screen player.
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
        .fullScreenCover(isPresented: $playerOpen) {
            PlayerScreen(onClose: { playerOpen = false })
                .environmentObject(store)
                .environmentObject(nav)
        }
    }

    private var shell: some View {
        VStack(spacing: 0) {
            ZStack {
                ForEach(AppTab.allCases) { tab in
                    TabRoot(tab: tab)
                        .opacity(nav.selected == tab ? 1 : 0)
                        .allowsHitTesting(nav.selected == tab)
                        .accessibilityHidden(nav.selected != tab)
                }
            }
            .overlay(alignment: .bottom) {
                VStack(spacing: PsytifyLayout.s2) {
                    NoticeBanner()
                    if let reason = store.failure {
                        CoreProblem(reason: reason)
                    }
                }
                .padding(.horizontal, PsytifyLayout.s4)
                .padding(.bottom, PsytifyLayout.s2)
            }
            if store.playback?.snapshot.track != nil {
                MiniPlayer(onOpen: { playerOpen = true })
                    .padding(.horizontal, PsytifyLayout.s3)
                    .padding(.bottom, PsytifyLayout.s1)
            }
            TabBar()
        }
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
/// are all `PageScreen`; the tab's first screen is its own.
private struct TabRoot: View {
    @EnvironmentObject private var nav: Navigation
    let tab: AppTab

    var body: some View {
        NavigationStack(path: nav.binding(for: tab)) {
            first
                .toolbar(.hidden, for: .navigationBar)
                .navigationDestination(for: Route.self) { route in
                    PageScreen(route: route)
                }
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

/// A page the core built, below the system's back bar.
private struct PageScreen: View {
    let route: Route
    @State private var title = ""

    var body: some View {
        PageList(route: route) { EmptyView() }
            .onTitle { title = $0 }
            .background(PsytifyPalette.background)
            .navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(PsytifyPalette.background, for: .navigationBar)
            .toolbarColorScheme(.dark, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    Text(title).role(PsytifyText.sectionTitle).lineLimit(1)
                }
            }
    }
}

/// The bottom navigation (D-020): no pill indicator; the chosen tab has a small crescent under its label in the
/// accent, and its label in `text-primary`, so the state is not colour alone.
private struct TabBar: View {
    @EnvironmentObject private var nav: Navigation

    var body: some View {
        HStack(spacing: 0) {
            ForEach(AppTab.allCases) { tab in
                let on = nav.selected == tab
                Button {
                    nav.select(tab)
                } label: {
                    VStack(spacing: 2) {
                        Image(systemName: on ? tab.selectedSymbol : tab.symbol)
                            .font(.system(size: 20))
                            .frame(height: 24)
                        Text(tab.title).role(PsytifyText.secondaryBody, on ? PsytifyPalette.textPrimary : PsytifyPalette.textSecondary)
                        Crescent()
                            .fill(PsytifyPalette.accentWarm)
                            .frame(width: 9, height: 9)
                            .opacity(on ? 1 : 0)
                    }
                    .foregroundStyle(on ? PsytifyPalette.textPrimary : PsytifyPalette.textSecondary)
                    .frame(maxWidth: .infinity, minHeight: PsytifyLayout.s7)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(tab.title)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(.top, PsytifyLayout.s1)
        .background(PsytifyPalette.background)
        .overlay(alignment: .top) {
            Rectangle().fill(PsytifyPalette.border.opacity(0.5)).frame(height: PsytifyShape.hairline)
        }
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
            Button("Riprova") { store.retryStart() }
                .buttonStyle(.plain)
                .role(PsytifyText.trackTitle, PsytifyPalette.textPrimary)
        }
        .padding(PsytifyLayout.s4)
        .background(PsytifyScheme.errorContainer, in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous))
    }
}
