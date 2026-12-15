# Hours

<img src="assets/icon-512.png" width="128" alt="Hours icon">

A fast, local, hour-by-hour daily planner for macOS, built with Rust and [GPUI](https://gpui.rs).

- One column per hour (default 9am–5pm, configurable), plus **To-Do** and **Done**, scrolling horizontally.
- Step backward and forward through days. Anything not in **Done** rolls into the next day's To-Do.
- A sidebar of long-running tasks. Drag one onto the board to schedule it; it leaves the sidebar.
- Drag a card into the right 10% of the window to reveal the next-day strip, and drop it there to send it to the next day's To-Do.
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

## Data

Stored in `~/Library/Application Support/Hours/hours.db`. Set `HOURS_DB=/path/to/file.db` to use a different file.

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

In the card editor, `Esc` or `⌘↵` saves and closes.

## Layout

```
src/
  main.rs            app entry, window, menu
  keymap.rs          commands and configurable shortcuts
  settings.rs        persisted user settings
  theme.rs           palette (pastel/bold × light/dark)
  store/
    model.rs         Card, ColumnKey
    db.rs            SQLite schema, migrations, queries
    mod.rs           in-memory state, moves, rollover, undo/redo
  ui/
    workspace.rs     root view, selection, key handling
    header.rs        date and day navigation
    board.rs         columns and color picker
    card.rs          card view and drag payload
    sidebar.rs       long-running tasks
    next_day_zone.rs drop strip for the next day
    card_editor.rs   edit modal
    settings_panel.rs settings modal
    search.rs        header search and results
    widgets.rs       small shared elements
scripts/bundle.sh    builds Hours.app
scripts/make-icon.sh renders assets/icon.svg into assets/Hours.icns
```
