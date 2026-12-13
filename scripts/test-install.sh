#!/usr/bin/env bash
# Tests install.sh offline, on the distro it runs on: builds fake releases (a stand-in binary, the real desktop entry,
# icons and SHA256SUMS.txt) and checks install, re-run, upgrade, the refusals (tampered archive, archive not in
# SHA256SUMS.txt, a folder the installer did not create) and uninstall, in a throwaway HOME. Run by CI on several
# distros (.github/workflows/ci.yml, job `install-script`); nothing outside the temporary folder is touched.
#
# Usage: scripts/test-install.sh
# As root (CI containers) install.sh needs --force, so the "already installed" check is skipped there.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/psytify-test-install.XXXXXX")
trap 'rm -rf -- "$WORK"' EXIT
TEST_HOME="$WORK/home dir"
mkdir -p "$TEST_HOME"
STUB=$(type -P true)

FORCE=()
if [ "$(id -u)" -eq 0 ]; then FORCE=(--force); fi

failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() {
  printf 'FAIL  %s\n' "$1"
  failures=$((failures + 1))
}
check() { # check DESCRIPTION COMMAND...
  local what=$1
  shift
  if "$@"; then pass "$what"; else fail "$what"; fi
}

# make_release TAG: $WORK/rel/TAG/{psytify-TAG-linux-x86_64.tar.gz,SHA256SUMS.txt}, laid out as release.yml does.
make_release() {
  local tag=$1 name stage
  name="psytify-${tag}-linux-x86_64"
  stage="$WORK/stage/$name"
  rm -rf "$WORK/stage"
  mkdir -p "$stage/icons/hicolor/scalable/apps" "$stage/icons/hicolor/256x256/apps" \
    "$stage/icons/hicolor/512x512/apps" "$stage/licenses" "$WORK/rel/$tag"
  cp "$STUB" "$stage/psytify"
  cp "$ROOT/desktop/psytify.desktop" "$stage/psytify.desktop"
  cp "$ROOT/design/assets/psytify.svg" "$stage/icons/hicolor/scalable/apps/psytify.svg"
  cp "$ROOT/design/assets/icons/psytify-256.png" "$stage/icons/hicolor/256x256/apps/psytify.png"
  cp "$ROOT/design/assets/icons/psytify-512.png" "$stage/icons/hicolor/512x512/apps/psytify.png"
  cp "$ROOT/LICENSE" "$stage/LICENSE"
  printf '%s\n' "$tag" >"$stage/VERSION"
  tar -C "$WORK/stage" -czf "$WORK/rel/$tag/$name.tar.gz" "$name"
  (cd "$WORK/rel/$tag" && sha256sum -- "$name.tar.gz" >SHA256SUMS.txt)
}

# run ARGS...: install.sh in the throwaway HOME, output in $WORK/out.
run() {
  env -i HOME="$TEST_HOME" PATH="/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb \
    bash "$ROOT/install.sh" "$@" >"$WORK/out" 2>&1
}
output_has() { grep -q -- "$1" "$WORK/out"; }

DATA="$TEST_HOME/.local/share"
APP="$DATA/psytify"
LINK="$TEST_HOME/.local/bin/psytify"
DESKTOP="$DATA/applications/psytify.desktop"

make_release v0.8.0
make_release v0.8.1

check "install v0.8.0" run --from-dir "$WORK/rel/v0.8.0" "${FORCE[@]}"
cat "$WORK/out"
check "app folder with VERSION v0.8.0" grep -qx v0.8.0 "$APP/VERSION"
check "symlink in ~/.local/bin to the binary" test "$(readlink "$LINK")" = "$APP/psytify"
check "the command runs" "$LINK"
check "desktop entry with an absolute, quoted Exec" grep -qx "Exec=\"$APP/psytify\"" "$DESKTOP"
check "desktop entry marked as the installer's" grep -qx "X-Psytify-Installer=install.sh" "$DESKTOP"
check "icons installed" test -f "$DATA/icons/hicolor/scalable/apps/psytify.svg" \
  -a -f "$DATA/icons/hicolor/256x256/apps/psytify.png" -a -f "$DATA/icons/hicolor/512x512/apps/psytify.png"
if command -v desktop-file-validate >/dev/null 2>&1; then
  check "desktop entry is valid" desktop-file-validate "$DESKTOP"
fi

if [ ${#FORCE[@]} -eq 0 ]; then
  run --from-dir "$WORK/rel/v0.8.0" || true
  check "re-running the same version does nothing" output_has "already installed"
fi

check "upgrade to v0.8.1" run --from-dir "$WORK/rel/v0.8.1" "${FORCE[@]}"
check "VERSION is v0.8.1" grep -qx v0.8.1 "$APP/VERSION"
check "no staging folders left" test -z "$(find "$DATA" -maxdepth 1 -name '.psytify.*')"

mkdir -p "$WORK/tampered"
cp "$WORK/rel/v0.8.1/"* "$WORK/tampered/"
printf 'x' >>"$WORK/tampered/psytify-v0.8.1-linux-x86_64.tar.gz"
if run --from-dir "$WORK/tampered" --force; then fail "tampered archive refused"; else
  check "tampered archive refused" output_has "checksum mismatch"
fi

mkdir -p "$WORK/unlisted"
cp "$WORK/rel/v0.8.1/psytify-v0.8.1-linux-x86_64.tar.gz" "$WORK/unlisted/"
printf '%064d  other.tar.gz\n' 0 >"$WORK/unlisted/SHA256SUMS.txt"
if run --from-dir "$WORK/unlisted" --force; then fail "unlisted archive refused"; else
  check "unlisted archive refused" output_has "not listed"
fi
check "installed version untouched by the refusals" grep -qx v0.8.1 "$APP/VERSION"

if run --version 'v1;rm' "${FORCE[@]}"; then fail "invalid --version refused"; else pass "invalid --version refused"; fi

check "uninstall" run --uninstall
check "app folder removed" test ! -e "$APP"
check "symlink removed" test ! -e "$LINK" -a ! -L "$LINK"
check "desktop entry removed" test ! -e "$DESKTOP"
check "icons removed" test ! -e "$DATA/icons/hicolor/scalable/apps/psytify.svg"

mkdir -p "$APP"
touch "$APP/user-file"
if run --from-dir "$WORK/rel/v0.8.1" "${FORCE[@]}"; then fail "foreign folder refused"; else
  check "foreign folder refused" output_has "not created by this installer"
fi
run --uninstall || true
check "foreign folder kept by --uninstall" test -f "$APP/user-file"

echo
if [ "$failures" -gt 0 ]; then
  echo "$failures check(s) failed"
  exit 1
fi
echo "all checks passed"
