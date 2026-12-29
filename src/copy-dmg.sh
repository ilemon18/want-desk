# Copy only the application, never the Applications shortcut.
set -eu
image=$1
stage=$2
mount=$(mktemp -d "$stage/mount.XXXXXX")
/usr/bin/hdiutil attach -quiet -readonly -nobrowse -noautoopen -verify -mountpoint "$mount" "$image"
cleanup() {
    /usr/bin/hdiutil detach -quiet "$mount" || exit 1
    if [ -d "$mount" ]; then rmdir "$mount"; fi
}
trap cleanup EXIT
test -d "$mount/WantDesk.app"
test ! -L "$mount/WantDesk.app"
/usr/bin/ditto "$mount/WantDesk.app" "$stage/WantDesk.app"
