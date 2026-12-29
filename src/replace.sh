# Called with positional arguments only. Retain the previous app for recovery.
set -eu
pid=$1 app=$2 stage=$3
while kill -0 "$pid" 2>/dev/null; do sleep 1; done
/bin/mv "$app" "$stage/previous.app" || exit 1
if ! /bin/mv "$stage/WantDesk.app" "$app"; then
  /bin/mv "$stage/previous.app" "$app"
fi
/usr/bin/open "$app"
