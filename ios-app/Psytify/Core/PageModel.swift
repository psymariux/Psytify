import Foundation
import SwiftUI

/// Hears an open page's changes on the bridge's thread and hands them on.
final class PageBridge: PageListener, @unchecked Sendable {
    var onChange: (@Sendable (PageView) -> Void)?

    func pageChanged(page: PageView) {
        onChange?(page)
    }
}

/// An open page of the core: its latest view, and the rows past the first ones as they are asked for. The page
/// stays open in the bridge while this lives; dropping the handle closes it.
@MainActor
final class PageModel: ObservableObject {
    @Published private(set) var view: PageView?
    @Published private(set) var more: [Row] = []

    private var handle: PageHandle?
    private let core: PsytifyCore
    private let bridge: PageBridge

    init(route: Route, core: PsytifyCore) {
        let bridge = PageBridge()
        self.bridge = bridge
        self.core = core
        bridge.onChange = { [weak self] page in
            Task { @MainActor in self?.apply(page) }
        }
        self.handle = core.openPage(route: route, listener: bridge)
    }

    private func apply(_ page: PageView) {
        if view?.version != page.version {
            more = []
        }
        view = page
    }

    /// The rows of the view and the ones loaded after them.
    var rows: [Row] {
        (view?.rows ?? []) + more
    }

    /// Asks for the next rows when the list reaches its end.
    func loadMore() {
        guard let view, rows.count < Int(view.total) else { return }
        guard let page = handle?.rows(offset: UInt32(rows.count), limit: 60) else { return }
        guard page.version == view.version, !page.rows.isEmpty else { return }
        more.append(contentsOf: page.rows)
    }

    func tap(row: Int) -> Tap {
        guard let view, let handle else { return .nothing }
        return handle.tap(version: view.version, row: UInt32(row))
    }

    func act(_ action: PageAction) -> Tap {
        guard let view, let handle else { return .nothing }
        return handle.act(version: view.version, action: action)
    }

    func chip(row: Int, chip: Int) {
        guard let view, let handle else { return }
        handle.chip(version: view.version, row: UInt32(row), chip: UInt32(chip))
    }

    func rowAction(row: Int, _ action: RowAction) -> Tap {
        guard let view, let handle else { return .nothing }
        return handle.rowAction(version: view.version, row: UInt32(row), action: action)
    }

    /// Row `row` goes to the end of the queue (the swipe).
    func enqueue(row: Int) -> Bool {
        guard let view, let handle else { return false }
        return handle.enqueue(version: view.version, row: UInt32(row))
    }

    /// A choice of the row's «Altro» sheet, taken only if the sheet offers it (it differs by page and track).
    func choose(row: Int, _ choice: MenuChoice) -> Tap {
        guard let view, let handle, let menu = handle.menu(version: view.version, row: UInt32(row)) else {
            return .nothing
        }
        guard menu.items.contains(where: { $0.choice == choice && $0.enabled }) else {
            core.closeMenu(menu: menu.id)
            return .nothing
        }
        return core.choose(menu: menu.id, choice: choice)
    }
}
