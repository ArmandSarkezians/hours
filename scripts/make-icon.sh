#!/usr/bin/env bash
# Renders assets/icon.svg into assets/Hours.icns. Needs rsvg-convert
# (brew install librsvg) and macOS's iconutil. Re-run after editing the SVG.
set -euo pipefail
cd "$(dirname "$0")/.."

set_dir=$(mktemp -d)/Hours.iconset
mkdir -p "$set_dir"
for size in 16 32 128 256 512; do
  rsvg-convert -w "$size" -h "$size" assets/icon.svg -o "$set_dir/icon_${size}x${size}.png"
  double=$((size * 2))
  rsvg-convert -w "$double" -h "$double" assets/icon.svg -o "$set_dir/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$set_dir" -o assets/Hours.icns
rsvg-convert -w 512 -h 512 assets/icon.svg -o assets/icon-512.png
echo "wrote assets/Hours.icns"
