#!/usr/bin/env bash
#
# Psytify installer for Linux (x86_64, glibc >= 2.35).
#
#   curl -fsSL https://raw.githubusercontent.com/psymariux/Psytify/main/install.sh | bash
#   curl -fsSL https://raw.githubusercontent.com/psymariux/Psytify/main/install.sh | bash -s -- --version v0.8.0
#   curl -fsSL https://raw.githubusercontent.com/psymariux/Psytify/main/install.sh | bash -s -- --uninstall
#
# Installs the latest release (or the one given with --version) for the current user, without sudo:
#
#   ~/.local/share/psytify/                           the app: binary, licences, VERSION
#   ~/.local/bin/psytify                              a symlink to the binary
#   ~/.local/share/icons/hicolor/*/apps/psytify.*     the icons
#   ~/.local/share/applications/psytify.desktop       the menu entry (Wayland and X11)
#
# (~/.local/share is $XDG_DATA_HOME when that is set.) The archive is verified against the release's SHA256SUMS.txt
# before anything is installed; a file that does not match is never installed. Running the script again upgrades
# in place. The app's own data (~/.config/psytify, ~/.cache/psytify) is never touched, not even by --uninstall.
#
# Nothing below runs until the last line (`main "$@"`): a download cut halfway through executes nothing.

set -euo pipefail

REPO="${PSYTIFY_REPO:-psymariux/Psytify}"
MIN_GLIBC="2.35"

ACTION="install"
WANT_TAG=""
FROM_DIR=""
FORCE=0
TMP_DIR=""
STAGED=""

# Paths. ~/.local/bin is fixed (the XDG base-directory spec names no variable for it).
DATA_HOME="${XDG_DATA_HOME:-}"
case "$DATA_HOME" in /*) ;; *) DATA_HOME="$HOME/.local/share" ;; esac
APP_DIR="$DATA_HOME/psytify"
BIN_DIR="$HOME/.local/bin"
BIN_LINK="$BIN_DIR/psytify"
ICON_ROOT="$DATA_HOME/icons/hicolor"
APPS_DIR="$DATA_HOME/applications"
DESKTOP_FILE="$APPS_DIR/psytify.desktop"
# Proof that APP_DIR was made by this script: without it nothing there is replaced or removed.
MARKER_NAME=".installed-by-psytify-install.sh"
# The key that marks the desktop entry as ours.
DESKTOP_MARK="X-Psytify-Installer=install.sh"
ICON_FILES=("scalable/apps/psytify.svg" "256x256/apps/psytify.png" "512x512/apps/psytify.png")

# --- output -------------------------------------------------------------------------------------------------------

if [ -t 2 ] && [ -z "${NO_COLOR:-}" ]; then
  BOLD=$'\033[1m' RED=$'\033[31m' YELLOW=$'\033[33m' GREEN=$'\033[32m' RESET=$'\033[0m'
else
  BOLD="" RED="" YELLOW="" GREEN="" RESET=""
fi

info() { printf '%s==>%s %s\n' "$BOLD" "$RESET" "$*" >&2; }
note() { printf '    %s\n' "$@" >&2; }
warn() { printf '%sWarning:%s %s\n' "$YELLOW$BOLD" "$RESET" "$*" >&2; }
die() {
  printf '%sError:%s %s\n' "$RED$BOLD" "$RESET" "$*" >&2
  exit 1
}

usage() {
  cat <<EOF
Psytify installer for Linux (x86_64, glibc >= ${MIN_GLIBC}).

Usage: install.sh [options]
       curl -fsSL https://raw.githubusercontent.com/${REPO}/main/install.sh | bash -s -- [options]

Options:
  --version vX.Y.Z   install this release instead of the latest one
  --uninstall        remove Psytify (your settings in ~/.config/psytify are kept)
  --force            reinstall even if this version is already installed; install even
                     where the checks say the build will not run (musl, old glibc, root)
  --from-dir DIR     install from a folder that holds the release files
                     (psytify-vX.Y.Z-linux-x86_64.tar.gz and SHA256SUMS.txt), offline
  -h, --help         show this help

Environment:
  GITHUB_TOKEN       used for the GitHub API lookup of the latest release (rate limits)
  XDG_DATA_HOME      where the app, icons and menu entry go (default ~/.local/share)
EOF
}

# --- helpers ------------------------------------------------------------------------------------------------------

have() { command -v "$1" >/dev/null 2>&1; }

cleanup() {
  if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
    rm -rf -- "$TMP_DIR"
  fi
  # A copy interrupted halfway: the installed version (if any) is still in place.
  if [ -n "$STAGED" ] && [ -d "$STAGED" ]; then
    rm -rf -- "$STAGED"
  fi
}

# version_ge A B: A >= B, dotted numbers.
version_ge() {
  [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | sed -n 1p)" = "$2" ]
}

valid_tag() {
  [[ $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$ ]]
}

sha256_of() {
  if have sha256sum; then
    sha256sum -- "$1" | awk '{ print $1 }'
  elif have shasum; then
    shasum -a 256 -- "$1" | awk '{ print $1 }'
  else
    openssl dgst -sha256 -r "$1" | awk '{ print $1 }'
  fi
}

# fetch URL FILE [quiet]: download over HTTPS only, with retries.
fetch() {
  local url=$1 out=$2 quiet=${3:-}
  if have curl; then
    local progress=(--progress-bar)
    if [ -n "$quiet" ] || [ ! -t 2 ]; then progress=(--silent --show-error); fi
    curl --fail --location --proto '=https' --tlsv1.2 --retry 3 --retry-delay 2 --connect-timeout 20 \
      "${progress[@]}" --output "$out" "$url"
  else
    wget --quiet --https-only --tries=3 --output-document="$out" "$url"
  fi
}

# The GitHub API answer on stdout.
fetch_api() {
  local url=$1
  local headers=(-H "Accept: application/vnd.github+json" -H "X-GitHub-Api-Version: 2022-11-28")
  if [ -n "${GITHUB_TOKEN:-}" ]; then headers+=(-H "Authorization: Bearer ${GITHUB_TOKEN}"); fi
  if have curl; then
    curl --fail --silent --location --proto '=https' --tlsv1.2 --retry 2 --connect-timeout 20 "${headers[@]}" "$url"
  else
    local wget_headers=() h
    for h in "${headers[@]}"; do
      if [ "$h" != "-H" ]; then wget_headers+=("--header=$h"); fi
    done
    wget --quiet --https-only --output-document=- "${wget_headers[@]}" "$url"
  fi
}

# --- arguments ----------------------------------------------------------------------------------------------------

parse_args() {
  while [ $# -gt 0 ]; do
    case "$1" in
      --version)
        [ $# -ge 2 ] || die "--version needs a value, for example --version v0.8.0"
        WANT_TAG=$2
        shift 2
        ;;
      --version=*)
        WANT_TAG=${1#*=}
        shift
        ;;
      --from-dir)
        [ $# -ge 2 ] || die "--from-dir needs a folder"
        FROM_DIR=$2
        shift 2
        ;;
      --from-dir=*)
        FROM_DIR=${1#*=}
        shift
        ;;
      --uninstall) ACTION="uninstall" && shift ;;
      --force) FORCE=1 && shift ;;
      -h | --help)
        usage
        exit 0
        ;;
      *) die "unknown option: $1 (see --help)" ;;
    esac
  done
  if [ -n "$WANT_TAG" ]; then
    case "$WANT_TAG" in v*) ;; *) WANT_TAG="v$WANT_TAG" ;; esac
    valid_tag "$WANT_TAG" || die "not a release version: $WANT_TAG (expected vX.Y.Z, for example v0.8.0)"
  fi
}

# --- system checks ------------------------------------------------------------------------------------------------

LIBC="unknown"
GLIBC_VERSION=""
PKG=""
SUDO="sudo"

check_user() {
  if [ "$(id -u)" -eq 0 ]; then
    if [ "$FORCE" = 1 ]; then
      warn "running as root: Psytify will be installed for root only, under $HOME."
    else
      die "do not run this script as root or with sudo: Psytify installs for your own user. (--force overrides.)"
    fi
  fi
}

detect_libc() {
  local out=""
  if out=$(getconf GNU_LIBC_VERSION 2>/dev/null) && [ -n "$out" ]; then
    LIBC="glibc"
    GLIBC_VERSION=${out##* }
  elif compgen -G '/lib/ld-musl-*.so.1' >/dev/null; then
    LIBC="musl"
  else
    out=$(ldd --version 2>&1 || true)
    case "$out" in
      *musl*) LIBC="musl" ;;
      *GLIBC* | *"GNU libc"*)
        LIBC="glibc"
        GLIBC_VERSION=$(printf '%s\n' "$out" | sed -n '1s/.* \([0-9][0-9]*\.[0-9][0-9]*\)$/\1/p')
        ;;
    esac
  fi
}

check_platform() {
  local os arch
  os=$(uname -s)
  [ "$os" = "Linux" ] || die "this installer is for Linux (found $os). On Windows use the Setup installer: https://github.com/${REPO}/releases/latest"
  arch=$(uname -m)
  case "$arch" in
    x86_64 | amd64) ;;
    *)
      die "unsupported architecture: $arch. Psytify publishes Linux builds for x86_64 only; on $arch build it from source: https://github.com/${REPO}#build-from-source"
      ;;
  esac

  detect_libc
  case "$LIBC" in
    musl)
      warn "this system uses the musl C library (Void Linux musl, Alpine, ...)."
      note "The Psytify Linux build is linked against glibc (>= ${MIN_GLIBC}) and does not start on musl."
      note "Options: the glibc flavour of Void Linux; a glibc container (for example distrobox with a"
      note "Debian or Void-glibc image) with Psytify installed inside it; or building it from source."
      [ "$FORCE" = 1 ] || die "stopping here. Re-run with --force to install anyway."
      ;;
    glibc)
      if [ -n "$GLIBC_VERSION" ] && ! version_ge "$GLIBC_VERSION" "$MIN_GLIBC"; then
        warn "this system has glibc ${GLIBC_VERSION}; Psytify needs glibc ${MIN_GLIBC} or newer."
        [ "$FORCE" = 1 ] || die "stopping here: the binary would fail with 'GLIBC_${MIN_GLIBC} not found'. (--force overrides.)"
      fi
      ;;
    *) warn "could not tell which C library this system uses; Psytify needs glibc ${MIN_GLIBC} or newer." ;;
  esac
}

detect_pkg_manager() {
  local candidate
  for candidate in xbps-install apt-get pacman dnf zypper; do
    if have "$candidate"; then
      PKG=$candidate
      break
    fi
  done
  if ! have sudo && have doas; then SUDO="doas"; fi
}

check_tools() {
  local tool missing=()
  for tool in tar gzip mktemp awk sed sort; do
    have "$tool" || missing+=("$tool")
  done
  if [ -z "$FROM_DIR" ] && ! have curl && ! have wget; then missing+=("curl"); fi
  if ! have sha256sum && ! have shasum && ! have openssl; then missing+=("sha256sum (coreutils)"); fi
  [ ${#missing[@]} -eq 0 ] || die "missing tools: ${missing[*]}"
}

# pick VOID DEBIAN ARCH FEDORA OPENSUSE: the package name for this system's package manager.
pick() {
  case "$PKG" in
    xbps-install) printf '%s\n' "$1" ;;
    apt-get) printf '%s\n' "$2" ;;
    pacman) printf '%s\n' "$3" ;;
    dnf) printf '%s\n' "$4" ;;
    zypper) printf '%s\n' "$5" ;;
  esac
}

install_command() {
  case "$PKG" in
    xbps-install) printf '%s xbps-install -S %s\n' "$SUDO" "$*" ;;
    apt-get) printf '%s apt install %s\n' "$SUDO" "$*" ;;
    pacman) printf '%s pacman -S --needed %s\n' "$SUDO" "$*" ;;
    dnf) printf '%s dnf install %s\n' "$SUDO" "$*" ;;
    zypper) printf '%s zypper install %s\n' "$SUDO" "$*" ;;
  esac
}

# The package that ships a shared library (soname), empty if unknown.
package_for_library() {
  local lib=$1 suse
  case "$lib" in
    libasound.so.*) pick alsa-lib libasound2 alsa-lib alsa-lib libasound2 ;;
    libxkbcommon-x11.so.*) pick libxkbcommon-x11 libxkbcommon-x11-0 libxkbcommon-x11 libxkbcommon-x11 libxkbcommon-x11-0 ;;
    libxkbcommon.so.*) pick libxkbcommon libxkbcommon0 libxkbcommon libxkbcommon libxkbcommon0 ;;
    libxcb.so.*) pick libxcb libxcb1 libxcb libxcb libxcb1 ;;
    libX11-xcb.so.*) pick libX11 libx11-xcb1 libx11 libX11-xcb libX11-xcb1 ;;
    libX11.so.*) pick libX11 libx11-6 libx11 libX11 libX11-6 ;;
    libwayland-client.so.*) pick wayland libwayland-client0 wayland libwayland-client libwayland-client0 ;;
    libvulkan.so.*) pick vulkan-loader libvulkan1 vulkan-icd-loader vulkan-loader libvulkan1 ;;
    libfontconfig.so.*) pick fontconfig libfontconfig1 fontconfig fontconfig libfontconfig1 ;;
    libfreetype.so.*) pick freetype libfreetype6 freetype2 freetype libfreetype6 ;;
    libzstd.so.*) pick libzstd libzstd1 zstd libzstd libzstd1 ;;
    libgcc_s.so.*) pick libgcc libgcc-s1 gcc-libs libgcc libgcc_s1 ;;
    libstdc++.so.*) pick libstdc++ libstdc++6 gcc-libs libstdc++ libstdc++6 ;;
    libglib-2.0.so.* | libgobject-2.0.so.*)
      suse=${lib%%.so*}
      suse="${suse//./_}-0"
      pick glib libglib2.0-0 glib2 glib2 "$suse"
      ;;
    libgstreamer-1.0.so.* | libgstbase-1.0.so.*)
      pick gstreamer1 libgstreamer1.0-0 gstreamer gstreamer1 libgstreamer-1_0-0
      ;;
    libgst*-1.0.so.*)
      # The other GStreamer libraries (app, video, audio, pbutils, ...) come with the base plugins. On openSUSE
      # each has its own package: libgstapp-1.0.so.0 is in libgstapp-1_0-0.
      suse=${lib%%.so*}
      suse="${suse//./_}-0"
      pick gst-plugins-base1 libgstreamer-plugins-base1.0-0 gst-plugins-base-libs gstreamer1-plugins-base "$suse"
      ;;
  esac
}

MISSING_LIBS=()
MISSING_PKGS=()
OPTIONAL_NOTES=()

# The shared libraries the binary cannot find, read from the dynamic loader itself (ldd), and the packages that
# provide them.
check_libraries() {
  local bin=$1 out line lib pkg
  MISSING_LIBS=()
  MISSING_PKGS=()
  if [ "$LIBC" = "musl" ]; then return 0; fi
  if ! have ldd; then
    warn "ldd not found: the system libraries were not checked."
    return 0
  fi
  out=$(ldd "$bin" 2>&1 || true)
  case "$out" in
    *"version \`GLIBC_"*"not found"*) warn "the dynamic loader reports a glibc too old for this build:" && note "$out" ;;
  esac
  declare -A seen_lib=() seen_pkg=()
  while IFS= read -r line; do
    case "$line" in
      *"=> not found"*)
        lib=$(printf '%s\n' "$line" | awk '{ print $1 }')
        [ -n "${seen_lib[$lib]:-}" ] && continue
        seen_lib[$lib]=1
        MISSING_LIBS+=("$lib")
        pkg=$(package_for_library "$lib")
        if [ -n "$pkg" ] && [ -z "${seen_pkg[$pkg]:-}" ]; then
          seen_pkg[$pkg]=1
          MISSING_PKGS+=("$pkg")
        fi
        ;;
    esac
  done <<<"$out"
}

# Not linked, loaded at run time: the GStreamer plugins for the music videos and a Vulkan driver for drawing. Only
# advice: the app starts without the plugins (no videos) but not without a Vulkan driver.
check_runtime_extras() {
  OPTIONAL_NOTES=()
  [ "$LIBC" = "musl" ] && return 0
  local dirs=(/usr/lib/x86_64-linux-gnu/gstreamer-1.0 /usr/lib64/gstreamer-1.0 /usr/lib/gstreamer-1.0)
  local want=() d found plugin
  # plugin file -> package group: playback/app (base), isomp4 + soup (good), libav.
  for plugin in playback:base app:base isomp4:good soup:good libav:libav; do
    found=0
    for d in "${dirs[@]}"; do
      if [ -e "$d/libgst${plugin%%:*}.so" ]; then
        found=1
        break
      fi
    done
    [ "$found" = 1 ] && continue
    case "${plugin##*:}" in
      base) want+=("$(pick gst-plugins-base1 gstreamer1.0-plugins-base gst-plugins-base gstreamer1-plugins-base gstreamer-plugins-base)") ;;
      good) want+=("$(pick gst-plugins-good1 gstreamer1.0-plugins-good gst-plugins-good gstreamer1-plugins-good gstreamer-plugins-good)") ;;
      libav) want+=("$(pick gst-libav gstreamer1.0-libav gst-libav gstreamer1-plugin-libav gstreamer-plugins-libav)") ;;
    esac
  done
  if [ ${#want[@]} -gt 0 ]; then
    local unique
    unique=$(printf '%s\n' "${want[@]}" | awk 'NF && !seen[$0]++' | tr '\n' ' ')
    unique=${unique% }
    if [ -n "$PKG" ] && [ -n "$unique" ]; then
      OPTIONAL_NOTES+=("Music videos need GStreamer plugins that were not found: $(install_command "$unique")")
    else
      OPTIONAL_NOTES+=("Music videos need the GStreamer base, good and libav plugins, which were not found.")
    fi
  fi

  local icd=0
  for d in /usr/share/vulkan/icd.d /etc/vulkan/icd.d /usr/local/share/vulkan/icd.d "$DATA_HOME/vulkan/icd.d"; do
    if compgen -G "$d/*.json" >/dev/null; then
      icd=1
      break
    fi
  done
  if [ "$icd" = 0 ]; then
    local drivers
    drivers=$(pick "mesa-vulkan-radeon or mesa-vulkan-intel (NVIDIA: nvidia)" "mesa-vulkan-drivers" \
      "vulkan-radeon or vulkan-intel (NVIDIA: nvidia-utils)" "mesa-vulkan-drivers" "libvulkan_radeon or libvulkan_intel")
    OPTIONAL_NOTES+=("No Vulkan driver was found; Psytify draws with Vulkan and needs one for your GPU${drivers:+: $drivers}.")
  fi
}

report_dependencies() {
  if [ ${#MISSING_LIBS[@]} -gt 0 ]; then
    warn "Psytify will not start until these system libraries are installed: ${MISSING_LIBS[*]}"
    if [ -n "$PKG" ] && [ ${#MISSING_PKGS[@]} -gt 0 ]; then
      note "Install them with:" "  $(install_command "${MISSING_PKGS[*]}")"
      if [ ${#MISSING_PKGS[@]} -lt ${#MISSING_LIBS[@]} ]; then
        note "Some libraries have no known package here: search your package manager for their file names."
      fi
    else
      note "Install the packages of your distribution that provide them."
    fi
  fi
  local line
  for line in ${OPTIONAL_NOTES[@]+"${OPTIONAL_NOTES[@]}"}; do
    warn "$line"
  done
}

check_path() {
  local first
  case ":${PATH:-}:" in
    *":$BIN_DIR:"* | *":$BIN_DIR/:"*)
      first=$(type -P psytify 2>/dev/null || true)
      if [ -n "$first" ] && [ "$first" != "$BIN_LINK" ]; then
        warn "another psytify comes first in your PATH: $first (the command runs that one, not this install)."
      fi
      return 0
      ;;
  esac
  local shell_name
  shell_name=$(basename "${SHELL:-bash}")
  warn "$BIN_DIR is not in your PATH: the menu entry works, but typing 'psytify' in a terminal will not."
  note "Add it, then open a new terminal:"
  case "$shell_name" in
    zsh) note "  echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ${ZDOTDIR:-~}/.zshrc" ;;
    fish) note "  fish_add_path ~/.local/bin" ;;
    *) note "  echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.bashrc" ;;
  esac
  note "(bash: ~/.bashrc, zsh: ~/.zshrc, fish: fish_add_path ~/.local/bin)"
}

# --- release lookup and download ----------------------------------------------------------------------------------

asset_name() { printf 'psytify-%s-linux-x86_64.tar.gz\n' "$1"; }

latest_tag() {
  local json="" tag="" url=""
  json=$(fetch_api "https://api.github.com/repos/${REPO}/releases/latest") || json=""
  tag=$(printf '%s\n' "$json" | sed -n 's/^[[:space:]]*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed -n 1p)
  if [ -z "$tag" ] && have curl; then
    # Without the API (rate limit): the web page redirects to .../releases/tag/<tag>.
    url=$(curl --fail --silent --location --proto '=https' --tlsv1.2 --head --output /dev/null \
      --write-out '%{url_effective}' "https://github.com/${REPO}/releases/latest") || url=""
    case "$url" in */releases/tag/*) tag=${url##*/} ;; esac
  fi
  valid_tag "$tag" || die "could not find the latest release of ${REPO}. Try again later, set GITHUB_TOKEN, or pass --version vX.Y.Z."
  printf '%s\n' "$tag"
}

# The tag of the single archive in FROM_DIR.
tag_in_dir() {
  local files=() f tag
  for f in "$FROM_DIR"/psytify-v*-linux-x86_64.tar.gz; do
    if [ -e "$f" ]; then files+=("$f"); fi
  done
  [ ${#files[@]} -gt 0 ] || die "no psytify-vX.Y.Z-linux-x86_64.tar.gz in $FROM_DIR"
  [ ${#files[@]} -eq 1 ] || die "several archives in $FROM_DIR: choose one with --version"
  tag=$(basename "${files[0]}")
  tag=${tag#psytify-}
  tag=${tag%-linux-x86_64.tar.gz}
  valid_tag "$tag" || die "unexpected archive name: ${files[0]}"
  printf '%s\n' "$tag"
}

# Downloads (or copies) the archive and SHA256SUMS.txt into TMP_DIR and checks the archive against it.
get_archive() {
  local tag=$1 name base
  name=$(asset_name "$tag")
  if [ -n "$FROM_DIR" ]; then
    [ -f "$FROM_DIR/$name" ] || die "$FROM_DIR/$name not found"
    [ -f "$FROM_DIR/SHA256SUMS.txt" ] || die "$FROM_DIR/SHA256SUMS.txt not found: the archive cannot be verified"
    cp -- "$FROM_DIR/$name" "$FROM_DIR/SHA256SUMS.txt" "$TMP_DIR/"
  else
    base="https://github.com/${REPO}/releases/download/${tag}"
    info "Downloading $name"
    fetch "$base/SHA256SUMS.txt" "$TMP_DIR/SHA256SUMS.txt" quiet ||
      die "release $tag has no SHA256SUMS.txt (or does not exist). Releases up to v0.7.0 shipped an AppImage, not this archive."
    fetch "$base/$name" "$TMP_DIR/$name" || die "release $tag has no $name"
  fi

  info "Verifying the SHA-256 checksum"
  local expected actual
  expected=$(awk -v n="$name" '{ f = $2; sub(/^\*/, "", f); if (f == n) print $1 }' "$TMP_DIR/SHA256SUMS.txt")
  [[ $expected =~ ^[0-9a-fA-F]{64}$ ]] || die "$name is not listed (once) in SHA256SUMS.txt: refusing to install it."
  actual=$(sha256_of "$TMP_DIR/$name")
  if [ "${actual,,}" != "${expected,,}" ]; then
    die "checksum mismatch for $name (expected $expected, got $actual): the download is corrupt or was tampered with. Nothing was installed."
  fi
  note "OK  $actual"
}

# --- install and uninstall ----------------------------------------------------------------------------------------

installed_version() {
  if [ -f "$APP_DIR/$MARKER_NAME" ] && [ -f "$APP_DIR/VERSION" ]; then
    sed -n 1p "$APP_DIR/VERSION"
  fi
}

# A path as an Exec= value of a desktop entry (Desktop Entry spec, "The Exec key").
desktop_exec_value() {
  local p=$1 q
  if [[ $p =~ ^[A-Za-z0-9/._+-]+$ ]]; then
    printf '%s\n' "$p"
    return
  fi
  q=${p//\\/\\\\}
  q=${q//\"/\\\"}
  q=${q//\`/\\\`}
  q=${q//\$/\\\$}
  q="\"$q\""
  q=${q//\\/\\\\}
  q=${q//%/%%}
  printf '%s\n' "$q"
}

write_desktop_entry() {
  local src=$1 tmp="$APPS_DIR/.psytify.desktop.tmp.$$" exec_path="$APP_DIR/psytify"
  mkdir -p -- "$APPS_DIR"
  EXEC_VALUE=$(desktop_exec_value "$exec_path") TRY_EXEC=${exec_path//\\/\\\\} MARK=$DESKTOP_MARK awk '
    /^(Exec|TryExec|X-Psytify-Installer)=/ { if ($0 ~ /^Exec=/) print "Exec=" ENVIRON["EXEC_VALUE"]; next }
    { print }
    /^\[Desktop Entry\]$/ { print "TryExec=" ENVIRON["TRY_EXEC"]; print ENVIRON["MARK"] }
  ' "$src" >"$tmp"
  chmod 644 "$tmp"
  mv -f -- "$tmp" "$DESKTOP_FILE"
}

refresh_caches() {
  if have update-desktop-database; then
    update-desktop-database -q "$APPS_DIR" 2>/dev/null || true
  fi
  if [ -d "$ICON_ROOT" ]; then
    # Touching the folder tells the icon themes something changed even where no cache tool exists.
    touch "$ICON_ROOT" 2>/dev/null || true
    if have gtk-update-icon-cache; then
      gtk-update-icon-cache -q -t -f "$ICON_ROOT" 2>/dev/null || true
    elif have gtk4-update-icon-cache; then
      gtk4-update-icon-cache -q -t -f "$ICON_ROOT" 2>/dev/null || true
    fi
  fi
}

do_install() {
  check_user
  check_platform
  check_tools
  detect_pkg_manager

  local tag current
  if [ -n "$WANT_TAG" ]; then
    tag=$WANT_TAG
  elif [ -n "$FROM_DIR" ]; then
    tag=$(tag_in_dir)
  else
    info "Looking up the latest release of ${REPO}"
    tag=$(latest_tag)
  fi

  if [ -e "$APP_DIR" ] && [ ! -f "$APP_DIR/$MARKER_NAME" ]; then
    die "$APP_DIR exists but was not created by this installer: move it away first. Nothing was changed."
  fi
  if [ -e "$BIN_LINK" ] && [ ! -L "$BIN_LINK" ]; then
    die "$BIN_LINK exists and is not the installer's symlink: move it away first. Nothing was changed."
  fi
  current=$(installed_version)
  if [ "$current" = "$tag" ] && [ "$FORCE" != 1 ]; then
    info "Psytify $tag is already installed. (--force reinstalls it.)"
    check_path
    return 0
  fi
  if [ "$current" = "$tag" ]; then
    info "Reinstalling Psytify $tag"
  elif [ -n "$current" ]; then
    info "Upgrading Psytify $current -> $tag"
  else
    info "Installing Psytify $tag"
  fi

  TMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/psytify-install.XXXXXX")
  get_archive "$tag"

  local name src
  name=$(asset_name "$tag")
  mkdir -p -- "$TMP_DIR/x"
  tar -xzf "$TMP_DIR/$name" -C "$TMP_DIR/x"
  src="$TMP_DIR/x/${name%.tar.gz}"
  if [ ! -f "$src/psytify" ] || [ ! -f "$src/psytify.desktop" ]; then
    die "the archive does not have the expected layout"
  fi
  chmod 755 "$src/psytify"

  check_libraries "$src/psytify"
  check_runtime_extras

  # The app folder is replaced as a whole, by renames: a running Psytify keeps its old binary until it quits, and
  # no file of an older version is left behind.
  mkdir -p -- "$DATA_HOME" "$BIN_DIR"
  local old="$DATA_HOME/.psytify.old.$$"
  STAGED="$DATA_HOME/.psytify.new.$$"
  rm -rf -- "$STAGED" "$old"
  mkdir -p -- "$STAGED"
  cp -R -- "$src/." "$STAGED/"
  printf 'Installed by install.sh from https://github.com/%s on %s\n' "$REPO" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    >"$STAGED/$MARKER_NAME"
  if [ -e "$APP_DIR" ]; then mv -- "$APP_DIR" "$old"; fi
  mv -- "$STAGED" "$APP_DIR"
  STAGED=""
  rm -rf -- "$old"

  ln -sfn -- "$APP_DIR/psytify" "$BIN_LINK"

  local icon
  for icon in "${ICON_FILES[@]}"; do
    if [ -f "$APP_DIR/icons/hicolor/$icon" ]; then
      mkdir -p -- "$ICON_ROOT/$(dirname "$icon")"
      cp -f -- "$APP_DIR/icons/hicolor/$icon" "$ICON_ROOT/$icon"
    fi
  done
  write_desktop_entry "$APP_DIR/psytify.desktop"
  refresh_caches

  printf '\n%s%sPsytify %s is installed.%s\n' "$GREEN" "$BOLD" "$tag" "$RESET" >&2
  note "App:          $APP_DIR" "Command:      $BIN_LINK" "Menu entry:   $DESKTOP_FILE"
  note "Start it from your application menu, or run: psytify"
  note "Upgrade: run this script again. Remove: run it with --uninstall."
  echo >&2
  report_dependencies
  check_path
}

do_uninstall() {
  local removed=0 ours=0 icon
  if [ -L "$BIN_LINK" ]; then
    case "$(readlink -- "$BIN_LINK")" in
      "$APP_DIR"/*)
        rm -f -- "$BIN_LINK"
        removed=1
        ;;
      *) warn "$BIN_LINK points somewhere else: left in place." ;;
    esac
  elif [ -e "$BIN_LINK" ]; then
    warn "$BIN_LINK is not the installer's symlink: left in place."
  fi

  if [ -f "$DESKTOP_FILE" ]; then
    if grep -qx -- "$DESKTOP_MARK" "$DESKTOP_FILE"; then
      rm -f -- "$DESKTOP_FILE"
      removed=1
      ours=1
    else
      warn "$DESKTOP_FILE was not written by this installer: left in place."
    fi
  fi

  if [ -d "$APP_DIR" ]; then
    if [ -f "$APP_DIR/$MARKER_NAME" ]; then
      rm -rf -- "$APP_DIR"
      removed=1
      ours=1
    else
      warn "$APP_DIR was not created by this installer: left in place."
    fi
  fi

  # The icons go with the installer's app folder or menu entry (either one proves they were installed here).
  if [ "$ours" = 1 ]; then
    for icon in "${ICON_FILES[@]}"; do
      rm -f -- "$ICON_ROOT/$icon"
    done
  fi

  if [ "$removed" = 1 ]; then
    refresh_caches
    info "Psytify has been removed."
    note "Your settings and session are kept in ~/.config/psytify and the cache in ~/.cache/psytify;" \
      "delete those folders too to remove every trace. Downloaded songs stay in your Downloads folder."
  elif [ ! -e "$APP_DIR" ]; then
    info "Psytify is not installed (nothing found under $APP_DIR)."
  else
    info "Nothing was removed."
  fi
}

main() {
  trap cleanup EXIT
  parse_args "$@"
  case "$ACTION" in
    install) do_install ;;
    uninstall) do_uninstall ;;
  esac
}

main "$@"
