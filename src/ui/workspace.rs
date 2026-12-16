//! Root view: owns the store, settings, selection and open overlays, and
//! turns key presses into commands.

use std::time::Duration;

use chrono::{Local, NaiveDate};
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::{Theme as KitTheme, ThemeMode};
use gpui_kit::{prelude::*, *};

use super::card::DraggedCard;
use super::card_editor::{CardEditor, EditTarget};
use super::search::Search;
use super::sidebar::{SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SidebarResize};
use crate::keymap::{Command, Shortcut};
use crate::settings::{Appearance, Settings};
use crate::store::{CardId, ColumnKey, Store};
use crate::theme::Theme;
use crate::update::UpdateWatch;

pub struct Workspace {
    pub(super) store: Store,
    pub(super) settings: Settings,
    pub(super) theme: Theme,
    system_dark: bool,
    pub(super) day: NaiveDate,
    pub(super) today: NaiveDate,
    /// Keyboard selection. `selected_column` is kept even when the column
    /// is empty, so `N` knows where to add.
    pub(super) selected: Option<CardId>,
    pub(super) selected_column: ColumnKey,
    pub(super) editor: Option<CardEditor>,
    pub(super) settings_open: bool,
    /// Settings row waiting for a key press to rebind.
    pub(super) recording: Option<Command>,
    pub(super) color_picker: Option<ColumnKey>,
    /// Edge auto-scroll speed while dragging a card (px per frame).
    pub(super) autoscroll: f32,
    pub(super) autoscrolling: bool,
    /// Narrow window: vertical board, sidebar as a drawer.
    pub(super) compact: bool,
    /// The sidebar drawer is showing (compact mode only, not persisted).
    pub(super) drawer_open: bool,
    /// A drag started in the drawer: it is parked off-screen until the drop.
    pub(super) drawer_stashed: bool,
    pub(super) search: Search,
    pub(super) focus: FocusHandle,
    pub(super) board_scroll: ScrollHandle,
    /// Watches for a newer build installed over this one.
    update: Option<UpdateWatch>,
    /// A newer build is installed: the header offers a restart.
    pub(super) update_ready: bool,
    _appearance: Subscription,
    _clock: Task<()>,
}

/// Below this window width the board stacks vertically.
pub const COMPACT_WIDTH: f32 = 640.;

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

impl Workspace {
    pub fn new(mut store: Store, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load(store.db());
        let today = today();
        store.rollover(today);
        store.ensure_day(today);

        let system_dark = is_dark(window.appearance());
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.system_dark = is_dark(window.appearance());
            this.apply_theme(window, cx);
        });

        // Once a second: pick up cards the `hours` command line wrote, and
        // notice midnight while the app stays open.
        let clock = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update(cx, |this, cx| {
                    if this.store.reload_if_changed() {
                        this.store.ensure_day(this.day);
                        this.selected = this.selected.filter(|id| this.store.get(*id).is_some());
                        if this.search.open {
                            this.refresh_search(cx);
                        }
                        cx.notify();
                    }
                    this.check_date(cx);
                    if !this.update_ready && this.update.as_ref().is_some_and(|u| u.ready()) {
                        this.update_ready = true;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let search = Search::new(window, cx);

        let mut this = Self {
            store,
            theme: Theme::new(system_dark, settings.bold),
            settings,
            system_dark,
            day: today,
            today,
            selected: None,
            selected_column: ColumnKey::Todo,
            editor: None,
            settings_open: false,
            recording: None,
            color_picker: None,
            autoscroll: 0.,
            autoscrolling: false,
            compact: false,
            drawer_open: false,
            drawer_stashed: false,
            search,
            focus,
            board_scroll: ScrollHandle::new(),
            _appearance: appearance,
            _clock: clock,
            update: UpdateWatch::new(),
            update_ready: false,
        };
        this.apply_theme(window, cx);
        this
    }

    // ---- theme ---------------------------------------------------------------

    pub(super) fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = match self.settings.appearance {
            Appearance::System => self.system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        };
        self.theme = Theme::new(dark, self.settings.bold);
        let mode = if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        KitTheme::change(mode, Some(window), cx);
        cx.notify();
    }

    pub(super) fn save_settings(&self) {
        self.settings.save(self.store.db());
    }

    // ---- days ----------------------------------------------------------------

    fn check_date(&mut self, cx: &mut Context<Self>) {
        let now = today();
        if now != self.today {
            let was_on_today = self.day == self.today;
            self.today = now;
            self.store.rollover(now);
            if was_on_today {
                self.go_to_day(now, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn go_to_day(&mut self, day: NaiveDate, cx: &mut Context<Self>) {
        self.day = day;
        self.store.ensure_day(day);
        self.selected = None;
        self.color_picker = None;
        cx.notify();
    }

    /// Scrolls the board so `column` is in view.
    pub(super) fn scroll_to_column(&self, column: ColumnKey) {
        if self.compact {
            return;
        }
        let Some(ix) = self.columns().iter().position(|c| *c == column) else {
            return;
        };
        let x = super::board::column_offset(ix);
        let viewport = self.board_scroll.bounds().size.width.as_f32();
        let current = -self.board_scroll.offset().x.as_f32();
        let width = super::board::COLUMN_WIDTH;
        if x < current || x + width > current + viewport {
            self.board_scroll
                .set_offset(point(px(-(x - 20.).max(0.)), px(0.)));
        }
    }

    pub(super) fn next_day(&self) -> NaiveDate {
        self.day.succ_opt().unwrap_or(self.day)
    }

    /// Board columns for the current day: To-Do, each configured hour plus
    /// any hour that still holds cards, then Done.
    pub(super) fn columns(&self) -> Vec<ColumnKey> {
        let mut hours: Vec<u8> = self.settings.hours().collect();
        hours.extend(self.store.occupied_hours(self.day));
        hours.sort_unstable();
        hours.dedup();
        std::iter::once(ColumnKey::Todo)
            .chain(hours.into_iter().map(ColumnKey::Hour))
            .chain(std::iter::once(ColumnKey::Done))
            .collect()
    }

    // ---- card actions ----------------------------------------------------------

    pub(super) fn drop_card(
        &mut self,
        id: CardId,
        column: ColumnKey,
        before: Option<CardId>,
        cx: &mut Context<Self>,
    ) {
        self.store.move_card(id, Some(self.day), column, before);
        if column != ColumnKey::Sidebar {
            self.selected = Some(id);
            self.selected_column = column;
        }
        cx.notify();
    }

    pub(super) fn send_to_next_day(&mut self, id: CardId, cx: &mut Context<Self>) {
        let next = self.next_day();
        self.store.move_card(id, Some(next), ColumnKey::Todo, None);
        if self.selected == Some(id) {
            self.selected = None;
        }
        cx.notify();
    }

    pub(super) fn open_editor(
        &mut self,
        target: EditTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, description) = match target {
            EditTarget::Existing(id) => self
                .store
                .get(id)
                .map(|c| (c.title.clone(), c.description.clone()))
                .unwrap_or_default(),
            EditTarget::New { .. } => Default::default(),
        };
        if let EditTarget::Existing(id) = target {
            self.selected = Some(id);
        }
        self.color_picker = None;
        let mut editor = CardEditor::new(target, &title, &description, window, cx);
        // Enter in the title saves and closes.
        editor.on_enter = Some(cx.subscribe_in(
            editor.title_input(),
            window,
            |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.close_editor(true, window, cx);
                }
            },
        ));
        self.editor = Some(editor);
        cx.notify();
    }

    /// Saves the open editor (if any) and closes it.
    /// Saves any open card and relaunches into the newly installed build.
    pub(super) fn restart_to_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_editor(true, window, cx);
        if let Some(update) = &self.update {
            if update.relaunch().is_ok() {
                cx.quit();
            }
        }
    }

    pub(super) fn close_editor(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.take() else {
            return;
        };
        if save {
            let (title, description) = editor.values(cx);
            match editor.target {
                EditTarget::Existing(id) => {
                    let title = if title.is_empty() {
                        "Untitled".to_string()
                    } else {
                        title
                    };
                    self.store.update_text(id, title, description);
                }
                EditTarget::New { day, column } => {
                    if !title.is_empty() || !description.is_empty() {
                        let title = if title.is_empty() {
                            "Untitled".to_string()
                        } else {
                            title
                        };
                        let id = self.store.create(title, description, day, column);
                        if column != ColumnKey::Sidebar {
                            self.selected = Some(id);
                            self.selected_column = column;
                        }
                    }
                }
            }
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn delete_card(&mut self, id: CardId, cx: &mut Context<Self>) {
        let neighbor = self.neighbor_in_column(id);
        self.store.delete(id);
        self.selected = neighbor;
        cx.notify();
    }

    fn neighbor_in_column(&self, id: CardId) -> Option<CardId> {
        let card = self.store.get(id)?;
        let ids: Vec<CardId> = self
            .store
            .column(self.day, card.column)
            .map(|c| c.id)
            .collect();
        let ix = ids.iter().position(|c| *c == id)?;
        ids.get(ix + 1)
            .or_else(|| ix.checked_sub(1).and_then(|i| ids.get(i)))
            .copied()
    }

    // ---- keyboard ----------------------------------------------------------------

    pub(super) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pressed = Shortcut::from_keystroke(&event.keystroke);

        if let Some(command) = self.recording {
            if pressed.is_modifier_only() {
                return;
            }
            if pressed.key != "escape" {
                // A key can only do one thing: unbind it elsewhere.
                let dup: Vec<Command> = self
                    .settings
                    .shortcuts
                    .iter()
                    .filter(|(c, s)| **c != command && **s == pressed)
                    .map(|(c, _)| *c)
                    .collect();
                for c in dup {
                    self.settings.shortcuts.remove(&c);
                }
                self.settings.shortcuts.insert(command, pressed);
                self.save_settings();
            }
            self.recording = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }

        // Typing in the search field must not trigger board shortcuts.
        if self.search.is_focused(window, cx) {
            return;
        }

        if self.editor.is_some() {
            // Enter in the title (handled by the editor) or ⌘↵ saves; Esc cancels.
            if pressed.cmd && pressed.key == "enter" {
                self.close_editor(true, window, cx);
                cx.stop_propagation();
            } else if pressed.key == "escape" {
                self.close_editor(false, window, cx);
                cx.stop_propagation();
            }
            return;
        }
        if self.settings_open {
            if pressed.key == "escape"
                || self.settings.command_for(&pressed) == Some(Command::OpenSettings)
            {
                self.settings_open = false;
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if pressed.key == "escape" {
            self.selected = None;
            self.color_picker = None;
            cx.notify();
            return;
        }

        if let Some(command) = self.settings.command_for(&pressed) {
            self.run(command, window, cx);
            cx.stop_propagation();
        }
    }

    /// Shows or hides the long-running sidebar: a drawer when compact,
    /// a persisted panel otherwise.
    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.compact {
            self.drawer_open = !self.drawer_open;
        } else {
            self.settings.sidebar_open = !self.settings.sidebar_open;
            self.save_settings();
        }
        cx.notify();
    }

    /// Whether the sidebar takes up space beside the board.
    pub(super) fn sidebar_docked(&self) -> bool {
        !self.compact && self.settings.sidebar_open
    }

    /// Opens the settings panel (also reached from the app menu).
    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.take() {
            // Keep the user's edits rather than dropping them.
            let (title, description) = editor.values(cx);
            if let EditTarget::Existing(id) = editor.target {
                self.store.update_text(id, title, description);
            }
        }
        self.settings_open = true;
        self.color_picker = None;
        cx.notify();
    }

    pub(super) fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let columns = self.columns();
        let col_ix = columns
            .iter()
            .position(|c| *c == self.selected_column)
            .unwrap_or(0);
        let column_ids = |this: &Self, col: ColumnKey| -> Vec<CardId> {
            this.store.column(this.day, col).map(|c| c.id).collect()
        };
        // Keep the selection honest if the card went away or moved.
        if let Some(id) = self.selected {
            match self.store.get(id) {
                Some(card) if card.day == Some(self.day) => self.selected_column = card.column,
                _ => self.selected = None,
            }
        }

        match command {
            Command::Search => self.focus_search(window, cx),
            Command::NewCard => {
                let target = EditTarget::New {
                    day: Some(self.day),
                    column: self.selected_column,
                };
                self.open_editor(target, window, cx);
            }
            Command::NewSidebarTask => {
                self.settings.sidebar_open = true;
                self.open_editor(
                    EditTarget::New {
                        day: None,
                        column: ColumnKey::Sidebar,
                    },
                    window,
                    cx,
                );
            }
            Command::SelectLeft | Command::SelectRight => {
                let next = if command == Command::SelectLeft {
                    col_ix.checked_sub(1)
                } else {
                    Some(col_ix + 1).filter(|i| *i < columns.len())
                };
                if let Some(next) = next {
                    let col = columns[next];
                    // Keep roughly the same row when moving sideways.
                    let row = self
                        .selected
                        .and_then(|id| {
                            column_ids(self, self.selected_column)
                                .iter()
                                .position(|c| *c == id)
                        })
                        .unwrap_or(0);
                    let ids = column_ids(self, col);
                    self.selected = ids.get(row.min(ids.len().saturating_sub(1))).copied();
                    self.selected_column = col;
                }
            }
            Command::SelectUp | Command::SelectDown => {
                let ids = column_ids(self, self.selected_column);
                self.selected = match self
                    .selected
                    .and_then(|id| ids.iter().position(|c| *c == id))
                {
                    None => ids.first().copied(),
                    Some(ix) if command == Command::SelectUp => {
                        ids.get(ix.saturating_sub(1)).copied()
                    }
                    Some(ix) => ids.get((ix + 1).min(ids.len() - 1)).copied(),
                };
            }
            Command::MoveLeft | Command::MoveRight => {
                let Some(id) = self.selected else { return };
                let next = if command == Command::MoveLeft {
                    col_ix.checked_sub(1)
                } else {
                    Some(col_ix + 1).filter(|i| *i < columns.len())
                };
                if let Some(next) = next {
                    self.drop_card(id, columns[next], None, cx);
                }
            }
            Command::MoveUp | Command::MoveDown => {
                let Some(id) = self.selected else { return };
                let ids = column_ids(self, self.selected_column);
                let Some(ix) = ids.iter().position(|c| *c == id) else {
                    return;
                };
                let col = self.selected_column;
                if command == Command::MoveUp && ix > 0 {
                    self.drop_card(id, col, Some(ids[ix - 1]), cx);
                } else if command == Command::MoveDown && ix + 1 < ids.len() {
                    // Before the card two below, or to the end.
                    self.drop_card(id, col, ids.get(ix + 2).copied(), cx);
                }
            }
            Command::OpenCard => {
                if let Some(id) = self.selected {
                    self.open_editor(EditTarget::Existing(id), window, cx);
                }
            }
            Command::MarkDone => {
                if let Some(id) = self.selected {
                    let to = if self.selected_column == ColumnKey::Done {
                        ColumnKey::Todo
                    } else {
                        ColumnKey::Done
                    };
                    self.drop_card(id, to, None, cx);
                }
            }
            Command::SendToTomorrow => {
                if let Some(id) = self.selected {
                    let neighbor = self.neighbor_in_column(id);
                    self.send_to_next_day(id, cx);
                    self.selected = neighbor;
                }
            }
            Command::DeleteCard => {
                if let Some(id) = self.selected {
                    self.delete_card(id, cx);
                }
            }
            Command::PrevDay => {
                let day = self.day.pred_opt().unwrap_or(self.day);
                self.go_to_day(day, cx);
            }
            Command::NextDay => self.go_to_day(self.next_day(), cx),
            Command::Today => self.go_to_day(self.today, cx),
            Command::ToggleSidebar => self.toggle_sidebar(cx),
            Command::ToggleBold => {
                self.settings.bold = !self.settings.bold;
                self.save_settings();
                self.apply_theme(window, cx);
            }
            Command::Undo => {
                self.store.undo();
            }
            Command::Redo => {
                self.store.redo();
            }
            Command::OpenSettings => self.open_settings(cx),
        }
        cx.notify();
    }
}

fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        if !cx.has_active_drag() {
            if self.drawer_stashed {
                self.drawer_stashed = false;
                self.drawer_open = false;
            }
        }
        let compact = window.viewport_size().width < px(COMPACT_WIDTH);
        if compact != self.compact {
            self.compact = compact;
            self.drawer_open = false;
            // The board switches scroll axis; start from the top/left.
            self.board_scroll.set_offset(point(px(0.), px(0.)));
        }
        div()
            .id("workspace")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DraggedCard>, _, cx| {
                    this.on_card_drag_move(event, cx);
                }),
            )
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<SidebarResize>, _, cx| {
                    let left = event.bounds.origin.x;
                    let width = (event.event.position.x - left)
                        .as_f32()
                        .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
                    if width != this.settings.sidebar_width {
                        this.settings.sidebar_width = width;
                        cx.notify();
                    }
                }),
            )
            .on_drop(cx.listener(|this, _: &SidebarResize, _, _| this.save_settings()))
            .size_full()
            .relative()
            .flex()
            .flex_row()
            .bg(theme.app_bg)
            .text_color(theme.text)
            .font_family(".SystemUIFont")
            .text_size(px(14.))
            .when(self.sidebar_docked(), |this| {
                this.child(self.render_sidebar(cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.render_header(cx))
                    .child(self.render_board(window, cx)),
            )
            .when(self.compact && self.drawer_open, |this| {
                this.child(self.render_drawer(cx))
            })
            .when_some(self.editor.as_ref(), |this, _| {
                this.child(self.render_card_editor(cx))
            })
            .when(self.search.open && self.editor.is_none(), |this| {
                this.child(self.render_search_results(cx))
            })
            .when(self.settings_open, |this| {
                this.child(self.render_settings(cx))
            })
    }
}
