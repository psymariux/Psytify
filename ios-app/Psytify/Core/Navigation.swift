import UIKit
import SwiftUI

enum AppTab: String, CaseIterable, Identifiable {
    case home, search, library, profile

    var id: String { rawValue }

    var title: String {
        switch self {
        case .home: return "Home"
        case .search: return "Cerca"
        case .library: return "Libreria"
        case .profile: return "Profilo"
        }
    }

    var symbol: String {
        switch self {
        case .home: return "house"
        case .search: return "magnifyingglass"
        case .library: return "books.vertical"
        case .profile: return "person"
        }
    }
}

/// The open tab and each tab's stack of pages. A tap the core answers with a page to open ends up here.
@MainActor
final class Navigation: ObservableObject {
    @Published var selected: AppTab = .home
    @Published var paths: [AppTab: [Route]] = [:]
    /// Text the core asked to share: the system share sheet shows it.
    @Published var shareItem: ShareItem?

    func binding(for tab: AppTab) -> Binding<[Route]> {
        Binding(
            get: { self.paths[tab] ?? [] },
            set: { self.paths[tab] = $0 }
        )
    }

    func open(_ route: Route) {
        paths[selected, default: []].append(route)
    }

    /// Selecting the tab that is open goes back to its first screen.
    func select(_ tab: AppTab) {
        if tab == selected {
            paths[tab] = []
        } else {
            selected = tab
        }
    }

    /// What a tap on a page or a tile asked for, as the core decided it.
    func perform(_ tap: Tap, store: CoreStore) {
        switch tap {
        case .nothing:
            break
        case let .open(route):
            open(route)
        case let .search(query):
            selected = .search
            store.query = query
            store.core?.searchInput(text: query)
        case let .copy(text):
            UIPasteboard.general.string = text
            store.say("Copiato")
        case let .share(text):
            shareItem = ShareItem(text: text)
        case .dialog:
            store.say("Presto disponibile")
        case let .leave(route):
            for tab in AppTab.allCases {
                paths[tab]?.removeAll { $0 == route }
            }
        }
    }
}

/// Text to hand to the system share sheet.
struct ShareItem: Identifiable {
    let id = UUID()
    let text: String
}
