#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
mode="${PROFILE:-release}"
opts=()
if [[ "$mode" == release ]]; then opts+=(--release); fi
if [[ "${SKIP_BUILD:-0}" != 1 ]]; then
  if [[ "${FRONTEND_BUILT:-0}" != 1 ]]; then
    npm ci --prefix frontend
    npm run build --prefix frontend
  fi
  for arch in x86_64 aarch64; do
    cargo build --locked --target "$arch-apple-darwin" ${opts[@]+"${opts[@]}"}
  done
fi
python3 scripts/browser.py macos
python3 scripts/cua.py --stage macos
version=$(python3 scripts/release.py version)
app=release/WantDesk.app
mkdir -p "$app/Contents/MacOS"
mkdir -p "$app/Contents/Resources"
cp target/browser/node "$app/Contents/MacOS/"
lipo "$app/Contents/MacOS/node" -verify_arch x86_64 arm64
codesign --force --sign "${SIGN_IDENTITY:--}" "$app/Contents/MacOS/node"
rsync -a --delete target/browser/driver/ "$app/Contents/Resources/driver/"
cp scripts/CUA-LICENSE.txt "$app/Contents/Resources/"
cp target/cua/cua-driver "$app/Contents/MacOS/"
lipo "$app/Contents/MacOS/cua-driver" -verify_arch x86_64 arm64
codesign --force --sign "${SIGN_IDENTITY:--}" "$app/Contents/MacOS/cua-driver"
cp icons/icon.icns "$app/Contents/Resources/"
cp scripts/Info.plist "$app/Contents/"
for key in CFBundleVersion CFBundleShortVersionString; do
  /usr/libexec/PlistBuddy -c "Set :$key $version" "$app/Contents/Info.plist"
done
for name in wantdesk wantdesk-cli wantdesk-mcp; do
  lipo -create "target/x86_64-apple-darwin/$mode/$name" "target/aarch64-apple-darwin/$mode/$name" -output "$app/Contents/MacOS/$name"
  lipo "$app/Contents/MacOS/$name" -verify_arch x86_64 arm64
  codesign --force --sign "${SIGN_IDENTITY:--}" "$app/Contents/MacOS/$name"
done
codesign --force --sign "${SIGN_IDENTITY:--}" "$app"
bash scripts/create-dmg.sh "$app" release/WantDesk-macOS.dmg
