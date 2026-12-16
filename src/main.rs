//! Hours: an hour-by-hour daily planner.

use hours_core as store;

mod cli;
mod keymap;
mod settings;
mod theme;
mod tui;
mod ui;
mod update;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{prelude::*, *};

use crate::store::Store;
use crate::ui::Workspace;

actions!(hours, [Quit, OpenSettings]);

/// The installed app, for `hours open`.
const BUNDLE_ID: &str = "app.hours.planner";

fn data_path() -> PathBuf {
    if let Ok(path) = std::env::var("HOURS_DB") {
        return PathBuf::from(path);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Hours")
        .join("hours.db")
}

/// `HOURS_WINDOW_SIZE=420x900` opens the window at that size.
fn initial_window_size() -> Size<Pixels> {
    std::env::var("HOURS_WINDOW_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some(size(px(w.parse().ok()?), px(h.parse().ok()?)))
        })
        .unwrap_or(size(px(1440.), px(880.)))
}

fn main() {
    // Arguments mean command-line mode. (Finder may pass `-psn_…` on launch.)
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("-psn_"))
        .collect();
    if matches!(
        args.first().map(String::as_str),
        Some("help" | "-h" | "--help")
    ) {
        println!("{}", cli::HELP);
        return;
    }
    if args.first().map(String::as_str) == Some("open") {
        let status = std::process::Command::new("open")
            .args(["-b", BUNDLE_ID])
            .status();
        std::process::exit(if status.is_ok_and(|s| s.success()) {
            0
        } else {
            1
        });
    }

    let path = data_path();
    let mut store = match Store::open(&path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("hours: could not open {}: {err:#}", path.display());
            std::process::exit(1);
        }
    };

    if args.first().map(String::as_str) == Some("tui") {
        if let Err(err) = tui::run(store, ui::today()) {
            eprintln!("hours: {err:#}");
            std::process::exit(1);
        }
        return;
    }

    if !args.is_empty() {
        let today = ui::today();
        // Same as launching the app: yesterday's unfinished cards move to today.
        store.rollover(today);
        if let Err(err) = cli::run(args, &mut store, today) {
            eprintln!("hours: {err:#}");
            std::process::exit(1);
        }
        return;
    }

    start_sync_helper();

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.set_menus(vec![Menu {
            name: "Hours".into(),
            items: vec![
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::separator(),
                MenuItem::action("Quit Hours", Quit),
            ],
            disabled: false,
        }]);

        // Menu actions reach the workspace even when nothing in it has focus.
        let workspace: Rc<RefCell<Option<WeakEntity<Workspace>>>> = Rc::default();
        cx.on_action({
            let workspace = workspace.clone();
            move |_: &OpenSettings, cx| {
                if let Some(ws) = workspace.borrow().as_ref() {
                    ws.update(cx, |ws, cx| ws.open_settings(cx)).ok();
                }
            }
        });
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let bounds = Bounds::centered(None, initial_window_size(), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Hours".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(
                    px(ui::space::TRAFFIC_LIGHT_X),
                    px(ui::space::TRAFFIC_LIGHT_Y),
                )),
            }),
            window_min_size: Some(size(px(340.), px(420.))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            let entity = cx.new(|cx| Workspace::new(store, window, cx));
            *workspace.borrow_mut() = Some(entity.downgrade());
            entity
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// Starts Hours Sync (the iCloud helper, see apple/macOS) in the background
/// if it is installed and not running. Without it, Hours stays local-only.
fn start_sync_helper() {
    if std::env::var_os("HOURS_DB").is_some() {
        return; // A test database: never sync it.
    }
    let Some(home) = std::env::var_os("HOME") else { return };
    let helper = std::path::Path::new(&home).join("Applications/Hours Sync.app");
    if helper.exists() {
        // `open` does nothing if it is already running; -g keeps focus here.
        let _ = std::process::Command::new("/usr/bin/open").arg("-g").arg(&helper).spawn();
    }
}
