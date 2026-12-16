import SwiftUI

/// A page of the core as a native `List`: the page's header, then its rows in sections (a heading starts a
/// section). Every decision is the core's: a tap goes back as (page version, row) and comes back as what to open.
struct PageList: View {
    @EnvironmentObject private var store: CoreStore
    let route: Route
    private var titleChanged: (String) -> Void = { _ in }
    private var hideEmpty = false
    private var topContent: AnyView?

    init(route: Route) {
        self.route = route
    }

    /// Calls `action` with the page's title (the system's navigation bar shows it).
    func onTitle(_ action: @escaping (String) -> Void) -> Self {
        var copy = self
        copy.titleChanged = action
        return copy
    }

    func hideEmpty(_ hide: Bool) -> Self {
        var copy = self
        copy.hideEmpty = hide
        return copy
    }

    func topContent<Content: View>(@ViewBuilder _ content: () -> Content) -> Self {
        var copy = self
        copy.topContent = AnyView(content())
        return copy
    }

    var body: some View {
        if let core = store.core {
            PageContent(route: route, core: core, hideEmpty: hideEmpty, topContent: topContent, onTitle: titleChanged)
        } else {
            ProgressView().tint(PsytifyPalette.textSecondary).frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

/// A run of rows under one heading (the first run may have none).
private struct Block: Identifiable {
    let id: Int
    let key: String?
    let title: String?
    let detail: String
    var indices: [Int]
}

private struct PageContent: View {
    @EnvironmentObject private var store: CoreStore
    @EnvironmentObject private var nav: Navigation
    @StateObject private var model: PageModel
    @State private var queued = 0
    let hideEmpty: Bool
    let topContent: AnyView?
    let onTitle: (String) -> Void

    init(route: Route, core: PsytifyCore, hideEmpty: Bool, topContent: AnyView?, onTitle: @escaping (String) -> Void) {
        _model = StateObject(wrappedValue: PageModel(route: route, core: core))
        self.hideEmpty = hideEmpty
        self.topContent = topContent
        self.onTitle = onTitle
    }

    private var titleText: String {
        model.view?.header?.title ?? model.view?.title ?? ""
    }

    private var blocks: [Block] {
        var result: [Block] = []
        for (index, row) in model.rows.enumerated() {
            if case let .heading(key, title, detail) = row {
                result.append(Block(id: index, key: key, title: title, detail: detail, indices: []))
            } else {
                if result.isEmpty {
                    result.append(Block(id: -1, key: nil, title: nil, detail: "", indices: []))
                }
                result[result.count - 1].indices.append(index)
            }
        }
        return result
    }

    var body: some View {
        let rows = model.rows
        List {
            if let header = model.view?.header {
                PageHeaderView(header: header) { action in
                    nav.perform(model.act(action), store: store)
                }
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
            }
            if let topContent {
                topContent
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
            }
            status
            ForEach(blocks) { block in
                if let title = block.title {
                    Section {
                        if block.key == "h:top" {
                            topArtistsShelf(block, rows: rows)
                        } else {
                            rowsOf(block, rows: rows)
                        }
                    } header: {
                        HStack(alignment: .firstTextBaseline) {
                            Text(title).role(PsytifyText.sectionTitle)
                            Spacer(minLength: 0)
                            if block.key == "h:history" {
                                Button("Cancella") {
                                    nav.perform(model.act(.clearHistory), store: store)
                                }
                                .buttonStyle(.borderless)
                                .role(PsytifyText.secondaryBody, PsytifyPalette.accentWarm)
                            } else if !block.detail.isEmpty {
                                Text(block.detail).role(PsytifyText.metadata, PsytifyPalette.textSecondary)
                            }
                        }
                        .textCase(nil)
                        .accessibilityAddTraits(.isHeader)
                    }
                } else {
                    Section {
                        rowsOf(block, rows: rows)
                    }
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(PsytifyPalette.background)
        .scrollDismissesKeyboard(.interactively)
        .sensoryFeedback(.success, trigger: queued)
        .onAppear { onTitle(titleText) }
        .onChange(of: titleText) { _, text in onTitle(text) }
    }

    @ViewBuilder
    private func topArtistsShelf(_ block: Block, rows: [Row]) -> some View {
        ScrollView(.horizontal) {
            HStack(alignment: .top, spacing: PsytifyLayout.s3) {
                ForEach(block.indices, id: \.self) { index in
                    if index < rows.count, case let .item(_, art, title, detail, _) = rows[index] {
                        Button {
                            nav.perform(model.tap(row: index), store: store)
                        } label: {
                            VStack(spacing: PsytifyLayout.s2) {
                                ArtView(art: art, size: 92)
                                Text(title)
                                    .role(PsytifyText.trackTitle)
                                    .lineLimit(1)
                                    .frame(width: 96)
                                if !detail.isEmpty {
                                    Text(detail)
                                        .role(PsytifyText.metadata, PsytifyPalette.textSecondary)
                                        .lineLimit(1)
                                        .frame(width: 96)
                                }
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .padding(.horizontal, PsytifyLayout.s4)
            .padding(.vertical, PsytifyLayout.s2)
        }
        .scrollIndicators(.hidden)
        .listRowInsets(EdgeInsets())
        .listRowBackground(Color.clear)
        .listRowSeparator(.hidden)
    }

    @ViewBuilder
    private func rowsOf(_ block: Block, rows: [Row]) -> some View {
        ForEach(block.indices, id: \.self) { index in
            if index < rows.count {
                RowView(row: rows[index], index: index, model: model) { queued += 1 }
                    .listRowBackground(Color.clear)
                    .listRowSeparatorTint(PsytifyPalette.border.opacity(0.6))
                    .listRowSeparator(rows[index].isMedia ? .visible : .hidden)
                    .listRowInsets(rows[index].insets)
                    .onAppear {
                        if index == rows.count - 1 {
                            model.loadMore()
                        }
                    }
            }
        }
    }

    @ViewBuilder
    private var status: some View {
        if let status = model.view?.status {
            switch status {
            case .loading:
                spinner
            case .ready:
                EmptyView()
            case let .empty(message):
                if !hideEmpty {
                    Text(message)
                        .role(PsytifyText.body, PsytifyPalette.textSecondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                }
            case let .failed(message):
                VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
                    Text(message).role(PsytifyText.body, PsytifyScheme.error)
                    PillButton(title: "Riprova", primary: false) {
                        nav.perform(model.act(.retry), store: store)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
            }
        } else {
            spinner
        }
    }

    private var spinner: some View {
        ProgressView()
            .tint(PsytifyPalette.textSecondary)
            .frame(maxWidth: .infinity)
            .padding(PsytifyLayout.s5)
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
    }
}

private extension Row {
    /// Tracks, albums, artists and playlists: the rows that get the system's separator.
    var isMedia: Bool {
        switch self {
        case .track, .item, .saved, .download: return true
        default: return false
        }
    }

    var insets: EdgeInsets {
        switch self {
        case .chips: return EdgeInsets()
        default:
            return EdgeInsets(top: PsytifyLayout.s1, leading: PsytifyLayout.s4, bottom: PsytifyLayout.s1, trailing: PsytifyLayout.s4)
        }
    }
}

/// The cover, round picture or symbol a row or a header shows.
struct ArtView: View {
    let art: Art
    var size: CGFloat = 44
    var radius: CGFloat = PsytifyShape.soft

    var body: some View {
        Group {
            switch art {
            case let .cover(url):
                CoverImage(url: url, radius: radius)
            case let .round(url):
                CoverImage(url: url, round: true)
            case .liked:
                symbol("heart.fill")
            case .downloads:
                symbol("arrow.down")
            case .search:
                symbol("magnifyingglass")
            }
        }
        .frame(width: size, height: size)
    }

    private func symbol(_ name: String) -> some View {
        ZStack {
            PsytifyScheme.surfaceContainerHighest
            Image(systemName: name)
                .font(.system(size: size * 0.4))
                .foregroundStyle(PsytifyPalette.textPrimary)
        }
        .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
        .accessibilityHidden(true)
    }
}

/// A page's head: the art, a mono kicker, the title, the artist, a mono line and the buttons.
private struct PageHeaderView: View {
    let header: Header
    let onAction: (PageAction) -> Void

    var body: some View {
        VStack(spacing: PsytifyLayout.s3) {
            ArtView(art: header.art, size: 200, radius: PsytifyShape.hero)
            if !header.kicker.isEmpty {
                Text(header.kicker.uppercased()).role(PsytifyText.metadata, PsytifyPalette.textSecondary)
            }
            Text(header.title)
                .role(PsytifyText.pageTitle)
                .multilineTextAlignment(.center)
                .accessibilityAddTraits(.isHeader)
            if let subtitle = header.subtitle, !subtitle.isEmpty {
                if header.subtitleOpens {
                    Button(subtitle) { onAction(.openArtist) }
                        .buttonStyle(.borderless)
                        .role(PsytifyText.body, PsytifyPalette.textSecondary)
                } else {
                    Text(subtitle).role(PsytifyText.body, PsytifyPalette.textSecondary)
                }
            }
            if !header.meta.isEmpty {
                Text(header.meta).role(PsytifyText.metadata, PsytifyPalette.textSecondary)
            }
            if let note = header.note, !note.isEmpty {
                Text(note).role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
            }
            ScrollView(.horizontal) {
                HStack(spacing: PsytifyLayout.s3) {
                    ForEach(Array(header.buttons.enumerated()), id: \.offset) { _, button in
                        PillButton(
                            title: button.label,
                            symbol: symbol(for: button.action),
                            primary: button.primary,
                            enabled: button.enabled
                        ) {
                            onAction(button.action)
                        }
                    }
                }
            }
            .scrollIndicators(.hidden)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, PsytifyLayout.s4)
        .padding(.vertical, PsytifyLayout.s4)
    }

    private func symbol(for action: PageAction) -> String? {
        switch action {
        case .play: return "play.fill"
        case .shuffle: return "shuffle"
        case .downloadAll: return "arrow.down.circle"
        case .savePlaylist: return "text.badge.plus"
        case .cancelBatch, .cancelAll: return "xmark"
        case .removeTracks, .removeAll: return "trash"
        default: return nil
        }
    }
}

/// One row of a page. The rows this first version has no screen for (jam, friends, downloads in progress)
/// draw nothing. A track has the system's swipe to the queue and a context menu (long press).
private struct RowView: View {
    @EnvironmentObject private var store: CoreStore
    @EnvironmentObject private var nav: Navigation
    let row: Row
    let index: Int
    let model: PageModel
    let onQueued: () -> Void

    var body: some View {
        switch row {
        case .heading:
            EmptyView()
        case let .note(_, text, tone):
            Text(text)
                .role(PsytifyText.secondaryBody, tone == .error ? PsytifyScheme.error : PsytifyPalette.textSecondary)
                .frame(maxWidth: .infinity, alignment: .leading)
        case let .track(key, number, art, title, subtitle, duration, state, more, _):
            let isBest = key.hasPrefix("best:")
            tappable {
                HStack(spacing: PsytifyLayout.s3) {
                    if let number {
                        Text("\(number)")
                            .role(PsytifyText.numeric, PsytifyPalette.textSecondary)
                            .frame(width: 28)
                    } else if let art {
                        ArtView(art: art, size: isBest ? 56 : 44)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).role(isBest ? PsytifyText.sectionTitle : PsytifyText.trackTitle).lineLimit(1)
                        if !subtitle.isEmpty {
                            Text(subtitle).role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 0)
                    stateMark(state)
                    Text(duration).role(PsytifyText.numeric, PsytifyPalette.textSecondary)
                }
                .padding(isBest ? PsytifyLayout.s3 : 0)
                .background(
                    isBest ? PsytifyScheme.surfaceContainerHigh : Color.clear,
                    in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous)
                )
            }
            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                if more {
                    Button {
                        if model.enqueue(row: index) { onQueued() }
                    } label: {
                        Label("Aggiungi alla coda", systemImage: "text.badge.plus")
                    }
                    .tint(PsytifyScheme.surfaceBright)
                }
            }
            .contextMenu {
                if more {
                    trackMenu
                }
            }
        case let .item(key, art, title, detail, state):
            let isBest = key.hasPrefix("best:")
            HStack(spacing: PsytifyLayout.s2) {
                tappable {
                    HStack(spacing: PsytifyLayout.s3) {
                        ArtView(art: art, size: isBest ? 60 : 52)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(title).role(isBest ? PsytifyText.sectionTitle : PsytifyText.trackTitle).lineLimit(1)
                            if !detail.isEmpty {
                                Text(detail).role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary).lineLimit(1)
                            }
                        }
                        Spacer(minLength: 0)
                        stateMark(state)
                    }
                }
                if case .search = art {
                    Button {
                        nav.perform(model.rowAction(row: index, .dismiss), store: store)
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 13, weight: .medium))
                            .foregroundStyle(PsytifyPalette.textSecondary)
                            .frame(width: 32, height: 32)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.borderless)
                    .accessibilityLabel("Rimuovi dalla cronologia")
                }
            }
            .padding(isBest ? PsytifyLayout.s3 : 0)
            .background(
                isBest ? PsytifyScheme.surfaceContainerHigh : Color.clear,
                in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous)
            )
        case let .saved(_, art, title, detail, lost, state):
            tappable {
                HStack(spacing: PsytifyLayout.s3) {
                    ArtView(art: art, size: 44)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).role(PsytifyText.trackTitle).lineLimit(1)
                        Text(detail)
                            .role(PsytifyText.secondaryBody, lost ? PsytifyScheme.error : PsytifyPalette.textSecondary)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                    stateMark(state)
                }
            }
        case let .download(_, art, title, status, failed, _):
            HStack(spacing: PsytifyLayout.s3) {
                ArtView(art: art, size: 44)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).role(PsytifyText.trackTitle).lineLimit(1)
                    Text(status)
                        .role(PsytifyText.secondaryBody, failed ? PsytifyScheme.error : PsytifyPalette.textSecondary)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .frame(minHeight: PsytifyLayout.row)
            .accessibilityElement(children: .combine)
        case let .chips(_, chips):
            ScrollView(.horizontal) {
                HStack(spacing: PsytifyLayout.s2) {
                    ForEach(Array(chips.enumerated()), id: \.offset) { chipIndex, chip in
                        ChipButton(chip: chip) { model.chip(row: index, chip: chipIndex) }
                    }
                }
                .padding(.horizontal, PsytifyLayout.s4)
            }
            .scrollIndicators(.hidden)
        case let .action(_, label):
            Button {
                nav.perform(model.tap(row: index), store: store)
            } label: {
                Text(label)
                    .role(PsytifyText.trackTitle, PsytifyPalette.accentWarm)
                    .frame(maxWidth: .infinity, minHeight: PsytifyLayout.row, alignment: .leading)
                    .contentShape(Rectangle())
            }
        case .person, .jamStart, .jamRoom:
            EmptyView()
        }
    }

    @ViewBuilder
    private var trackMenu: some View {
        Button { choose(.playNext) } label: { Label("Riproduci dopo", systemImage: "text.insert") }
        Button { choose(.enqueue) } label: { Label("Aggiungi alla coda", systemImage: "text.badge.plus") }
        Button { choose(.goToArtist) } label: { Label("Vai all'artista", systemImage: "music.mic") }
        Button { choose(.goToAlbum) } label: { Label("Vai all'album", systemImage: "square.stack") }
        Button { choose(.share) } label: { Label("Condividi", systemImage: "square.and.arrow.up") }
        Button { choose(.copy) } label: { Label("Copia", systemImage: "doc.on.doc") }
    }

    private func choose(_ choice: MenuChoice) {
        nav.perform(model.choose(row: index, choice), store: store)
    }

    private func tappable<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        Button {
            nav.perform(model.tap(row: index), store: store)
        } label: {
            content()
                .frame(maxWidth: .infinity, minHeight: PsytifyLayout.row, alignment: .leading)
                .contentShape(Rectangle())
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func stateMark(_ state: RowState) -> some View {
        switch state {
        case .playing:
            Image(systemName: "waveform").foregroundStyle(PsytifyPalette.textPrimary).accessibilityLabel("In riproduzione")
        case .paused:
            Image(systemName: "pause.fill").foregroundStyle(PsytifyPalette.textSecondary).accessibilityLabel("In pausa")
        case .busy:
            ProgressView().tint(PsytifyPalette.textSecondary)
        case .idle:
            EmptyView()
        }
    }
}

/// A filter of the core: the system's bordered capsule, prominent while it is on.
private struct ChipButton: View {
    let chip: Chip
    let action: () -> Void

    var body: some View {
        if chip.on {
            button
                .buttonStyle(.borderedProminent)
                .tint(PsytifyScheme.surfaceBright)
        } else {
            button
                .buttonStyle(.bordered)
                .tint(PsytifyPalette.textSecondary)
        }
    }

    private var button: some View {
        Button(action: action) {
            Text(chip.label).role(PsytifyText.secondaryBody, PsytifyPalette.textPrimary)
        }
        .buttonBorderShape(.capsule)
        .accessibilityAddTraits(chip.on ? .isSelected : [])
    }
}
