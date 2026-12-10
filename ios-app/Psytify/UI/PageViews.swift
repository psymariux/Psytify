import SwiftUI

/// A page of the core as a scrolling list: an optional top (the search field), the page's header, then its
/// rows. Every decision is the core's: a tap goes back as (page version, row) and comes back as what to open.
struct PageList<Top: View>: View {
    @EnvironmentObject private var store: CoreStore
    let route: Route
    let top: Top
    private var titleChanged: (String) -> Void = { _ in }

    init(route: Route, @ViewBuilder top: () -> Top) {
        self.route = route
        self.top = top()
    }

    /// Calls `action` with the page's title (the system's back bar shows it).
    func onTitle(_ action: @escaping (String) -> Void) -> Self {
        var copy = self
        copy.titleChanged = action
        return copy
    }

    var body: some View {
        if let core = store.core {
            PageContent(route: route, core: core, onTitle: titleChanged, top: top)
        } else {
            ProgressView().tint(PsytifyPalette.textSecondary).frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

private struct PageContent<Top: View>: View {
    @EnvironmentObject private var store: CoreStore
    @EnvironmentObject private var nav: Navigation
    @StateObject private var model: PageModel
    let onTitle: (String) -> Void
    let top: Top

    init(route: Route, core: PsytifyCore, onTitle: @escaping (String) -> Void, top: Top) {
        _model = StateObject(wrappedValue: PageModel(route: route, core: core))
        self.onTitle = onTitle
        self.top = top
    }

    private var titleText: String {
        model.view?.header?.title ?? model.view?.title ?? ""
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                top
                if let header = model.view?.header {
                    PageHeaderView(header: header) { action in
                        nav.perform(model.act(action), store: store)
                    }
                }
                status
                ForEach(Array(model.rows.enumerated()), id: \.offset) { index, row in
                    RowView(row: row, index: index, model: model)
                        .onAppear {
                            if index == model.rows.count - 1 {
                                model.loadMore()
                            }
                        }
                }
            }
            .padding(.bottom, PsytifyLayout.s5)
        }
        .scrollIndicators(.hidden)
        .scrollDismissesKeyboard(.interactively)
        .onAppear { onTitle(titleText) }
        .onChange(of: titleText) { _, text in onTitle(text) }
    }

    @ViewBuilder
    private var status: some View {
        if let status = model.view?.status {
            switch status {
            case .loading:
                ProgressView()
                    .tint(PsytifyPalette.textSecondary)
                    .frame(maxWidth: .infinity)
                    .padding(PsytifyLayout.s6)
            case .ready:
                EmptyView()
            case let .empty(message):
                Text(message)
                    .role(PsytifyText.body, PsytifyPalette.textSecondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(PsytifyLayout.s4)
            case let .failed(message):
                VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
                    Text(message).role(PsytifyText.body, PsytifyScheme.error)
                    PillButton(title: "Riprova", primary: false) {
                        nav.perform(model.act(.retry), store: store)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(PsytifyLayout.s4)
            }
        } else {
            ProgressView()
                .tint(PsytifyPalette.textSecondary)
                .frame(maxWidth: .infinity)
                .padding(PsytifyLayout.s6)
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
            if let subtitle = header.subtitle, !subtitle.isEmpty {
                if header.subtitleOpens {
                    Button(subtitle) { onAction(.openArtist) }
                        .buttonStyle(.plain)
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
            HStack(spacing: PsytifyLayout.s3) {
                ForEach(Array(header.buttons.enumerated()), id: \.offset) { _, button in
                    PillButton(title: button.label, primary: button.primary, enabled: button.enabled) {
                        onAction(button.action)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, PsytifyLayout.s4)
        .padding(.vertical, PsytifyLayout.s4)
    }
}

/// One row of a page. The rows this first version has no screen for (jam, friends, downloads in progress)
/// draw nothing.
private struct RowView: View {
    @EnvironmentObject private var store: CoreStore
    @EnvironmentObject private var nav: Navigation
    let row: Row
    let index: Int
    let model: PageModel

    var body: some View {
        switch row {
        case let .heading(_, title, detail):
            HStack(alignment: .firstTextBaseline) {
                Text(title).role(PsytifyText.sectionTitle)
                Spacer(minLength: 0)
                if !detail.isEmpty {
                    Text(detail).role(PsytifyText.metadata, PsytifyPalette.textSecondary)
                }
            }
            .padding(.horizontal, PsytifyLayout.s4)
            .padding(.top, PsytifyLayout.s5)
            .padding(.bottom, PsytifyLayout.s2)
            .accessibilityAddTraits(.isHeader)
        case let .note(_, text, tone):
            Text(text)
                .role(PsytifyText.secondaryBody, tone == .error ? PsytifyScheme.error : PsytifyPalette.textSecondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, PsytifyLayout.s4)
                .padding(.vertical, PsytifyLayout.s2)
        case let .track(_, number, art, title, subtitle, duration, state, _, _):
            tappable {
                HStack(spacing: PsytifyLayout.s3) {
                    if let number {
                        Text("\(number)")
                            .role(PsytifyText.numeric, PsytifyPalette.textSecondary)
                            .frame(width: 28)
                    } else if let art {
                        ArtView(art: art, size: 44)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).role(PsytifyText.trackTitle).lineLimit(1)
                        if !subtitle.isEmpty {
                            Text(subtitle).role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 0)
                    stateMark(state)
                    Text(duration).role(PsytifyText.numeric, PsytifyPalette.textSecondary)
                }
            }
        case let .item(_, art, title, detail, state):
            tappable {
                HStack(spacing: PsytifyLayout.s3) {
                    ArtView(art: art, size: 52)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).role(PsytifyText.trackTitle).lineLimit(1)
                        if !detail.isEmpty {
                            Text(detail).role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 0)
                    stateMark(state)
                }
            }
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
            .padding(.horizontal, PsytifyLayout.s4)
            .frame(minHeight: PsytifyLayout.row)
        case let .chips(_, chips):
            ScrollView(.horizontal) {
                HStack(spacing: PsytifyLayout.s2) {
                    ForEach(Array(chips.enumerated()), id: \.offset) { chipIndex, chip in
                        Button {
                            model.chip(row: index, chip: chipIndex)
                        } label: {
                            Text(chip.label)
                                .role(PsytifyText.secondaryBody, PsytifyPalette.textPrimary)
                                .padding(.horizontal, PsytifyLayout.s4)
                                .frame(minHeight: PsytifyLayout.control)
                                .background {
                                    if chip.on {
                                        Capsule().fill(PsytifyScheme.surfaceBright)
                                    } else {
                                        Capsule().strokeBorder(PsytifyPalette.border, lineWidth: PsytifyShape.hairline)
                                    }
                                }
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(chip.on ? .isSelected : [])
                    }
                }
                .padding(.horizontal, PsytifyLayout.s4)
            }
            .scrollIndicators(.hidden)
            .padding(.vertical, PsytifyLayout.s2)
        case let .action(_, label):
            Button {
                nav.perform(model.tap(row: index), store: store)
            } label: {
                Text(label)
                    .role(PsytifyText.trackTitle, PsytifyPalette.accentWarm)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, PsytifyLayout.s4)
                    .frame(minHeight: PsytifyLayout.row)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        case .person, .jamStart, .jamRoom:
            EmptyView()
        }
    }

    private func tappable<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        Button {
            nav.perform(model.tap(row: index), store: store)
        } label: {
            content()
                .padding(.horizontal, PsytifyLayout.s4)
                .padding(.vertical, PsytifyLayout.s1)
                .frame(maxWidth: .infinity, minHeight: PsytifyLayout.row, alignment: .leading)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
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
