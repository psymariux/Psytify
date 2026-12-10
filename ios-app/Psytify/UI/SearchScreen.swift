import SwiftUI

/// Cerca: a plain title, the field, then the core's search page (past searches, results, filters). The core
/// searches 300 ms after the last change of the text.
struct SearchScreen: View {
    @EnvironmentObject private var store: CoreStore
    @FocusState private var focused: Bool

    var body: some View {
        PageList(route: .search) {
            VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
                Text("Cerca").role(PsytifyText.pageTitle)
                field
            }
            .padding(.horizontal, PsytifyLayout.s4)
            .padding(.top, PsytifyLayout.s2)
            .padding(.bottom, PsytifyLayout.s2)
        }
        .background(PsytifyPalette.background)
    }

    private var field: some View {
        HStack(spacing: PsytifyLayout.s2) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(PsytifyPalette.textSecondary)
            TextField("", text: $store.query, prompt: Text("Brani, album, artisti").foregroundStyle(PsytifyPalette.textSecondary))
                .role(PsytifyText.body)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .focused($focused)
                .accessibilityLabel("Cerca")
            if !store.query.isEmpty {
                Button {
                    store.query = ""
                    store.core?.searchInput(text: "")
                } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(PsytifyPalette.textSecondary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Cancella")
            }
        }
        .padding(.horizontal, PsytifyLayout.s4)
        .frame(minHeight: PsytifyLayout.s7)
        .background(PsytifyScheme.surfaceContainerHigh, in: Capsule())
        .onChange(of: store.query) { _, text in
            store.core?.searchInput(text: text)
        }
    }
}
