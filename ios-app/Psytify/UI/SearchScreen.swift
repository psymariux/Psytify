import SwiftUI

/// Cerca: the system's search field in the navigation bar, then the core's search page (Esplora genres
/// and clearable past searches when empty, filter chips + «Risultato migliore» + results when searching).
/// The core searches 300 ms after the last change of the text.
struct SearchScreen: View {
    @EnvironmentObject private var store: CoreStore
    private let genres = searchExploreGenres()

    var body: some View {
        PageList(route: .search)
            .hideEmpty(store.query.isEmpty)
            .topContent {
                if store.query.isEmpty {
                    ExploreSuggestions(genres: genres) { genre in
                        store.query = genre
                    }
                }
            }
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

private struct ExploreSuggestions: View {
    let genres: [String]
    let onSelect: (String) -> Void

    private let columns = [
        GridItem(.flexible(), spacing: PsytifyLayout.s2),
        GridItem(.flexible(), spacing: PsytifyLayout.s2),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            Text("Esplora")
                .role(PsytifyText.sectionTitle)
                .accessibilityAddTraits(.isHeader)
            LazyVGrid(columns: columns, spacing: PsytifyLayout.s2) {
                ForEach(genres, id: \.self) { genre in
                    Button {
                        onSelect(genre)
                    } label: {
                        HStack(spacing: PsytifyLayout.s3) {
                            Circle()
                                .fill(PsytifyPalette.accentWarm)
                                .frame(width: 7, height: 7)
                            Text(genre)
                                .role(PsytifyText.trackTitle)
                                .lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, PsytifyLayout.s4)
                        .padding(.vertical, PsytifyLayout.s3)
                        .background(
                            PsytifyScheme.surfaceContainerHigh,
                            in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous)
                        )
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(.horizontal, PsytifyLayout.s4)
        .padding(.vertical, PsytifyLayout.s3)
    }
}
