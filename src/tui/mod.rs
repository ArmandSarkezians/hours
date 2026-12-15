//! `hours tui`: the planner in a terminal, for a cmux (or any) tab.
//!
//! The same data as the app (one SQLite file) in the app's narrow layout:
//! the day's columns stacked vertically, with long-running tasks in a pane
//! on the left. Both can run at once; each picks up the other's changes
//! within a second.

mod input;
mod view;

use std::time::Duration;

use anyhow::Result;
use chrono::{Duration as Days, NaiveDate};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::settings::Settings;
use crate::store::{Card, CardId, ColumnKey, Store};
use input::TextInput;

/// How often to check the file for changes and the clock for midnight.
const POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Board,
    Sidebar,
}

enum Edit {
    NewCard { day: NaiveDate, column: ColumnKey },
    NewLong,
    Title(CardId),
    Description(CardId),
}

enum Mode {
    Normal,
    Input {
        edit: Edit,
        text: TextInput,
    },
    ConfirmDelete(CardId),
    Search {
        text: TextInput,
        results: Vec<Card>,
        selected: usize,
    },
    Help,
}

/// One selectable row on the board: a card, or an empty column's header
/// (so you can select an empty hour and add to it).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Slot {
    column: ColumnKey,
    card: Option<CardId>,
}

pub struct App {
    store: Store,
    settings: Settings,
    today: NaiveDate,
    day: NaiveDate,
    pane: Pane,
    sidebar_open: bool,
    /// Selected board slot and sidebar row. Kept by identity, not index, so
    /// they survive reloads.
    board_sel: Option<Slot>,
    sidebar_sel: Option<CardId>,
    /// First visible board line.
    scroll: u16,
    mode: Mode,
    message: Option<String>,
    quit: bool,
}

pub fn run(mut store: Store, today: NaiveDate) -> Result<()> {
    store.rollover(today);
    store.ensure_day(today);
    let settings = Settings::load(store.db());
    let mut app = App {
        store,
        settings,
        today,
        day: today,
        pane: Pane::Board,
        sidebar_open: true,
        board_sel: None,
        sidebar_sel: None,
        scroll: 0,
        mode: Mode::Normal,
        message: None,
        quit: false,
    };
    app.fix_selection();

    let mut terminal = ratatui::init();
    let result = (|| -> Result<()> {
        while !app.quit {
            terminal.draw(|frame| view::draw(frame, &mut app))?;
            if event::poll(POLL)? {
                match event::read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => app.on_key(key),
                    _ => {}
                }
            }
            app.tick();
        }
        Ok(())
    })();
    ratatui::restore();
    result
}

impl App {
    // ---- data ---------------------------------------------------------------

    /// To-Do, the configured hours plus any hour holding cards, then Done.
    fn columns(&self) -> Vec<ColumnKey> {
        let mut hours: Vec<u8> = self.settings.hours().collect();
        hours.extend(self.store.occupied_hours(self.day));
        hours.sort_unstable();
        hours.dedup();
        std::iter::once(ColumnKey::Todo)
            .chain(hours.into_iter().map(ColumnKey::Hour))
            .chain(std::iter::once(ColumnKey::Done))
            .collect()
    }

    fn cards(&self, column: ColumnKey) -> Vec<Card> {
        self.store.column(self.day, column).cloned().collect()
    }

    fn slots(&self) -> Vec<Slot> {
        let mut slots = Vec::new();
        for column in self.columns() {
            let cards = self.cards(column);
            if cards.is_empty() {
                slots.push(Slot { column, card: None });
            }
            slots.extend(cards.iter().map(|c| Slot {
                column,
                card: Some(c.id),
            }));
        }
        slots
    }

    /// Keeps the selections pointing at something that exists.
    fn fix_selection(&mut self) {
        let slots = self.slots();
        let valid = self.board_sel.is_some_and(|s| slots.contains(&s));
        if !valid {
            // A card that moved or a column that filled: find it again.
            let by_card = self
                .board_sel
                .and_then(|s| s.card)
                .and_then(|id| slots.iter().find(|s| s.card == Some(id)).copied());
            let by_column = self
                .board_sel
                .and_then(|sel| slots.iter().find(|s| s.column == sel.column).copied());
            self.board_sel = by_card.or(by_column).or(slots.first().copied());
        }
        let sidebar = self.store.sidebar();
        if !self
            .sidebar_sel
            .is_some_and(|id| sidebar.iter().any(|c| c.id == id))
        {
            self.sidebar_sel = sidebar.first().map(|c| c.id);
        }
    }

    fn selected_card(&self) -> Option<CardId> {
        match self.pane {
            Pane::Board => self.board_sel.and_then(|s| s.card),
            Pane::Sidebar => self.sidebar_sel,
        }
    }

    fn tick(&mut self) {
        if self.store.reload_if_changed() {
            self.store.ensure_day(self.day);
            self.fix_selection();
            if let Mode::Search {
                text,
                results,
                selected,
            } = &mut self.mode
            {
                *results = self.store.search(text.value(), 200);
                *selected = (*selected).min(results.len().saturating_sub(1));
            }
        }
        let now = crate::ui::today();
        if now != self.today {
            let was_today = self.day == self.today;
            self.today = now;
            self.store.rollover(now);
            if was_today {
                self.go_to_day(now);
            }
        }
    }

    fn go_to_day(&mut self, day: NaiveDate) {
        self.day = day;
        self.store.ensure_day(day);
        self.board_sel = None;
        self.scroll = 0;
        self.fix_selection();
    }

    fn say(&mut self, message: impl Into<String>) {
        self.message = Some(message.into());
    }

    // ---- keys ---------------------------------------------------------------

    fn on_key(&mut self, key: KeyEvent) {
        self.message = None;
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return;
        }
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Normal => self.on_normal_key(key),
            Mode::Help => {}
            Mode::ConfirmDelete(id) => {
                if matches!(key.code, KeyCode::Char('y') | KeyCode::Enter) {
                    self.store.delete(id);
                    self.fix_selection();
                    self.say("Deleted. u to undo");
                }
            }
            Mode::Input { edit, mut text } => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => self.finish_edit(edit, text.value().trim().to_string()),
                _ => {
                    text.on_key(key);
                    self.mode = Mode::Input { edit, text };
                }
            },
            Mode::Search {
                mut text,
                mut results,
                mut selected,
            } => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    if let Some(card) = results.get(selected).cloned() {
                        self.reveal(&card);
                    }
                }
                KeyCode::Down | KeyCode::Tab => {
                    selected = (selected + 1).min(results.len().saturating_sub(1));
                    self.mode = Mode::Search {
                        text,
                        results,
                        selected,
                    };
                }
                KeyCode::Up | KeyCode::BackTab => {
                    selected = selected.saturating_sub(1);
                    self.mode = Mode::Search {
                        text,
                        results,
                        selected,
                    };
                }
                _ => {
                    if text.on_key(key) {
                        results = if text.value().trim().is_empty() {
                            Vec::new()
                        } else {
                            self.store.search(text.value().trim(), 200)
                        };
                        selected = 0;
                    }
                    self.mode = Mode::Search {
                        text,
                        results,
                        selected,
                    };
                }
            },
        }
    }

    fn on_normal_key(&mut self, key: KeyEvent) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.mode = Mode::Help,

            // Selection
            KeyCode::Char('j') | KeyCode::Down if alt => self.reorder(1),
            KeyCode::Char('k') | KeyCode::Up if alt => self.reorder(-1),
            KeyCode::Char('J') => self.shift_column(1),
            KeyCode::Char('K') => self.shift_column(-1),
            KeyCode::Down if shift => self.shift_column(1),
            KeyCode::Up if shift => self.shift_column(-1),
            KeyCode::Char('j') | KeyCode::Down => self.select(1),
            KeyCode::Char('k') | KeyCode::Up => self.select(-1),
            KeyCode::Char('g') | KeyCode::Home => self.select(isize::MIN / 2),
            KeyCode::Char('G') | KeyCode::End => self.select(isize::MAX / 2),
            KeyCode::Tab | KeyCode::BackTab => {
                self.sidebar_open = true;
                self.pane = if self.pane == Pane::Board {
                    Pane::Sidebar
                } else {
                    Pane::Board
                };
            }
            KeyCode::Char('s') | KeyCode::Char('\\') => {
                self.sidebar_open = !self.sidebar_open;
                if !self.sidebar_open {
                    self.pane = Pane::Board;
                }
            }

            // Days
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('[') => {
                self.go_to_day(self.day - Days::days(1))
            }
            KeyCode::Char('l') | KeyCode::Right | KeyCode::Char(']') => {
                self.go_to_day(self.day + Days::days(1))
            }
            KeyCode::Char('t') => self.go_to_day(self.today),

            // Cards
            KeyCode::Char('n') | KeyCode::Char('a') => self.new_card(),
            KeyCode::Char('N') | KeyCode::Char('A') => self.begin(Edit::NewLong, ""),
            KeyCode::Enter | KeyCode::Char('e') => {
                if let Some(id) = self.selected_card() {
                    let title = self
                        .store
                        .get(id)
                        .map(|c| c.title.clone())
                        .unwrap_or_default();
                    self.begin(Edit::Title(id), &title);
                } else {
                    self.new_card();
                }
            }
            KeyCode::Char('E') | KeyCode::Char('d') => {
                if let Some(id) = self.selected_card() {
                    let desc = self
                        .store
                        .get(id)
                        .map(|c| c.description.clone())
                        .unwrap_or_default();
                    // One line in the terminal; newlines show as " / ".
                    self.begin(Edit::Description(id), &desc.replace('\n', " / "));
                }
            }
            KeyCode::Char(' ') | KeyCode::Char('x') => self.toggle_done(),
            KeyCode::Char('>') => self.send_to_tomorrow(),
            KeyCode::Char('m') => self.toggle_long_running(),
            KeyCode::Char('D') | KeyCode::Delete | KeyCode::Backspace => {
                if let Some(id) = self.selected_card() {
                    self.mode = Mode::ConfirmDelete(id);
                }
            }
            KeyCode::Char('u') => {
                if self.store.undo() {
                    self.fix_selection();
                    self.say("Undone");
                }
            }
            KeyCode::Char('U') => self.redo(),
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => self.redo(),
            KeyCode::Char('/') => {
                self.mode = Mode::Search {
                    text: TextInput::new(""),
                    results: Vec::new(),
                    selected: 0,
                }
            }
            _ => {}
        }
    }

    fn redo(&mut self) {
        if self.store.redo() {
            self.fix_selection();
            self.say("Redone");
        }
    }

    fn select(&mut self, delta: isize) {
        match self.pane {
            Pane::Board => {
                let slots = self.slots();
                let ix = self
                    .board_sel
                    .and_then(|s| slots.iter().position(|x| *x == s))
                    .unwrap_or(0);
                let next = (ix as isize + delta).clamp(0, slots.len() as isize - 1);
                self.board_sel = slots.get(next as usize).copied();
            }
            Pane::Sidebar => {
                let ids: Vec<CardId> = self.store.sidebar().iter().map(|c| c.id).collect();
                if ids.is_empty() {
                    return;
                }
                let ix = self
                    .sidebar_sel
                    .and_then(|id| ids.iter().position(|x| *x == id))
                    .unwrap_or(0);
                let next = (ix as isize + delta).clamp(0, ids.len() as isize - 1);
                self.sidebar_sel = Some(ids[next as usize]);
            }
        }
    }

    /// Moves the selected card to the next or previous column.
    fn shift_column(&mut self, delta: isize) {
        let (
            Pane::Board,
            Some(Slot {
                column,
                card: Some(id),
            }),
        ) = (self.pane, self.board_sel)
        else {
            return;
        };
        let columns = self.columns();
        let ix = columns.iter().position(|c| *c == column).unwrap_or(0) as isize;
        let Some(&target) = columns.get((ix + delta).clamp(0, columns.len() as isize - 1) as usize)
        else {
            return;
        };
        if target != column {
            self.store.move_card(id, Some(self.day), target, None);
            self.board_sel = Some(Slot {
                column: target,
                card: Some(id),
            });
            self.fix_selection();
        }
    }

    /// Moves the selected card up or down within its column.
    fn reorder(&mut self, delta: isize) {
        let (day, column, id, siblings) = match self.pane {
            Pane::Board => {
                let Some(Slot {
                    column,
                    card: Some(id),
                }) = self.board_sel
                else {
                    return;
                };
                (Some(self.day), column, id, self.cards(column))
            }
            Pane::Sidebar => {
                let Some(id) = self.sidebar_sel else { return };
                (None, ColumnKey::Sidebar, id, self.store.sidebar().to_vec())
            }
        };
        let Some(ix) = siblings.iter().position(|c| c.id == id) else {
            return;
        };
        // The card goes before the one that will follow it.
        let before = match delta {
            -1 if ix > 0 => Some(siblings[ix - 1].id),
            1 if ix + 1 < siblings.len() => siblings.get(ix + 2).map(|c| c.id),
            _ => return,
        };
        self.store.move_card(id, day, column, before);
    }

    fn toggle_done(&mut self) {
        let Some(id) = self.selected_card() else {
            return;
        };
        let Some(card) = self.store.get(id).cloned() else {
            return;
        };
        let target = if card.column == ColumnKey::Done {
            ColumnKey::Todo
        } else {
            ColumnKey::Done
        };
        let day = card.day.or(Some(self.day));
        self.store.move_card(id, day, target, None);
        if self.pane == Pane::Board {
            self.board_sel = Some(Slot {
                column: target,
                card: Some(id),
            });
        }
        self.fix_selection();
    }

    fn send_to_tomorrow(&mut self) {
        let Some(id) = self.selected_card() else {
            return;
        };
        let next = self.day + Days::days(1);
        self.store.move_card(id, Some(next), ColumnKey::Todo, None);
        self.fix_selection();
        self.say(format!("Moved to {}", next.format("%a %b %-d")));
    }

    /// Board card → long-running sidebar; sidebar task → today's To-Do.
    fn toggle_long_running(&mut self) {
        match self.pane {
            Pane::Board => {
                let Some(Slot { card: Some(id), .. }) = self.board_sel else {
                    return;
                };
                self.store.move_card(id, None, ColumnKey::Sidebar, None);
                self.sidebar_sel = Some(id);
                self.say("Moved to long-running");
            }
            Pane::Sidebar => {
                let Some(id) = self.sidebar_sel else { return };
                self.store
                    .move_card(id, Some(self.day), ColumnKey::Todo, None);
                self.board_sel = Some(Slot {
                    column: ColumnKey::Todo,
                    card: Some(id),
                });
                self.say("Moved to To-Do");
            }
        }
        self.fix_selection();
    }

    fn new_card(&mut self) {
        match self.pane {
            Pane::Sidebar => self.begin(Edit::NewLong, ""),
            Pane::Board => {
                let column = self.board_sel.map(|s| s.column).unwrap_or(ColumnKey::Todo);
                self.begin(
                    Edit::NewCard {
                        day: self.day,
                        column,
                    },
                    "",
                );
            }
        }
    }

    fn begin(&mut self, edit: Edit, initial: &str) {
        self.mode = Mode::Input {
            edit,
            text: TextInput::new(initial),
        };
    }

    fn finish_edit(&mut self, edit: Edit, value: String) {
        match edit {
            Edit::NewCard { day, column } => {
                if value.is_empty() {
                    return;
                }
                let id = self.store.create(value, String::new(), Some(day), column);
                self.pane = Pane::Board;
                self.board_sel = Some(Slot {
                    column,
                    card: Some(id),
                });
            }
            Edit::NewLong => {
                if value.is_empty() {
                    return;
                }
                let id = self
                    .store
                    .create(value, String::new(), None, ColumnKey::Sidebar);
                self.sidebar_open = true;
                self.pane = Pane::Sidebar;
                self.sidebar_sel = Some(id);
            }
            Edit::Title(id) => {
                let Some(card) = self.store.get(id).cloned() else {
                    return;
                };
                if !value.is_empty() {
                    self.store.update_text(id, value, card.description);
                }
            }
            Edit::Description(id) => {
                let Some(card) = self.store.get(id).cloned() else {
                    return;
                };
                self.store
                    .update_text(id, card.title, value.replace(" / ", "\n"));
            }
        }
        self.fix_selection();
    }

    /// Jumps to a search result.
    fn reveal(&mut self, card: &Card) {
        match card.day {
            Some(day) => {
                self.go_to_day(day);
                self.pane = Pane::Board;
                self.board_sel = Some(Slot {
                    column: card.column,
                    card: Some(card.id),
                });
            }
            None => {
                self.sidebar_open = true;
                self.pane = Pane::Sidebar;
                self.sidebar_sel = Some(card.id);
            }
        }
        self.fix_selection();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Db;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn app() -> App {
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let mut store = Store::with_db(Db::in_memory().unwrap()).unwrap();
        store.create(
            "Plan happy hour".into(),
            "for Friday".into(),
            Some(today),
            ColumnKey::Todo,
        );
        store.create(
            "Standup".into(),
            String::new(),
            Some(today),
            ColumnKey::Hour(9),
        );
        store.create("Learn GPUI".into(), String::new(), None, ColumnKey::Sidebar);
        store.create(
            "Write the quarterly planning doc and send it to the whole team before the Thursday review meeting".into(),
            "Include the hiring plan, the roadmap changes, and the budget numbers from finance so nobody is surprised".into(),
            Some(today),
            ColumnKey::Hour(11),
        );
        let settings = Settings::load(store.db());
        let mut app = App {
            store,
            settings,
            today,
            day: today,
            pane: Pane::Board,
            sidebar_open: true,
            board_sel: None,
            sidebar_sel: None,
            scroll: 0,
            mode: Mode::Normal,
            message: None,
            quit: false,
        };
        app.store.ensure_day(today);
        app.fix_selection();
        app
    }

    fn press(app: &mut App, keys: &str) {
        for c in keys.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                '\x1b' => KeyCode::Esc,
                '\t' => KeyCode::Tab,
                c => KeyCode::Char(c),
            };
            let mods = if c.is_ascii_uppercase() {
                KeyModifiers::SHIFT
            } else {
                KeyModifiers::NONE
            };
            app.on_key(KeyEvent::new(code, mods));
        }
    }

    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| view::draw(f, app)).unwrap();
        let buf = terminal.backend().buffer().clone();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn add_move_done_and_search() {
        let mut app = app();
        // New card in To-Do, then move it two columns right (into 10am).
        press(&mut app, "nWrite report\n");
        let id = app.board_sel.unwrap().card.unwrap();
        press(&mut app, "JJ");
        assert_eq!(app.store.get(id).unwrap().column, ColumnKey::Hour(10));
        // Done, then undo.
        press(&mut app, " ");
        assert_eq!(app.store.get(id).unwrap().column, ColumnKey::Done);
        press(&mut app, "u");
        assert_eq!(app.store.get(id).unwrap().column, ColumnKey::Hour(10));
        // Long-running task onto today's To-Do.
        press(&mut app, "\tm");
        assert!(app.store.sidebar().is_empty());
        // Search jumps to the card.
        press(&mut app, "/report\n");
        assert_eq!(app.board_sel.unwrap().card, Some(id));

        let wide = screen(&mut app, 100, 30);
        println!("{wide}\n");
        assert!(wide.contains("Tuesday, December 15"));
        assert!(wide.contains("Write report"));
        let narrow = screen(&mut app, 50, 30);
        println!("{narrow}");
        assert!(narrow.contains("To-Do"));
        // A long title being typed wraps in the status area, cursor visible.
        press(
            &mut app,
            "nThis is a very long card title that keeps going well past the edge",
        );
        let typing = screen(&mut app, 50, 30);
        println!("{typing}");
        assert!(typing.contains("past the edge"));
        press(&mut app, "\x1b");
        // Long text wraps instead of running off the edge.
        assert!(narrow.contains("Thursday review"));
        for line in narrow.lines() {
            assert!(
                unicode_width::UnicodeWidthStr::width(line) <= 50,
                "overflow: {line}"
            );
        }
    }
}
