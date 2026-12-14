import UIKit
import SwiftUI

/// Profilo: the account, as a system `Form`. Signed out, «Accedi a Psytify» (email or username and password,
/// the email code, or a new account, chosen with a segmented picker); signed in, who you are and «Esci». The
/// providers' sign-in through the browser, friends, jam and settings are not in this first version.
struct ProfileScreen: View {
    @EnvironmentObject private var store: CoreStore

    var body: some View {
        if store.core != nil, let account = store.account, account.state == .signedIn, !account.needsProfile, let handle = account.handle {
            PageList(route: .profile(handle: handle))
                .navigationTitle("Profilo")
                .navigationBarTitleDisplayMode(.large)
        } else {
            Form {
                content
                Section {
                    Text("Accesso con Google, GitHub e Discord, amici, jam, scaricati e impostazioni.")
                        .role(PsytifyText.secondaryBody, PsytifyPalette.textSecondary)
                        .listRowBackground(PsytifyScheme.surfaceContainer)
                } header: {
                    Text("Presto disponibile")
                }
            }
            .scrollContentBackground(.hidden)
            .scrollDismissesKeyboard(.interactively)
            .background(PsytifyPalette.background)
            .navigationTitle("Profilo")
            .navigationBarTitleDisplayMode(.large)
        }
    }

    @ViewBuilder
    private var content: some View {
        if let core = store.core, let account = store.account {
            switch account.state {
            case .unavailable:
                Section {
                    Text("L'accesso non è configurato in questa versione dell'app.")
                        .role(PsytifyText.body, PsytifyPalette.textSecondary)
                        .listRowBackground(PsytifyScheme.surfaceContainer)
                }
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
            Section {
                ProgressView().tint(PsytifyPalette.textSecondary).frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
            }
        }
    }
}

/// A text field of the form: the placeholder is the label.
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
        .frame(minHeight: PsytifyLayout.controlLarge)
        .accessibilityLabel(title)
        .listRowBackground(PsytifyScheme.surfaceContainer)
    }

    private var prompt: Text {
        Text(title).foregroundStyle(PsytifyPalette.textSecondary)
    }
}

/// A full-width button row of the form.
private struct FormButton: View {
    let title: String
    var color: Color = PsytifyPalette.accentWarm
    var role: ButtonRole?
    var enabled = true
    let action: () -> Void

    var body: some View {
        Button(role: role, action: action) {
            Text(title)
                .role(PsytifyText.trackTitle, color)
                .frame(maxWidth: .infinity, minHeight: PsytifyLayout.controlLarge)
        }
        .disabled(!enabled)
        .listRowBackground(PsytifyScheme.surfaceContainer)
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
        switch account.step {
        case .form:
            form
        case let .code(sentTo):
            Section {
                Field(title: "Codice a 6 cifre", text: $code, keyboard: .numberPad)
                    .onChange(of: code) { _, text in
                        let clean = codeChars(text: text)
                        if clean != text { code = clean }
                        core.dismissSignInError()
                    }
            } header: {
                Text("Abbiamo inviato un codice a \(sentTo).").textCase(nil)
            } footer: {
                status
            }
            Section {
                FormButton(title: "Conferma", enabled: canSubmit) { core.submitCode(code: code) }
                FormButton(title: "Invia di nuovo", color: PsytifyPalette.textPrimary) { core.resendCode() }
                FormButton(title: "Indietro", color: PsytifyPalette.textSecondary) { core.cancelSignIn() }
            }
        case .browser:
            Section {
                Text("In attesa del browser…").role(PsytifyText.body, PsytifyPalette.textSecondary)
                    .listRowBackground(PsytifyScheme.surfaceContainer)
                FormButton(title: "Annulla", color: PsytifyPalette.textSecondary) { core.cancelSignIn() }
            } footer: {
                status
            }
        }
    }

    @ViewBuilder
    private var status: some View {
        if let error = account.error {
            Text(error).role(PsytifyText.secondaryBody, PsytifyScheme.error)
        } else if account.busy {
            ProgressView().tint(PsytifyPalette.textSecondary)
        }
    }

    @ViewBuilder
    private var form: some View {
        Section {
            Picker("Modalità", selection: $mode) {
                Text("Accedi").tag(SignInMode.signIn)
                Text("Crea account").tag(SignInMode.signUp)
            }
            .pickerStyle(.segmented)
            .listRowBackground(Color.clear)
            .listRowInsets(EdgeInsets())
            .onChange(of: mode) { _, _ in core.dismissSignInError() }
        }
        Section {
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
        } header: {
            Text(mode == .signIn ? "Accedi a Psytify" : "Crea un account").textCase(nil)
        } footer: {
            status
        }
        Section {
            FormButton(title: mode == .signIn ? "Accedi" : "Crea account", enabled: canSubmit) {
                core.dismissSignInError()
                switch mode {
                case .signIn: core.signIn(identifier: identifier, password: password)
                case .signUp: core.signUp(email: email, username: username, password: password)
                }
            }
        }
    }
}

private struct SignedIn: View {
    let core: PsytifyCore
    let account: AccountSnapshot
    @State private var confirming = false

    var body: some View {
        Section {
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
            .accessibilityElement(children: .combine)
            .listRowBackground(PsytifyScheme.surfaceContainer)
        }
        Section {
            FormButton(title: "Esci", color: PsytifyScheme.error, role: .destructive) { confirming = true }
                .confirmationDialog("Uscire da Psytify?", isPresented: $confirming, titleVisibility: .visible) {
                    Button("Esci", role: .destructive) { core.signOut() }
                    Button("Annulla", role: .cancel) {}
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
        Section {
            Field(title: "Nome utente", text: $handle)
                .onChange(of: handle) { _, text in
                    let clean = handleChars(text: text)
                    if clean != text { handle = clean }
                }
            Field(title: "Nome da mostrare", text: $name)
        } header: {
            Text("Scegli il tuo nome utente").textCase(nil)
        } footer: {
            if let error = account.error {
                Text(error).role(PsytifyText.secondaryBody, PsytifyScheme.error)
            }
        }
        Section {
            FormButton(title: "Salva", enabled: !handle.isEmpty && !account.saving) {
                core.saveProfile(handle: handle, displayName: name.isEmpty ? handle : name)
            }
        }
    }
}
