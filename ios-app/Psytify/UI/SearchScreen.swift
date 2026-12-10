import SwiftUI

/// Cerca: the system's search field in the navigation bar, then the core's search page (past searches,
/// results, filters). The core searches 300 ms after the last change of the text.
struct SearchScreen: View {
    @EnvironmentObject private var store: CoreStore

    var body: some View {
        PageList(route: .search)
            .navigationTitle("Cerca")
            .navigationBarTitleDisplayMode(.large)
            .searchable(
                text: $store.query,
                placement: .navigationBarDrawer(displayMode: .always),
                prompt: "Brani, album, artisti"
            )
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .onChange(of: store.query) { _, text in
                store.core?.searchInput(text: text)
            }
    }
}
