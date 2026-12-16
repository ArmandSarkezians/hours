# Hours

<img src="assets/icon-512.png" width="128" alt="Hours icon">

A fast, local, hour-by-hour daily planner for macOS, built with Rust and [GPUI](https://gpui.rs).

- One column per hour (default 9am–5pm, configurable), plus **To-Do** and **Done**, scrolling horizontally.
- Step backward and forward through days. Anything not in **Done** rolls into the next day's To-Do.
- A sidebar of long-running tasks. Drag one onto the board to schedule it; it leaves the sidebar.
- Drag a card toward the edge of the board and it scrolls, so a card can go from 9am to 4pm in a small window. Open a card and press Tomorrow › to send it to the next day's To-Do (or ⌘→).
- In the card editor, Enter saves and Esc cancels.
- Everything is draggable. Click a card to edit its title and description.
- Pastel or bold colors per column, light and dark mode (follows the system by default).
- Search across today, upcoming, past, done and long-running tasks.
- Configurable keyboard shortcuts (Settings is in the Hours menu).
- No account. Data lives in a local SQLite file.

## Build and run

Requires a recent stable Rust (`rustup update stable`; 1.94 is too old for GPUI 0.3) and Xcode for the Metal toolchain.

```bash
cargo run --release
```

Build an app bundle into `dist/Hours.app`, and optionally install it to `~/Applications` (`--debug` builds a separate "Hours Dev" app that can run beside it):

```bash
scripts/bundle.sh --install
```

## Automatic updates

Each Mac can keep itself in step with GitHub. Turn it on once per Mac:

```bash
scripts/auto-update.sh --install
```

Every 5 minutes it runs `git fetch`. When `origin/main` has a commit that isn't
installed yet, it fast-forwards this checkout and runs `scripts/bundle.sh
--install` (and `scripts/install-sync.sh` if Hours Sync is installed and its
code changed). An open Hours window keeps working and shows **Update ready ·
Restart** in the header; click it to relaunch into the new build.

It never touches work in progress: a check does nothing if the checkout isn't on
`main`, has uncommitted changes, or has commits that aren't pushed. A build that
fails is not retried until a newer commit arrives. `--status` shows the state
and recent log (`~/Library/Logs/Hours/update.log`), `--uninstall` turns it off,
and running the script with no option checks once now.

## Data

Stored in `~/Library/Application Support/Hours/hours.db`. Set `HOURS_DB=/path/to/file.db` to use a different file.

## Narrow window

Make the window narrower than 640 px (say, a quarter of the screen beside a
terminal) and the board turns into one vertical list: To-Do, each hour, Done.
The long-running sidebar becomes a drawer behind the button left of the date,
or `⌘\\`.

## In a terminal: `hours tui`

The same planner in a terminal tab (cmux, iTerm, anything), in the narrow
layout: long-running tasks on the left, the day's columns stacked on the
right. It shares the database with the app and the CLI, so all three stay
in sync within a second.

| Key | Action |
|---|---|
| `j` `k` / `↓` `↑` | Select |
| `J` `K` | Move the card to the next / previous column |
| `⌥j` `⌥k` | Reorder within the column |
| `h` `l` / `←` `→` | Previous / next day; `t` today |
| `n` / `N` | New card in the selected column / new long-running task |
| `enter` / `d` | Edit title / description |
| `space` | Mark done or reopen |
| `>` | Send to tomorrow's To-Do |
| `m` | Card to long-running, or long-running task to To-Do |
| `D` | Delete; `u` / `U` undo / redo |
| `tab` / `s` | Switch pane / show or hide long-running |
| `/` | Search; `?` all keys; `q` quit |

## Command line (for you and your agents)

`scripts/bundle.sh --install` links `hours` into `~/.local/bin`. It writes to
the same database as the app, and an open window picks changes up within a
second.

```sh
hours add "Review the auth PR" --at 2pm -d "check token refresh"
hours add "Pay rent" --day tomorrow
hours add "Learn Rust async" --long        # long-running sidebar
hours list                                 # today, by column
hours list --day fri --json
hours search rent
hours done 42
hours move 42 --at 4pm                     # or --day +1, or --long
hours edit 42 --title "New title"
hours rm 42
hours open                                 # open the app
hours tui                                  # the planner in this terminal
```

Run `hours help` for everything. To let a coding agent use it, add a line
like this to its instructions (for example `CLAUDE.md`):

> Track my tasks with the `hours` CLI: `hours add "…" --at 3pm`,
> `hours list --json`, `hours done ID`. Run `hours help` for more.

## iPhone and iCloud sync

The iPhone app (UIKit) shows a day as one vertical list, like the narrow
Mac window. Tap a card to edit it (Return saves). Long-press and drag to
move it between hours; the list scrolls near the edges. Swipe right for
done, left for Tomorrow or Delete. The tray button opens long-running
tasks; pull down to sync.

Sync uses your private iCloud database (CloudKit), so there is no account
or server. On the Mac, the small background helper Hours Sync does the
syncing; Hours.app starts it when it is installed. The newest edit of a
card wins.

```bash
scripts/install-sync.sh            # Mac helper, signed with your team
scripts/build-core.sh && (cd apple && xcodegen) && open apple/Hours.xcodeproj
```

Then run the Hours scheme on your iPhone from Xcode. Both need the Apple
Developer team set in `apple/project.yml`.

## Default shortcuts

All of these can be changed in Settings (Hours menu, or `⌘,`).

| Key | Action |
|---|---|
| `⌘F` | Search all tasks (↑ ↓ to pick, ↵ to open, esc to clear) |
| `N` / `⇧N` | New card / new long-running task |
| `← → ↑ ↓` | Move selection |
| `⌥` + arrows | Move the selected card |
| `↵` | Open the selected card |
| `⌘↵` | Mark done (or reopen) |
| `⌘→` | Send to the next day |
| `⌫` | Delete (undo with `⌘Z`) |
| `[` / `]` / `T` | Previous day / next day / today |
| `⌘\` | Toggle sidebar |
| `B` | Toggle pastel / bold |
| `⌘Z` / `⇧⌘Z` | Undo / redo |

In the card editor, `↵` (in the title) or `⌘↵` saves and closes; `Esc` cancels.

## Layout

```
src/
  main.rs            app entry, window, menu; arguments mean CLI mode
  cli.rs             the `hours` command line
  tui/               `hours tui`: state and keys, view, text input
  keymap.rs          commands and configurable shortcuts
  settings.rs        persisted user settings
  theme.rs           palette (pastel/bold × light/dark)
  ui/
    workspace.rs     root view, selection, key handling
    header.rs        sidebar toggle, date, search, day navigation
    board.rs         columns (row, or vertical list when narrow), color picker
    card.rs          card view and drag payload
    sidebar.rs       long-running tasks; drawer in narrow windows
    autoscroll.rs    scrolls the board while a card is dragged near its edge
    card_editor.rs   edit modal
    settings_panel.rs settings modal
    search.rs        header search and results
    widgets.rs       small shared elements
crates/
  core/              shared by every app: Card, SQLite, moves, rollover,
                     undo/redo, and sync.rs (newest edit wins, tombstones)
  ffi/               Swift bindings to core (UniFFI)
apple/
  project.yml        Xcode project (XcodeGen)
  iOS/               the iPhone app (UIKit)
  macOS/             Hours Sync, the Mac's iCloud helper
  Shared/            CloudSync.swift, used by both
scripts/bundle.sh    builds Hours.app
scripts/auto-update.sh pulls and reinstalls when GitHub moves (--install: every 5 min)
scripts/build-core.sh builds core for iPhone/simulator/Mac + Swift bindings
scripts/install-sync.sh builds, signs and installs Hours Sync
scripts/make-icon.sh renders assets/icon.svg (Mac and iPhone icons)
```
