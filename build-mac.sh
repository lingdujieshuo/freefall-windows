#!/bin/bash
# Build Freefall for macOS (Apple silicon, macOS 14+) as a DMG on this Mac.
#
#   cd ~/freefall-windows && git pull && bash build-mac.sh
#
# Needs: Xcode Command Line Tools with Swift 6 (xcode-select --install) and
# Python 3.11+ (brew install python). The brain (Python runtime and pinned
# dependencies) is bundled inside the app, so the DMG runs on a Mac with
# nothing installed.
#
# Signing, all optional:
#   - A "Developer ID Application" certificate in the login keychain is found
#     and used by itself (or name one: FREEFALL_SIGN_ID="Developer ID Application: Name (TEAMID)").
#   - Notarization when a notarytool profile is named:
#       xcrun notarytool store-credentials freefall   (once: Apple ID + app-specific password + Team ID)
#       FREEFALL_NOTARY_PROFILE=freefall bash build-mac.sh
#     Without it the DMG is signed but Gatekeeper warns on other Macs.
#   - FREEFALL_SIGN_ID=none: ad-hoc signature (for your own Mac only).
#
# Output: dist/Freefall-<version>-mac-arm64.dmg and dist/SHA256SUMS.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

fail() { printf '\nerror: %s\n' "$1" >&2; exit 1; }
[ "$(uname -s)" = Darwin ] || fail "build the Mac version on a Mac"
[ "$(uname -m)" = arm64 ] || fail "the bundled runtime is Apple silicon only: build on an M-series Mac"
command -v swift >/dev/null 2>&1 || fail "Swift is missing: xcode-select --install"

VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' app/Resources/Freefall-Info.plist)"
echo "Freefall for macOS $VERSION"

# Signing identity: given, none, or the first Developer ID in the keychain.
if [ "${FREEFALL_SIGN_ID:-}" = "none" ]; then
  unset FREEFALL_SIGN_ID
elif [ -z "${FREEFALL_SIGN_ID:-}" ]; then
  FOUND="$(security find-identity -v -p codesigning 2>/dev/null \
    | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -n 1)"
  if [ -n "$FOUND" ]; then
    export FREEFALL_SIGN_ID="$FOUND"
  fi
fi
if [ -n "${FREEFALL_SIGN_ID:-}" ]; then
  echo "signing as: $FREEFALL_SIGN_ID"
  [ -n "${FREEFALL_NOTARY_PROFILE:-}" ] && echo "notarizing with profile: $FREEFALL_NOTARY_PROFILE"
else
  echo "no Developer ID certificate: ad-hoc signature (runs on this Mac; other Macs will block it)"
fi

scripts/build_dmg.sh "$@"

OUT="dist/Freefall-$VERSION-mac-arm64.dmg"
mv -f dist/Freefall.dmg "$OUT"
( cd dist && shasum -a 256 "$(basename "$OUT")" > SHA256SUMS )
echo
echo "done: $ROOT/$OUT"
cat dist/SHA256SUMS
