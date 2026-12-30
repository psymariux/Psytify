<p align="center">
  <img src="docs/assets/banner.svg" alt="Psytify" width="100%">
</p>

<p align="center">
  <a href="https://github.com/psymariux/Psytify/actions/workflows/ci.yml"><img src="https://github.com/psymariux/Psytify/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/psymariux/Psytify/actions/workflows/security.yml"><img src="https://github.com/psymariux/Psytify/actions/workflows/security.yml/badge.svg" alt="Security"></a>
  <a href="https://github.com/psymariux/Psytify/actions/workflows/codeql.yml"><img src="https://github.com/psymariux/Psytify/actions/workflows/codeql.yml/badge.svg" alt="CodeQL"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-FF8552?labelColor=0B0B0C" alt="License: AGPL-3.0"></a>
  <img src="https://img.shields.io/badge/platforms-Linux%20%C2%B7%20Windows%20%C2%B7%20Android-FF8552?labelColor=0B0B0C" alt="Platforms">
</p>

**Psytify** is a native music player for the desktop and Android, written in Rust. It is built to
stay out of your way: a true-black interface, lossless playback, and a small memory and CPU
footprint even while it plays.

<p align="center">
  <img src="docs/assets/preview.svg" alt="Illustration of the Psytify interface: sidebar, home feed, now-playing panel and player bar" width="100%">
  <br><sub>Illustration of the interface (artwork is generated, not real releases).</sub>
</p>

## Highlights

- **Fast and light.** Native GPU-rendered UI ([GPUI](https://github.com/zed-industries/zed) on the desktop,
  Jetpack Compose on Android), no web view, no Electron.
  It idles at near-zero CPU and avoids per-frame work.
- **Plays everything.** FLAC, WAV, MP3, Ogg Vorbis and AAC/M4A through
  [Symphonia](https://github.com/pdeljanov/Symphonia) and [rodio](https://github.com/RustAudio/rodio),
  with instant seeking while a track is still downloading.
- **One app, three platforms.** Linux (Wayland and X11), Windows 10/11, and Android with a
  layout designed for the phone.
- **Respects the music.** Every track carries its license; downloads are offered only when the
  license allows them, and lossless sources are preferred.
- **Listen together.** *Jam* lets up to 8 people play the same queue, each from their own device.
- **Italian interface for now.** The app's text is in Italian; the code, documentation and project
  conversation are in English.
- **Private by design.** Playlists, likes, follows and play counts live in a local file. The client
  talks to a single backend address and nothing else.

## Features

| | |
|---|---|
| **Home** | Recently added releases, a hero carousel, artists, news you have not seen, popular tracks, mixes and radio — composed on the device |
| **Search** | Catalog search, plus open-licensed music from the Internet Archive |
| **Playback** | Queue, shuffle, repeat, sleep timer, autoplay, quality selection |
| **Lyrics** | Time-synced lyrics in the side panel and in an immersive full-screen view |
| **Video clips** | Optional music video next to the audio (GStreamer), kept in sync with pause and seek |
| **Library** | Local playlists, liked songs, followed artists, saved albums |
| **Downloads** | Save a track at the quality you pick, when its license permits |
| **System integration** | Media keys and desktop widgets via MPRIS on Linux; headphone controls |
| **Account** | Optional in-app sign-in with [Clerk](https://clerk.com): password, email code, GitHub, Google or Discord |
| **Friends** | Profiles, friend requests, what friends are playing, recent listens, top artists, public playlists, mutual friends |
| **Discord** | Rich Presence on desktop: "Listening to Psytify" with track, artist, cover and time |

## Design

Psytify follows **Contemporary Japanese Music Design**: a quiet interface that lets the music be expressive,
built on Japanese editorial minimalism and Swiss grid discipline, with controlled asymmetry and generous
negative space. The logo is *Kaki*, the persimmon the house colour is named after, in headphones with its eyes shut ([`design/assets/brand`](design/assets/brand), see
[`LOGO.md`](design/assets/brand/LOGO.md)). Animations stop under *Reduce motion*, which follows the system
setting by default. The full rules are in the
[Design Constitution](docs/design/PSYTIFY_DESIGN_CONSTITUTION.md); the other design notes are in
[`docs/design`](docs/design).

- **Three intensity levels.** Quiet (settings, search, library), Balanced (home, albums, standard player) and Expressive (full-screen player, Companion): one language at three volumes.
- **A familiar layout, drawn with care (desktop).** Library at the left, page in the middle, player at the foot: covers that light a black window, and a seek line drawn from each song's own sound.
- **One accent, and the covers.** Kaki orange for play, selection and progress; a cover lends a deep shade to the top of its own page, never to settings or forms.
- **Typography.** Geist, with Noto Sans JP for Japanese glyphs.

Keyboard: <kbd>Space</kbd> play/pause · <kbd>←</kbd>/<kbd>→</kbd> seek ±5 s · <kbd>Ctrl</kbd>+<kbd>F</kbd> search.

## Install

> Psytify is a **client**: it needs a compatible backend to browse and play music. See
> [Backend](#backend) and [Configuration](#configuration).

### Linux (any distribution, x86_64)

One command installs the latest release for your user, without `sudo`:

```bash
curl -fsSL https://raw.githubusercontent.com/psymariux/Psytify/main/install.sh | bash
```

[`install.sh`](install.sh) downloads `psytify-vX.Y.Z-linux-x86_64.tar.gz` from the latest
[release](https://github.com/psymariux/Psytify/releases), refuses it unless it matches the release's
`SHA256SUMS.txt`, and installs it under your home: the app in `~/.local/share/psytify`, the `psytify`
command in `~/.local/bin`, the icon and an application-menu entry (Wayland and X11: GNOME, KDE, Niri,
Hyprland, …). It then checks the system libraries the app needs and, if any is missing, prints the
exact install command for your package manager (`xbps-install`, `apt`, `pacman`, `dnf`, `zypper`).

```bash
# a specific version
curl -fsSL https://raw.githubusercontent.com/psymariux/Psytify/main/install.sh | bash -s -- --version v0.8.0
# upgrade: run the one-liner again
# uninstall (your settings in ~/.config/psytify are kept)
curl -fsSL https://raw.githubusercontent.com/psymariux/Psytify/main/install.sh | bash -s -- --uninstall
```

**Requirements.** x86_64 and **glibc 2.35 or newer**: Void Linux (glibc), Debian 12+, Ubuntu 22.04+,
Fedora 36+, Arch, openSUSE Tumbleweed. The build does not run on musl systems (Void Linux musl,
Alpine). There, use a glibc container such as distrobox, or build from source. Psytify draws with **Vulkan**, so
a Vulkan driver for your GPU is needed. The music videos use **GStreamer** with the base, good and libav
plugins. Most desktop installs already have nearly everything; to install it all at once:

| System | Runtime packages |
|---|---|
| Void Linux | `sudo xbps-install -S alsa-lib libxkbcommon libxkbcommon-x11 libxcb wayland vulkan-loader fontconfig freetype gstreamer1 gst-plugins-base1 gst-plugins-good1 gst-libav` plus `mesa-vulkan-radeon`, `mesa-vulkan-intel` or `nvidia` |
| Debian / Ubuntu | `sudo apt install libasound2 libxkbcommon0 libxkbcommon-x11-0 libxcb1 libwayland-client0 libvulkan1 libfontconfig1 libfreetype6 libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 gstreamer1.0-plugins-good gstreamer1.0-libav mesa-vulkan-drivers` |
| Arch Linux | `sudo pacman -S --needed alsa-lib libxkbcommon libxkbcommon-x11 libxcb wayland vulkan-icd-loader fontconfig freetype2 gstreamer gst-plugins-base gst-plugins-good gst-libav` plus `vulkan-radeon`, `vulkan-intel` or `nvidia-utils` |
| Fedora | `sudo dnf install alsa-lib libxkbcommon libxkbcommon-x11 libxcb libwayland-client vulkan-loader fontconfig freetype gstreamer1 gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugin-libav mesa-vulkan-drivers` |
| openSUSE | `sudo zypper install libasound2 libxkbcommon0 libxkbcommon-x11-0 libxcb1 libwayland-client0 libvulkan1 libfontconfig1 libfreetype6 libgstreamer-1_0-0 gstreamer-plugins-base gstreamer-plugins-good gstreamer-plugins-libav` plus `libvulkan_radeon` or `libvulkan_intel` |

<details>
<summary>Install by hand, without the script</summary>

```bash
v=v0.8.0   # the release you want
curl -fLO "https://github.com/psymariux/Psytify/releases/download/$v/psytify-$v-linux-x86_64.tar.gz"
curl -fLO "https://github.com/psymariux/Psytify/releases/download/$v/SHA256SUMS.txt"
sha256sum --check --ignore-missing SHA256SUMS.txt
tar -xzf "psytify-$v-linux-x86_64.tar.gz"
"./psytify-$v-linux-x86_64/psytify"
```

The folder also holds `psytify.desktop` and the hicolor icons for a menu entry.
</details>

### Windows 10/11

Download `Psytify-Setup-vX.Y.Z-x64.exe` from the latest
[release](https://github.com/psymariux/Psytify/releases/latest) and run it. The wizard installs Psytify for
your user only, without administrator rights, in `%LOCALAPPDATA%\Programs\Psytify`. Its first page also
offers an install for all users. You get a Start Menu entry and, if you tick it, a Desktop shortcut.

- **Upgrade:** run the Setup of the newer version (the in-app update banner downloads it for you). It
  closes Psytify if it is open and installs over the old version.
- **Uninstall:** *Settings → Apps → Installed apps → Psytify → Uninstall* (or *Control Panel → Programs*).
  Your settings in `%APPDATA%\psytify` and your downloaded songs are kept.
- The installer is not code-signed yet. If SmartScreen says *Windows protected your PC*, choose
  *More info → Run anyway*. You can check the file first with
  `Get-FileHash .\Psytify-Setup-vX.Y.Z-x64.exe -Algorithm SHA256` against `SHA256SUMS.txt`.

### Arch Linux (native package)

Build and install the package straight from the source tree:

```bash
git clone https://github.com/psymariux/Psytify.git
cd Psytify
scripts/arch-package.sh --install
```

The script builds `psytify-<version>-x86_64.pkg.tar.zst` in `dist/arch/` and also creates a pacman
repository database (`psytify.db`) there, ready to host. The same package is attached to every release.

### Void Linux (native package, draft)

[`packaging/void/template`](packaging/void/template) is a draft `xbps-src` template. Copy it to
`srcpkgs/psytify/` in a [void-packages](https://github.com/void-linux/void-packages) checkout, fill in the
checksum, and run `./xbps-src pkg psytify`. Until it is tested there, the `install.sh` one-liner above is the
supported way on Void (glibc).

### Release files

Every [release](https://github.com/psymariux/Psytify/releases) carries the Linux archive, the Windows Setup,
the Arch package, the Android APK and the unsigned iPhone IPA. It also carries `SHA256SUMS.txt`, covering
all of them, and build-provenance attestations (`gh attestation verify <file> --repo psymariux/Psytify`).

### Android

Download the `.apk` from the latest release and open it on the phone (allow installs from your
browser or file manager). Or build it yourself: see [docs/ANDROID.md](docs/ANDROID.md).

### iPhone (experimental)

A first, minimal SwiftUI app. Each release has an unsigned `psytify-vX.Y.Z-ios-unsigned.ipa` among its
downloads; you sign it on the phone with your own free Apple ID, using AltStore or Sideloadly. See
[ios-app/README.md](ios-app/README.md).

### Build from source

You need the Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (rustup installs
it automatically) and the system libraries below.

| System | Prerequisites |
|---|---|
| Arch Linux | the `depends` of [`desktop/PKGBUILD`](desktop/PKGBUILD) |
| Debian / Ubuntu | `pkg-config libasound2-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig-dev libfreetype-dev libxcb1-dev libx11-xcb-dev libzstd-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev` |
| Windows | Visual Studio Build Tools (MSVC) and the `x86_64-pc-windows-msvc` target |

```bash
cargo build -p psytify --release        # binary in target/release/psytify
cargo build -p psytify --release --no-default-features   # without video clips (no GStreamer needed)
```

## Configuration

The client talks to one backend. The address is resolved in this order:

1. the `PSYTIFY_API_URL` environment variable;
2. `api_base_url` in the configuration file;
3. the default compiled into the binary: `http://127.0.0.1:8080` unless the build sets
   `PSYTIFY_DEFAULT_API_URL` (see [`.env.build.example`](.env.build.example)).

```bash
PSYTIFY_API_URL=http://127.0.0.1:8080 psytify
```

| System | Configuration file |
|---|---|
| Linux | `~/.config/psytify/config.json` |
| Windows | `%APPDATA%\psytify\config.json` |

The file also stores volume, quality, queue, last screen, local playlists and follows. Downloads go
to `<Downloads>/Psytify`.

<details>
<summary><b>Optional sign-in with Clerk</b></summary>

The sign-in form is part of the app and talks to the Clerk Frontend API as a native client. In your
Clerk dashboard enable email, username and password with email-code verification, enable
**Native applications**, and, for GitHub, Google or Discord, allow the redirect URL
`http://127.0.0.1:53682/callback` (port in `oauth_port`). Then set `clerk_issuer` in the
configuration file or the `PSYTIFY_CLERK_ISSUER` environment variable. The Clerk client token is
stored in `session.json` next to the configuration, readable only by your user.

The backend must accept Clerk session tokens for profiles and friends to work; see
[docs/API.md](docs/API.md), section "Profili e amici".

</details>

<details>
<summary><b>Your Spotify library (optional, desktop)</b></summary>

*Settings › Fonti* lets you choose the song and catalog source for Search (**Spotify** by default, working even without
signing in via anonymous web-player queries, or the **server catalog** as the selectable alternative), and optionally
connect your Spotify library (playlists, saved albums, liked songs and most played). It is read-only, and only names
come from Spotify: every song is looked up and played by your own backend, so a song the backend does not have does not
play.

Open [open.spotify.com](https://open.spotify.com) in your browser, sign in, copy the value of the `sp_dc` cookie from
the browser's developer tools, and paste it in Psytify. No developer app or Client ID is required. The cookie (together
with the cached web-player TOTP secret and GraphQL hashes) is kept in `spotify.json` next to the configuration, readable
only by your user, and is never sent to your Psytify backend; *Scollega* deletes it.

</details>

## Backend

Psytify does not ship music and does not include a server. It speaks a small HTTP + JSON API
(catalog, search, signed media links, lyrics, jam rooms) described in
[docs/BACKEND.md](docs/BACKEND.md), so you can run any compatible service. The client only ever
opens connections to that one address: audio, video and cover art all come through it.

> **Content and rights.** Psytify is a player. Whoever operates a backend is responsible for the
> content it serves and must hold the rights to distribute it.

## Architecture

The logic lives in `psytify-core`, a UI-free actor: frontends send it commands and draw the snapshots it
publishes. The desktop (`desktop/`, package `psytify`) draws them with GPUI; the Android app
(`android-app/`, Kotlin and Jetpack Compose) draws them through the UniFFI bridge in `mobile/`.

```mermaid
flowchart LR
    GPUI["desktop/ (GPUI views)"] -- commands --> CORE["core/ (domain reducers)"]
    KOTLIN["android-app/ (Compose, via mobile/)"] -- commands --> CORE
    CORE -- snapshots --> GPUI
    CORE -- snapshots --> KOTLIN
    CORE -- effects --> API["api/ (HTTP client)"]
    CORE -- effects --> PLAYER["player/ (queue, decoder, rodio)"]
    API -- signed links --> STREAM["player/stream.rs (ranged buffering)"]
    STREAM --> PLAYER
    CORE <-- load / save --> CONFIG["config/ (settings, local taste)"]
```

| Path | What lives there |
|---|---|
| `desktop/` | `psytify`: the desktop on GPUI. Window, pages, Material components on m3 tokens, side panel (queue, lyrics, video), immersive view |
| `core/src/player/` | Queue (shuffle, repeat), playback state, ranged streaming buffer, Symphonia decoder |
| `core/src/api/` | HTTP client, models, signed-URL renewal |
| `core/src/config/` | Settings and local taste: follows, saved albums, play counts, mixes |
| `core/` | `psytify-core`: the UI-free logic shared by the frontends (API client, playback, configuration, shared state) |
| `design/` | `psytify-design`: m3 design tokens, brand marks and fonts as plain data, with the tools and assets |
| `mobile/` | `psytify-mobile`: the UniFFI bridge between the core and the Android app (snapshots pushed to a listener, page models, media session) |
| `android-app/` | The Android app: Kotlin and Jetpack Compose on top of the core through `mobile/` |
| `docs/` | [Backend contract](docs/BACKEND.md), [visual style](docs/STYLE.md), [Android guide](docs/ANDROID.md), [brand kit](docs/brand/BRANDKIT.md), [design tokens and art direction](docs/design/) |

## Development

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Handy switches:

| Variable | Effect |
|---|---|
| `PSYTIFY_API_URL` | Backend address for this run |
| `PSYTIFY_DEFAULT_API_URL` | *Compile time:* backend baked into a distribution build |
| `PSYTIFY_DEFAULT_CLERK_ISSUER` | *Compile time:* Clerk Frontend API baked into a distribution build |
| `PSYTIFY_DEFAULT_DISCORD_APP_ID` | *Compile time:* Discord Application ID for Rich Presence (set `discord_app_id` at run time instead) |

The interface is documented in the [Design Constitution](docs/design/PSYTIFY_DESIGN_CONSTITUTION.md). Colours
and sizes come only from the design tokens (`design/`, read by `desktop/src/theme.rs` and the generated
`PsytifyTokens.kt`).

Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request — including the performance
rules, which are part of the review.

## Contributing

Issues and pull requests are welcome. Please open an issue first for anything bigger than a small
fix, so the direction can be agreed before you invest time. Be kind: the project follows the
[Code of Conduct](CODE_OF_CONDUCT.md). Security problems go through
[private reporting](SECURITY.md), not public issues.

## License

Psytify is free software under the [GNU Affero General Public License v3.0](LICENSE).

The interface uses the Geist and Geist Mono typefaces under the SIL Open Font License 1.1 ([Geist](design/assets/fonts/Geist-OFL.txt)). Psytify is built on
[GPUI](https://github.com/zed-industries/zed), [Jetpack Compose](https://developer.android.com/compose), [rodio](https://github.com/RustAudio/rodio),
[Symphonia](https://github.com/pdeljanov/Symphonia), [Tokio](https://tokio.rs) and
[reqwest](https://github.com/seanmonstar/reqwest) — thank you to their authors.

---
<sub>The interface takes inspiration from [SimpMusic](https://github.com/maxrave-dev/SimpMusic).</sub>

