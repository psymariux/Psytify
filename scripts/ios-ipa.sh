#!/usr/bin/env bash
# Builds the UNSIGNED iOS package ios-app/build/Psytify-unsigned.ipa: generates the Xcode project, archives it
# without code signing and zips Payload/Psytify.app. AltStore or Sideloadly sign it again on the device with the
# person's own Apple ID. Run scripts/ios-rust.sh first.
#
# Usage: scripts/ios-ipa.sh        On macOS, with Xcode and XcodeGen (`brew install xcodegen`).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT/ios-app"

if [ ! -f Generated/lib/libpsytify_mobile.a ] || [ ! -f Generated/psytify_mobile.swift ]; then
  echo "Run scripts/ios-rust.sh first." >&2
  exit 1
fi

xcodegen generate

rm -rf build
mkdir -p build
xcodebuild archive \
  -project Psytify.xcodeproj \
  -scheme Psytify \
  -configuration Release \
  -destination 'generic/platform=iOS' \
  -archivePath build/Psytify.xcarchive \
  CODE_SIGNING_ALLOWED=NO \
  CODE_SIGNING_REQUIRED=NO \
  CODE_SIGN_IDENTITY="" \
  DEVELOPMENT_TEAM=""

APP=build/Psytify.xcarchive/Products/Applications/Psytify.app
if [ ! -d "$APP" ]; then
  echo "The archive has no $APP" >&2
  exit 1
fi

mkdir -p build/ipa/Payload
cp -R "$APP" build/ipa/Payload/
(cd build/ipa && zip -qry ../Psytify-unsigned.ipa Payload)
ls -l build/Psytify-unsigned.ipa
