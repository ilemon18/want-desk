#!/bin/bash
set -euo pipefail
app=${1:?Expected path to WantDesk.app}
output=${2:?Expected destination DMG}
codesign --verify --deep --strict "$app"
stage=$(mktemp -d "$(dirname "$output")/wantdesk-dmg.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/image"
ditto "$app" "$stage/image/WantDesk.app"
ln -s /Applications "$stage/image/Applications"
hdiutil create -quiet -volname WantDesk -fs HFS+ -format UDZO \
  -srcfolder "$stage/image" "$stage/WantDesk.dmg"
hdiutil verify -quiet "$stage/WantDesk.dmg"
mv -f "$stage/WantDesk.dmg" "$output"
