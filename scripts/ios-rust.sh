#!/usr/bin/env bash
# Builds the Rust core for the iOS app (ios-app/): libpsytify_mobile.a for aarch64-apple-ios, and the UniFFI
# Swift bindings read from that library, into ios-app/Generated/:
#   lib/libpsytify_mobile.a                      the static library
#   include/psytify_mobileFFI.h, module.modulemap   the C side of the bindings (a Swift include path)
#   psytify_mobile.swift                         the Swift side, compiled into the app
#
# Usage: scripts/ios-rust.sh        On macOS, with the Rust target (`rustup target add aarch64-apple-ios`).
#
# The static library is built with `cargo rustc --crate-type staticlib`, not from the crate's own
# `crate-type`: the Android app keeps building only the `cdylib`. The `ios` profile (Cargo.toml) is the release
# code without whole-program LTO.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

TARGET=aarch64-apple-ios
# The same minimum as the Xcode project, so the linker has nothing to say about it.
export IPHONEOS_DEPLOYMENT_TARGET=17.0

GEN=$ROOT/ios-app/Generated
rm -rf "${GEN:?}/lib" "${GEN:?}/include" "${GEN:?}/bindings" "${GEN:?}/psytify_mobile.swift"
mkdir -p "$GEN/lib" "$GEN/include" "$GEN/bindings"

# `--print native-static-libs` lists what the final link needs (the frameworks in ios-app/project.yml).
cargo rustc -p psytify-mobile --lib --crate-type staticlib --target "$TARGET" --profile ios --locked \
  -- --print native-static-libs
cp "target/$TARGET/ios/libpsytify_mobile.a" "$GEN/lib/"

cargo run -p psytify-mobile-gen --bin uniffi-bindgen --locked -- \
  generate --library "$GEN/lib/libpsytify_mobile.a" --language swift --out-dir "$GEN/bindings"

cp "$GEN/bindings/psytify_mobile.swift" "$GEN/psytify_mobile.swift"
# UniFFI 0.32 writes a Swift keyword escape (`open`) into the C header, where backticks are a syntax error: the
# header is plain C, so they go. The Swift file keeps its own.
perl -pe 's/`(\w+)`/$1/g' "$GEN/bindings/psytify_mobileFFI.h" > "$GEN/include/psytify_mobileFFI.h"
# Swift finds a Clang module by the file name `module.modulemap` in an include path.
cp "$GEN/bindings/psytify_mobileFFI.modulemap" "$GEN/include/module.modulemap"

ls -l "$GEN/lib" "$GEN/include" "$GEN/psytify_mobile.swift"
