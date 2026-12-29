#!/bin/bash
# Regenerate desktop and tray assets on macOS from the shared vector mark.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
stage=$(mktemp -d "$PWD/target/icons.XXXXXX")
trap 'rm -rf "$stage"' EXIT
sips -s format png icons/logo.svg --out "$stage/logo.png" >/dev/null
mkdir "$stage/app.iconset"
for n in 16 32 128 256 512; do
  sips -Z "$n" "$stage/logo.png" --out "$stage/app.iconset/icon_${n}x$n.png" >/dev/null
  sips -Z "$((2*n))" "$stage/logo.png" --out "$stage/app.iconset/icon_${n}x$n@2x.png" >/dev/null
done
iconutil -c icns "$stage/app.iconset" -o icons/icon.icns
cp "$stage/app.iconset/icon_32x32.png" icons/icon.png
python3 - "$stage/app.iconset" <<'PY'
from pathlib import Path
import struct, sys
root = Path(sys.argv[1])
sizes = (16, 32, 64, 128, 256)
offset = 6 + 16 * len(sizes)
payload = bytearray()
with open('icons/icon.ico', 'wb') as f:
    f.write(struct.pack('<HHH', 0, 1, len(sizes)))
    for n in sizes:
        name = 'icon_32x32@2x.png' if n == 64 else f'icon_{n}x{n}.png'
        data = (root / name).read_bytes()
        f.write(struct.pack('<BBBBHHII', n % 256, n % 256, 0, 0, 1, 32, len(data), offset))
        payload.extend(data)
        offset += len(data)
    f.write(payload)
PY
