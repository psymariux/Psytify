import SwiftUI

/// Libreria: the core's library page («Brani che ti piacciono», playlists, downloads and the filters) under a
/// large system title. Importing a playlist comes later.
struct LibraryScreen: View {
    var body: some View {
        PageList(route: .library)
            .navigationTitle("Libreria")
            .navigationBarTitleDisplayMode(.large)
    }
}
