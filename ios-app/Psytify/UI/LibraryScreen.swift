import SwiftUI

/// Libreria: a plain title over the core's library page («Brani che ti piacciono», playlists, downloads and
/// the filters). Importing a playlist and the long-press menus come later.
struct LibraryScreen: View {
    var body: some View {
        PageList(route: .library) {
            Text("Libreria")
                .role(PsytifyText.pageTitle)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, PsytifyLayout.s4)
                .padding(.top, PsytifyLayout.s2)
                .padding(.bottom, PsytifyLayout.s2)
                .accessibilityAddTraits(.isHeader)
        }
        .background(PsytifyPalette.background)
    }
}
