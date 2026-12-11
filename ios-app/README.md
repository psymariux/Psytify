# Psytify for iPhone

The first, minimal iPhone app: SwiftUI (iOS 17 or later), the Moonlit look of D-017 (near-black canvas, Geist,
soft shapes, no glows), and the same Rust core as the Android app, through UniFFI.

Bundle id `dev.psytify.app`, display name «Psytify». The interface is in Italian, like the Android app.

## What is in it

The shell is made of system components: the system tab bar, navigation stacks with large titles and the back
swipe, lists with swipe actions and context menus, `.searchable`, a `Form`, a sheet for the player. The look
(tint, tokens, Geist) is Moonlit; dark is forced.

| Screen | State |
|---|---|
| Home | Works as the core builds it: the newest release as a hero, «Riprendi», the other shelves; pull to refresh |
| Cerca | Works: the field and the core's search page (past searches, results, filters) |
| Libreria | Works: the core's library page (liked songs, playlists, filters), and album, artist and playlist pages |
| Profilo | Sign in with email or username and password, the email code, sign up, choose a username, sign out |
| Mini player and player | Mini player above the tab bar; sheet with cover, title, artist, a system slider as seek line, heart, shuffle, previous, play pill, next, repeat |
| Lock screen and headphones | Title, artist and position are shown; the buttons go to the core |

Not in this version (shown as «Presto disponibile», or left out): sign-in through Google, GitHub or Discord,
friends and jam, downloads, settings, lyrics, the video clip, the queue, importing a
playlist.

The audio is played by the core itself (rodio and cpal, as on Android, which does not use Media3 for the sound
either): the app has no `AVPlayer`. It only keeps the audio session in the `playback` category, with the
`audio` background mode, so the music goes on with the screen locked.

## Where things are

- `Psytify/`: the Swift sources. `Core/` holds the bridge to the core (`CoreStore`), the open pages
  (`PageModel`), the covers and the lock screen. `UI/` holds the screens. `Design/` holds the generated tokens
  (`PsytifyIdentity.swift`), the font roles and a few components.
- `project.yml`: the Xcode project, for XcodeGen. No `.xcodeproj` is committed.
- `Psytify/Design/PsytifyIdentity.swift` and `Assets.xcassets/LaunchBackground.colorset` are **generated** from
  `design/src/identity` by `cargo run -p psytify-mobile-gen --bin swift-tokens`; a test in `mobile/gen` fails
  when they are stale. Screens read colours, radii, sizes and type roles from there and never write a hex value.
- `Assets.xcassets/AppIcon.appiconset/icon-1024.png` comes from the Kiku logo with
  `python3 -I design/tools/ios_icon.py` (a square, full-bleed tile: iOS rounds it, and it has no alpha channel).
- `Generated/` (not committed): the Rust static library and the Swift bindings, from `scripts/ios-rust.sh`.

## Build it

The package is built by GitHub Actions, on a macOS runner: the workflow **iOS** (`.github/workflows/ios.yml`).
It runs on a push to `main` or `feat/ios-app` that touches the app or the core, and by hand from the Actions
tab (*Run workflow*). The app's default backend is the `PSYTIFY_DEFAULT_API_URL` secret, the same one the
Android and desktop releases use; the optional field *api_url* of a manual run replaces it. The result is the artifact **psytify-ios-unsigned**, one file,
`Psytify-unsigned.ipa`, kept for 14 days. For a `vX.Y.Z` tag the **Release** workflow runs it too and attaches
the package to the release as `psytify-vX.Y.Z-ios-unsigned.ipa`, next to the APK and the desktop builds.

On a Mac with Xcode 16 or later, Rust and XcodeGen (`brew install xcodegen`):

```sh
rustup target add aarch64-apple-ios
scripts/ios-rust.sh   # the static library and the Swift bindings, into ios-app/Generated/
scripts/ios-ipa.sh    # XcodeGen, `xcodebuild archive` without signing, ios-app/build/Psytify-unsigned.ipa
```

The package has **no signature and no provisioning profile**: no signing secret exists anywhere in the project.
It does not install by itself; AltStore or Sideloadly sign it first.

## Put it on the phone (AltStore or Sideloadly)

You need a free Apple ID: no paid developer account.

1. Download `psytify-vX.Y.Z-ios-unsigned.ipa` from the latest release, or, for a build between releases, the
   artifact **psytify-ios-unsigned** from a run in the Actions tab (unzip it: inside is `Psytify-unsigned.ipa`).
2. **Sideloadly**: connect the iPhone by cable, open Sideloadly, drag the `.ipa` in, type your Apple ID and press
   *Start*. The first time, on the phone: *Settings, General, VPN & Device Management*, trust your Apple ID.
   iOS 16 or later also needs *Developer Mode* (*Settings, Privacy & Security*).
3. **AltStore**: install AltServer on a Mac or a PC, install AltStore on the phone from it, then open AltStore on
   the phone, *My Apps*, `+`, and pick the `.ipa` (from Files). AltStore can refresh the app by itself when the
   phone and the computer are on the same Wi-Fi.

### The seven days

An app signed with a free Apple ID expires after **7 days**: it stops opening until it is signed again, and
only **3 apps** with a free ID can be installed at once. Refresh it before the week ends: AltStore does it in
the background if AltServer is running, or install the same `.ipa` again with Sideloadly. The app's data
(login, library) stays when you refresh; it goes only if you delete the app.

## What was and was not checked

See D-028 in `docs/design/design-decisions.md`: the app was compiled by CI; nobody ran it on a phone or in a
simulator, so nothing about how it looks or sounds has been seen yet.
