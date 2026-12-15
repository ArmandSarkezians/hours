//! Hours: an hour-by-hour daily planner.

mod keymap;
mod settings;
mod store;
mod theme;
mod ui;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{prelude::*, *};

use crate::store::Store;
use crate::ui::Workspace;

actions!(hours, [Quit, OpenSettings]);

fn data_path() -> PathBuf {
    if let Ok(path) = std::env::var("HOURS_DB") {
        return PathBuf::from(path);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Hours")
        .join("hours.db")
}

fn main() {
    let path = data_path();
    let store = match Store::open(&path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("hours: could not open {}: {err:#}", path.display());
            std::process::exit(1);
        }
    };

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

        let bounds = Bounds::centered(None, size(px(1440.), px(880.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Hours".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.), px(14.))),
            }),
            window_min_size: Some(size(px(720.), px(480.))),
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
