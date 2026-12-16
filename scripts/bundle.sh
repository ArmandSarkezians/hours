#!/usr/bin/env bash
# Builds Hours.app into ./dist. Usage: scripts/bundle.sh [--debug] [--install]
#   --debug    bundle the debug build (faster to compile)
#   --install  copy the bundle into ~/Applications and link the `hours`
#              command into ~/.local/bin
set -euo pipefail
cd "$(dirname "$0")/.."

profile=release
install=false
for arg in "$@"; do
  case "$arg" in
    --debug) profile=debug ;;
    --install) install=true ;;
    *) echo "unknown option: $arg" >&2; exit 1 ;;
  esac
done

if [[ $profile == release ]]; then cargo build --release; else cargo build; fi

# Debug bundles get their own name and ID so they can run beside the real app.
name=Hours
bundle_id=app.hours.planner
if [[ $profile == debug ]]; then name="Hours Dev"; bundle_id=app.hours.planner.dev; fi

commit=$(git rev-parse HEAD 2>/dev/null || echo unknown)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="dist/$name.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$profile/hours" "$app/Contents/MacOS/hours"
cp assets/Hours.icns "$app/Contents/Resources/Hours.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>${name}</string>
  <key>CFBundleDisplayName</key><string>${name}</string>
  <key>CFBundleIdentifier</key><string>${bundle_id}</string>
  <key>CFBundleExecutable</key><string>hours</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>Hours</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>HoursCommit</key><string>${commit}</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST

codesign --force --sign - "$app" >/dev/null 2>&1 || true
echo "built $app"

if $install; then
  mkdir -p "$HOME/Applications"
  # Copy beside the old bundle, then swap, so a running Hours never sees
  # a half-copied app (it offers a restart once the new one is in place).
  staging="$HOME/Applications/.$name.app.new"
  rm -rf "$staging"
  cp -R "$app" "$staging"
  rm -rf "$HOME/Applications/$name.app"
  mv "$staging" "$HOME/Applications/$name.app"
  echo "installed to ~/Applications/$name.app"
  if [[ $profile == release ]]; then
    mkdir -p "$HOME/.local/bin"
    ln -sf "$HOME/Applications/Hours.app/Contents/MacOS/hours" "$HOME/.local/bin/hours"
    echo "linked ~/.local/bin/hours (make sure ~/.local/bin is on your PATH)"
  fi
fi
