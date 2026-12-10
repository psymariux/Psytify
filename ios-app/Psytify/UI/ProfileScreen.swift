import UIKit
import SwiftUI

/// Profilo: the account. Signed out, the form of «Accedi a Psytify» (email or username and password, the email
/// code, or a new account); signed in, who you are and «Esci». The providers' sign-in through the browser,
/// friends, jam and settings are not in this first version.
struct ProfileScreen: View {
    @EnvironmentObject private var store: CoreStore

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: PsytifyLayout.s5) {
                Text("Profilo").role(PsytifyText.pageTitle).accessibilityAddTraits(.isHeader)
                content
                soon
            }
            .padding(.horizontal, PsytifyLayout.s4)
            .padding(.top, PsytifyLayout.s2)
            .padding(.bottom, PsytifyLayout.s5)
        }
        .scrollIndicators(.hidden)
        .scrollDismissesKeyboard(.interactively)
        .background(PsytifyPalette.background)
    }

    @ViewBuilder
    private var content: some View {
        if let core = store.core, let account = store.account {
            switch account.state {
            case .unavailable:
                message("L'accesso non è configurato in questa versione dell'app.")
            case .signedIn:
                if account.needsProfile {
                    ChooseHandle(core: core, account: account)
                } else {
                    SignedIn(core: core, account: account)
                }
            case .signedOut, .working:
                SignIn(core: core, account: account)
            }
        } else {
            ProgressView().tint(PsytifyPalette.textSecondary)
        }
    }

    private func message(_ text: String) -> some View {
        Text(text).role(PsytifyText.body, PsytifyPalette.textSecondary)
    }

    private var soon: some View {
        VStack(alignment: .leading, spacing: PsytifyLayout.s2) {
            Text("Presto disponibile").role(PsytifyText.sectionTitle)
            Text("Accesso con Google, GitHub e Discord, amici, jam, scaricati e impostazioni.")
                .role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(PsytifyLayout.s4)
        .background(PsytifyScheme.surfaceContainer, in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous))
    }
}

/// A field on a soft surface.
private struct Field: View {
    let title: String
    @Binding var text: String
    var secure = false
    var keyboard: UIKeyboardType = .default

    var body: some View {
        Group {
            if secure {
                SecureField("", text: $text, prompt: prompt)
            } else {
                TextField("", text: $text, prompt: prompt)
                    .keyboardType(keyboard)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            }
        }
        .role(PsytifyText.body)
        .padding(.horizontal, PsytifyLayout.s4)
        .frame(minHeight: PsytifyLayout.s7)
        .background(PsytifyScheme.surfaceContainerHigh, in: RoundedRectangle(cornerRadius: PsytifyShape.tile, style: .continuous))
        .accessibilityLabel(title)
    }

    private var prompt: Text {
        Text(title).foregroundStyle(PsytifyPalette.textSecondary)
    }
}

private struct SignIn: View {
    let core: PsytifyCore
    let account: AccountSnapshot
    @State private var mode: SignInMode = .signIn
    @State private var identifier = ""
    @State private var email = ""
    @State private var username = ""
    @State private var password = ""
    @State private var code = ""

    private var canSubmit: Bool {
        canSubmitSignIn(
            mode: mode,
            account: account,
            identifier: identifier,
            email: email,
            passwordChars: UInt32(password.count),
            codeChars: UInt32(code.count)
        )
    }

    var body: some View {
        VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            switch account.step {
            case .form:
                form
            case let .code(sentTo):
                Text("Abbiamo inviato un codice a \(sentTo).").role(PsytifyText.body, PsytifyPalette.textSecondary)
                Field(title: "Codice a 6 cifre", text: $code, keyboard: .numberPad)
                    .onChange(of: code) { _, text in
                        let clean = codeChars(text: text)
                        if clean != text { code = clean }
                        core.dismissSignInError()
                    }
                HStack(spacing: PsytifyLayout.s3) {
                    PillButton(title: "Conferma", enabled: canSubmit) { core.submitCode(code: code) }
                    PillButton(title: "Invia di nuovo", primary: false) { core.resendCode() }
                    PillButton(title: "Indietro", primary: false) { core.cancelSignIn() }
                }
            case .browser:
                Text("In attesa del browser…").role(PsytifyText.body, PsytifyPalette.textSecondary)
                PillButton(title: "Annulla", primary: false) { core.cancelSignIn() }
            }
            if let error = account.error {
                Text(error).role(PsytifyText.secondaryBody, PsytifyScheme.error)
            }
            if account.busy {
                ProgressView().tint(PsytifyPalette.textSecondary)
            }
        }
    }

    @ViewBuilder
    private var form: some View {
        Text(mode == .signIn ? "Accedi a Psytify" : "Crea un account").role(PsytifyText.sectionTitle)
        switch mode {
        case .signIn:
            Field(title: "Email o nome utente", text: $identifier, keyboard: .emailAddress)
        case .signUp:
            Field(title: "Email", text: $email, keyboard: .emailAddress)
            Field(title: "Nome utente", text: $username)
                .onChange(of: username) { _, text in
                    let clean = handleChars(text: text)
                    if clean != text { username = clean }
                }
        }
        Field(title: "Password", text: $password, secure: true)
        HStack(spacing: PsytifyLayout.s3) {
            PillButton(title: mode == .signIn ? "Accedi" : "Crea account", enabled: canSubmit) {
                core.dismissSignInError()
                switch mode {
                case .signIn: core.signIn(identifier: identifier, password: password)
                case .signUp: core.signUp(email: email, username: username, password: password)
                }
            }
            PillButton(title: mode == .signIn ? "Crea un account" : "Ho già un account", primary: false) {
                core.dismissSignInError()
                mode = mode == .signIn ? .signUp : .signIn
            }
        }
    }
}

private struct SignedIn: View {
    let core: PsytifyCore
    let account: AccountSnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            HStack(spacing: PsytifyLayout.s3) {
                CoverImage(url: account.avatarUrl, round: true)
                    .frame(width: 56, height: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text(account.name ?? account.handle ?? "").role(PsytifyText.sectionTitle)
                    if let handle = account.handle {
                        Text("@\(handle)").role(PsytifyText.metadata, PsytifyPalette.textSecondary)
                    }
                }
            }
            PillButton(title: "Esci", symbol: "rectangle.portrait.and.arrow.right", primary: false) {
                core.signOut()
            }
        }
    }
}

private struct ChooseHandle: View {
    let core: PsytifyCore
    let account: AccountSnapshot
    @State private var handle = ""
    @State private var name = ""

    var body: some View {
        VStack(alignment: .leading, spacing: PsytifyLayout.s3) {
            Text("Scegli il tuo nome utente").role(PsytifyText.sectionTitle)
            Field(title: "Nome utente", text: $handle)
                .onChange(of: handle) { _, text in
                    let clean = handleChars(text: text)
                    if clean != text { handle = clean }
                }
            Field(title: "Nome da mostrare", text: $name)
            PillButton(title: "Salva", enabled: !handle.isEmpty && !account.saving) {
                core.saveProfile(handle: handle, displayName: name.isEmpty ? handle : name)
            }
            if let error = account.error {
                Text(error).role(PsytifyText.secondaryBody, PsytifyScheme.error)
            }
        }
    }
}
