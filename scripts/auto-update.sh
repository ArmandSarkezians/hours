#!/usr/bin/env bash
# Keeps this Mac's Hours up to date with GitHub.
#
#   scripts/auto-update.sh              check once: pull and reinstall if main moved
#   scripts/auto-update.sh --install    check every 5 minutes in the background
#   scripts/auto-update.sh --uninstall  stop checking
#   scripts/auto-update.sh --status     show the background job and recent log
#
# A check never touches work in progress: it does nothing if this checkout
# isn't on main, has uncommitted changes, or has commits not yet pushed.
# An open Hours window keeps running and shows "Update ready · Restart".
set -euo pipefail

# Everything is inside main, which bash parses whole before running: the
# pull below rewrites this very file, and bash otherwise reads as it goes.
main() {
repo="$(cd "$(dirname "$0")/.." && pwd)"
label=app.hours.autoupdate
plist="$HOME/Library/LaunchAgents/$label.plist"
logdir="$HOME/Library/Logs/Hours"
log="$logdir/update.log"
state="$HOME/Library/Application Support/Hours"
interval=300

case "${1:-}" in
  --install)
    mkdir -p "$(dirname "$plist")" "$logdir"
    cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key>
  <array><string>/bin/bash</string><string>$repo/scripts/auto-update.sh</string></array>
  <key>StartInterval</key><integer>$interval</integer>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Background</string>
  <key>LowPriorityIO</key><true/>
  <key>Nice</key><integer>10</integer>
  <key>StandardOutPath</key><string>$log</string>
  <key>StandardErrorPath</key><string>$log</string>
</dict>
</plist>
PLIST
    launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
    launchctl bootstrap "gui/$(id -u)" "$plist"
    echo "Hours now checks GitHub every $((interval / 60)) minutes. Log: $log"
    exit 0 ;;
  --uninstall)
    launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
    rm -f "$plist"
    echo "Stopped checking for updates."
    exit 0 ;;
  --status)
    if launchctl print "gui/$(id -u)/$label" >/dev/null 2>&1; then
      echo "Background check: on (every $((interval / 60)) minutes)"
    else
      echo "Background check: off"
    fi
    installed=$(plutil -extract HoursCommit raw "$HOME/Applications/Hours.app/Contents/Info.plist" 2>/dev/null || echo none)
    echo "Installed build: ${installed:0:7}"
    [[ -f $log ]] && { echo "--- recent log"; tail -n 8 "$log"; }
    exit 0 ;;
  "") ;;
  *) echo "unknown option: $1" >&2; exit 1 ;;
esac

# launchd starts us with a bare PATH: add the places cargo, git and xcodegen live.
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
cd "$repo"
say() { echo "$(date '+%Y-%m-%d %H:%M:%S') $*"; }

# One check at a time: a slow build can outlast the interval.
lock="${TMPDIR:-/tmp}/hours-autoupdate.lock"
if ! mkdir "$lock" 2>/dev/null; then
  # A lock older than an hour belongs to a check that died.
  if [[ -n $(find "$lock" -maxdepth 0 -mmin +60 2>/dev/null) ]]; then
    rm -rf "$lock"; mkdir "$lock"
  else
    exit 0
  fi
fi
trap 'rm -rf "$lock"' EXIT

git fetch --quiet origin main 2>/dev/null || exit 0  # Offline: try again next time.
remote=$(git rev-parse origin/main)
installed=$(plutil -extract HoursCommit raw "$HOME/Applications/Hours.app/Contents/Info.plist" 2>/dev/null || echo none)
[[ $installed == "$remote" ]] && exit 0

# A build that failed is not retried until there's a newer commit.
failed_file="$state/update-failed"
[[ -f $failed_file && $(cat "$failed_file") == "$remote" ]] && exit 0

branch=$(git symbolic-ref --short -q HEAD || echo detached)
if [[ $branch != main ]]; then say "skipped: on $branch, not main"; exit 0; fi
if [[ -n $(git status --porcelain --untracked-files=no) ]]; then say "skipped: uncommitted changes"; exit 0; fi
if [[ -n $(git rev-list origin/main..HEAD) ]]; then say "skipped: local commits not pushed"; exit 0; fi

before=$(git rev-parse HEAD)
git merge --quiet --ff-only origin/main
say "updating ${installed:0:7} → ${remote:0:7}"

mkdir -p "$state"
if ! scripts/bundle.sh --install; then
  echo "$remote" > "$failed_file"
  say "build failed; will retry when there's a newer commit"
  exit 1
fi
rm -f "$failed_file"

# The iCloud helper only rebuilds when its code changed, and only on Macs
# where it's installed (it needs Xcode and your developer account).
since=$installed
git cat-file -e "$since^{commit}" 2>/dev/null || since=$before
if [[ -d "$HOME/Applications/Hours Sync.app" ]] \
   && ! git diff --quiet "$since" "$remote" -- apple crates/core crates/ffi; then
  scripts/install-sync.sh || say "Hours Sync rebuild failed; the old helper keeps running"
fi
say "installed ${remote:0:7}"
}

main "$@"
exit
