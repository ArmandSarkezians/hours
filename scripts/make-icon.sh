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

# iPhone: a full-bleed square (iOS rounds the corners itself), so the
# 824px body is scaled up to fill the 1024px canvas.
ios_svg=$(mktemp).svg
sed -e 's|<rect x="100" y="100" width="824" height="824" rx="185"|<rect x="0" y="0" width="1024" height="1024" rx="0"|' \
    -e 's|<!-- Five hour|<g transform="translate(-124.27 -124.27) scale(1.2427)"><!-- Five hour|' \
    -e 's|</svg>|</g></svg>|' assets/icon.svg > "$ios_svg"
ios_set=apple/iOS/Assets.xcassets/AppIcon.appiconset
mkdir -p "$ios_set"
rsvg-convert -w 1024 -h 1024 -b "#1C1C1E" "$ios_svg" -o "$ios_set/icon-1024.png"
echo "wrote assets/Hours.icns"
