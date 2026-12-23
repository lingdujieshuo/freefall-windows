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
#   - FREEFALL_SIGN_ID=none or --unsigned: ad-hoc signature, no Apple account
#     needed. Users then clear the quarantine flag once (see README).
#
# --upload: attach the DMG and its checksum to this repository's GitHub
# release v<version> (needs the GitHub CLI signed in: brew install gh && gh auth login).
#
# Output: dist/Freefall-<version>-mac-arm64.dmg and dist/SHA256SUMS-mac.txt.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

fail() { printf '\nerror: %s\n' "$1" >&2; exit 1; }

UPLOAD=0
PASS=()
for a in "$@"; do
  case "$a" in
    --unsigned) export FREEFALL_SIGN_ID=none ;;
    --upload) UPLOAD=1 ;;
    *) PASS+=("$a") ;;
  esac
done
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

if [ "$UPLOAD" = 1 ]; then
  command -v gh >/dev/null 2>&1 || fail "--upload needs the GitHub CLI: brew install gh && gh auth login"
  gh auth status >/dev/null 2>&1 || fail "--upload: sign in first with gh auth login"
fi

scripts/build_dmg.sh ${PASS[@]+"${PASS[@]}"}

OUT="dist/Freefall-$VERSION-mac-arm64.dmg"
mv -f dist/Freefall.dmg "$OUT"
( cd dist && shasum -a 256 "$(basename "$OUT")" > SHA256SUMS-mac.txt && rm -f SHA256SUMS )
echo
echo "done: $ROOT/$OUT"
cat dist/SHA256SUMS-mac.txt

if [ "$UPLOAD" = 1 ]; then
  REPO="lingdujieshuo/freefall-windows"
  TAG="v$VERSION"
  gh release view "$TAG" -R "$REPO" >/dev/null 2>&1 \
    || fail "release $TAG does not exist on $REPO yet: publish the Windows build first, or create it on GitHub"
  gh release upload "$TAG" "$OUT" dist/SHA256SUMS-mac.txt -R "$REPO" --clobber
  # Add the Mac install steps to the release notes once.
  NOTES="$(gh release view "$TAG" -R "$REPO" --json body -q .body)"
  if ! printf '%s' "$NOTES" | grep -q "macOS 安装"; then
    {
      printf '%s\n\n' "$NOTES"
      cat <<'MD'
### macOS 安装（Apple 芯片，macOS 14+）
下载 `Freefall-*-mac-arm64.dmg`，把 Freefall 拖进“应用程序”。Mac 版没有苹果签名，第一次打开前在“终端”运行：
```
xattr -dr com.apple.quarantine /Applications/Freefall.app
```
（或者先打开一次，再到 系统设置 → 隐私与安全性 点“仍要打开”。）然后在菜单栏打开 Freefall，按提示允许屏幕录制、辅助功能和麦克风权限。详细说明见 README。
MD
    } > dist/release-notes.md
    gh release edit "$TAG" -R "$REPO" --notes-file dist/release-notes.md
  fi
  echo "uploaded to https://github.com/$REPO/releases/tag/$TAG"
fi
