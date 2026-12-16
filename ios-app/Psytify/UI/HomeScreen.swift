import SwiftUI

/// Home: the account on top, the newest release as a hero (a big cover, the display title, the artist, the pill
/// «Ascolta»), «Riprendi» as large tiles from the listens, then the other shelves under plain titles (D-017).
struct HomeScreen: View {
    @EnvironmentObject private var store: CoreStore
    @EnvironmentObject private var nav: Navigation

    private let heroSide: CGFloat = 264
    private let resumeSide: CGFloat = 148
    private let shelfSide: CGFloat = 132
    private let mixSide: CGFloat = 148

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: PsytifyLayout.s5) {
                content
            }
            .padding(.top, PsytifyLayout.s2)
            .padding(.bottom, PsytifyLayout.s5)
        }
        .scrollIndicators(.hidden)
        .refreshable { store.core?.home(action: .retry) }
        .background(PsytifyPalette.background)
        .navigationTitle("Home")
        .navigationBarTitleDisplayMode(.large)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    nav.select(.profile)
                } label: {
                    Image(systemName: store.account?.state == .signedIn ? "person.crop.circle.fill" : "person.crop.circle")
                }
                .accessibilityLabel("Profilo")
            }
        }
    }

    @ViewBuilder
    private var content: some View {
        if let home = store.home {
            if store.account?.state == .signedOut {
                signInCard
            }
            switch home.status {
            case .loading:
                if home.shelves.isEmpty {
                    ProgressView().tint(PsytifyPalette.textSecondary).frame(maxWidth: .infinity).padding(PsytifyLayout.s6)
                }
            case let .empty(message):
                if home.shelves.isEmpty {
                    note(message)
                }
            case let .failed(message):
                if home.shelves.isEmpty {
                    VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
                        Text(message).role(PsytifyText.body, PsytifyScheme.error)
                        PillButton(title: "Riprova", primary: false) { store.core?.home(action: .retry) }
                    }
                    .padding(.horizontal, PsytifyLayout.s4)
                }
            case .ready:
                EmptyView()
            }
            shelves(home)
        } else {
            ProgressView().tint(PsytifyPalette.textSecondary).frame(maxWidth: .infinity).padding(PsytifyLayout.s6)
        }
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .role(PsytifyText.body, PsytifyPalette.textSecondary)
            .padding(.horizontal, PsytifyLayout.s4)
    }

    /// Signed out: the app works, and says what signing in is for.
    private var signInCard: some View {
        HStack(spacing: PsytifyLayout.s3) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Accedi a Psytify").role(PsytifyText.trackTitle)
                Text("Per ritrovare libreria, playlist e amici.")
                    .role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
            }
            Spacer(minLength: 0)
            PillButton(title: "Accedi") { nav.select(.profile) }
        }
        .padding(PsytifyLayout.s4)
        .background(PsytifyScheme.surfaceContainer, in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous))
        .padding(.horizontal, PsytifyLayout.s4)
    }

    @ViewBuilder
    private func shelves(_ home: HomeSnapshot) -> some View {
        // The hero is the newest release: the first tile of the first shelf that is neither the listens nor the mixes.
        let heroShelf = home.shelves.firstIndex { $0.kind != .listened && $0.kind != .mixes && !$0.tiles.isEmpty }
        if let heroShelf {
            hero(home, shelfIndex: heroShelf)
        }
        ForEach(Array(home.shelves.enumerated()), id: \.offset) { index, shelf in
            if shelf.kind == .listened {
                shelfView(home, shelfIndex: index, title: "Riprendi", skip: 0, side: resumeSide)
            }
        }
        // «Creati per te» (D-037) comes right after «Riprendi», before the other shelves.
        ForEach(Array(home.shelves.enumerated()), id: \.offset) { index, shelf in
            if shelf.kind == .mixes && !shelf.tiles.isEmpty {
                mixShelfView(home, shelfIndex: index)
            }
        }
        ForEach(Array(home.shelves.enumerated()), id: \.offset) { index, shelf in
            if shelf.kind != .listened && shelf.kind != .mixes {
                // The hero's shelf goes on from its second release.
                shelfView(home, shelfIndex: index, title: shelf.title, skip: index == heroShelf ? 1 : 0, side: shelfSide)
            }
        }
    }

    private func hero(_ home: HomeSnapshot, shelfIndex: Int) -> some View {
        let shelf = home.shelves[shelfIndex]
        let tile = shelf.tiles[0]
        let kicker: String
        switch shelf.kind {
        case .releases: kicker = "Appena aggiunto"
        case .news: kicker = "Dai tuoi artisti"
        default: kicker = shelf.title
        }
        return VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            CoverImage(url: tile.coverUrl, side: 512, radius: PsytifyShape.hero)
                .frame(width: heroSide, height: heroSide)
            Text(kicker.uppercased()).role(PsytifyText.metadata, PsytifyPalette.textSecondary)
            Text(tile.title).role(PsytifyText.display).lineLimit(2)
            if !tile.subtitle.isEmpty {
                Text(tile.subtitle).role(PsytifyText.body, PsytifyPalette.textSecondary).lineLimit(1)
            }
            PillButton(title: "Ascolta", symbol: "play.fill") {
                tapTile(home, shelf: shelfIndex, tile: 0)
            }
        }
        .padding(.horizontal, PsytifyLayout.s4)
        .accessibilityElement(children: .contain)
    }

    private func shelfView(_ home: HomeSnapshot, shelfIndex: Int, title: String, skip: Int, side: CGFloat) -> some View {
        let tiles = Array(home.shelves[shelfIndex].tiles.enumerated()).dropFirst(skip)
        return VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            if !tiles.isEmpty {
                Text(title)
                    .role(PsytifyText.sectionTitle)
                    .padding(.horizontal, PsytifyLayout.s4)
                    .accessibilityAddTraits(.isHeader)
                ScrollView(.horizontal) {
                    LazyHStack(alignment: .top, spacing: PsytifyLayout.s3) {
                        ForEach(Array(tiles), id: \.element.key) { position, tile in
                            Button {
                                tapTile(home, shelf: shelfIndex, tile: position)
                            } label: {
                                VStack(alignment: .leading, spacing: PsytifyLayout.s2) {
                                    CoverImage(url: tile.coverUrl, radius: PsytifyShape.tile)
                                        .frame(width: side, height: side)
                                    Text(tile.title).role(PsytifyText.trackTitle).lineLimit(1)
                                    if !tile.subtitle.isEmpty {
                                        Text(tile.subtitle)
                                            .role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
                                            .lineLimit(1)
                                    }
                                }
                                .frame(width: side, alignment: .leading)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.horizontal, PsytifyLayout.s4)
                }
                .scrollIndicators(.hidden)
            }
        }
    }

    /// «Creati per te»: the personal mixes as cards, a tap opens the mix's page.
    private func mixShelfView(_ home: HomeSnapshot, shelfIndex: Int) -> some View {
        let shelf = home.shelves[shelfIndex]
        return VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            Text(shelf.title)
                .role(PsytifyText.sectionTitle)
                .padding(.horizontal, PsytifyLayout.s4)
                .accessibilityAddTraits(.isHeader)
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: PsytifyLayout.s3) {
                    ForEach(Array(shelf.tiles.enumerated()), id: \.element.key) { position, tile in
                        Button {
                            tapTile(home, shelf: shelfIndex, tile: position)
                        } label: {
                            MixCard(tile: tile, side: mixSide)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, PsytifyLayout.s4)
            }
            .scrollIndicators(.hidden)
        }
    }

    private func tapTile(_ home: HomeSnapshot, shelf: Int, tile: Int) {
        guard let core = store.core else { return }
        let tap = core.activateHome(version: home.version, shelf: UInt32(shelf), tile: UInt32(tile))
        nav.perform(tap, store: store)
    }
}

/// A card of «Creati per te» (D-037): the mix's lead picture full bleed under a scrim of the page colour, and over
/// its bottom the mono kicker («01 · DAILY MIX», the tile's badge) over the name; the artists under the card. A mix
/// with no picture is a typographic card: the name on a surface. Colours are the scheme's roles.
private struct MixCard: View {
    let tile: Tile
    let side: CGFloat

    var body: some View {
        VStack(alignment: .leading, spacing: PsytifyLayout.s2) {
            ZStack(alignment: .bottomLeading) {
                if tile.coverUrl != nil {
                    CoverImage(url: tile.coverUrl, radius: PsytifyShape.tile)
                    LinearGradient(
                        colors: [PsytifyPalette.background.opacity(0), PsytifyPalette.background.opacity(0.92)],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .frame(maxWidth: .infinity)
                    .frame(height: side * 0.66)
                } else {
                    PsytifyScheme.surfaceContainerHigh
                }
                VStack(alignment: .leading, spacing: PsytifyLayout.s1) {
                    if let kicker = tile.badge, !kicker.isEmpty {
                        Text(kicker.uppercased()).role(PsytifyText.metadata)
                    }
                    Text(tile.title).role(PsytifyText.sectionTitle).lineLimit(2)
                }
                .padding(PsytifyLayout.s3)
            }
            .frame(width: side, height: side)
            .clipShape(RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous))
            if !tile.subtitle.isEmpty {
                Text(tile.subtitle)
                    .role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
                    .lineLimit(2)
            }
        }
        .frame(width: side, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}
