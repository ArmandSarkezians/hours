#!/usr/bin/env bash
# Builds Hours Sync (the Mac's iCloud helper) signed with your Apple
# Developer team and installs it to ~/Applications. Hours.app starts it.
# The first run registers app.hours.sync and the iCloud container
# iCloud.app.hours.planner in your developer account.
set -euo pipefail
cd "$(dirname "$0")/.."

scripts/build-core.sh
(cd apple && xcodegen -q)
xcodebuild -project apple/Hours.xcodeproj -scheme HoursSync -configuration Release \
  -destination 'platform=macOS' -derivedDataPath apple/build \
  -allowProvisioningUpdates -allowProvisioningDeviceRegistration build | grep -E "error|BUILD" || true

app="apple/build/Build/Products/Release/Hours Sync.app"
[[ -d "$app" ]] || { echo "build failed"; exit 1; }
pkill -x "Hours Sync" 2>/dev/null || true
rm -rf "$HOME/Applications/Hours Sync.app"
cp -R "$app" "$HOME/Applications/"
open -g "$HOME/Applications/Hours Sync.app"
echo "installed ~/Applications/Hours Sync.app (running)"
