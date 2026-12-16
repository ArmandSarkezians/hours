//! In-memory card state backed by SQLite.
//!
//! The UI reads only from memory. Every mutation goes through
//! [`Store::apply`], which updates memory, writes the affected rows, and
//! records the change for undo.

mod db;
pub mod model;
pub mod sync;

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use chrono::{NaiveDate, Utc};

pub use db::{Db, now_ms};
pub use sync::SyncRecord;

/// A new stable card id for sync.
pub fn new_uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub use model::{Card, CardId, ColumnKey, hour_label};

/// One row's state before and after an edit. `None` means "does not exist".
#[derive(Clone, Debug)]
struct Change {
    before: Option<Card>,
    after: Option<Card>,
}

pub struct Store {
    db: Db,
    sidebar: Vec<Card>,
    /// `PRAGMA data_version` when we last read; see `reload_if_changed`.
    data_version: i64,
    days: HashMap<NaiveDate, Vec<Card>>,
    undo: Vec<Vec<Change>>,
    redo: Vec<Vec<Change>>,
}

const UNDO_LIMIT: usize = 200;

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::with_db(Db::open(path)?)
    }

    pub fn with_db(db: Db) -> Result<Self> {
        let sidebar = db.sidebar_cards()?;
        let data_version = db.data_version()?;
        Ok(Self {
            db,
            data_version,
            sidebar,
            days: HashMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    // ---- reads -------------------------------------------------------------

    pub fn ensure_day(&mut self, day: NaiveDate) {
        if !self.days.contains_key(&day) {
            let cards = self.db.cards_for_day(day).unwrap_or_else(|err| {
                eprintln!("hours: failed to load {day}: {err:#}");
                Vec::new()
            });
            self.days.insert(day, cards);
        }
    }

    /// Re-reads from disk if another process (the `hours` command line)
    /// wrote since we last looked. Returns whether anything changed.
    /// One cheap pragma when nothing did.
    pub fn reload_if_changed(&mut self) -> bool {
        let Ok(version) = self.db.data_version() else {
            return false;
        };
        if version == self.data_version {
            return false;
        }
        self.data_version = version;
        self.reload_all();
        true
    }

    /// Drops what is cached in memory and re-reads the sidebar; days load
    /// again on demand.
    pub fn reload_all(&mut self) {
        if let Ok(sidebar) = self.db.sidebar_cards() {
            self.sidebar = sidebar;
        }
        self.days.clear();
    }

    pub fn sidebar(&self) -> &[Card] {
        &self.sidebar
    }

    /// Cards of one board column, in display order. The day must be loaded.
    pub fn column(&self, day: NaiveDate, column: ColumnKey) -> impl Iterator<Item = &Card> {
        self.days
            .get(&day)
            .into_iter()
            .flatten()
            .filter(move |c| c.column == column)
    }

    /// Hours that hold at least one card on `day`, so cards outside the
    /// configured range stay visible.
    pub fn occupied_hours(&self, day: NaiveDate) -> Vec<u8> {
        let mut hours: Vec<u8> = self
            .days
            .get(&day)
            .into_iter()
            .flatten()
            .filter_map(|c| match c.column {
                ColumnKey::Hour(h) => Some(h),
                _ => None,
            })
            .collect();
        hours.sort_unstable();
        hours.dedup();
        hours
    }

    /// Full-text-ish search over every card. Memory and the database are
    /// always in step (writes are synchronous), so the database is the
    /// source for days that are not loaded.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Card> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        self.db.search(query, limit).unwrap_or_else(|err| {
            eprintln!("hours: search failed: {err:#}");
            Vec::new()
        })
    }

    pub fn get(&self, id: CardId) -> Option<&Card> {
        self.sidebar
            .iter()
            .chain(self.days.values().flatten())
            .find(|c| c.id == id)
    }

    // ---- mutations ---------------------------------------------------------

    pub fn create(
        &mut self,
        title: String,
        description: String,
        day: Option<NaiveDate>,
        column: ColumnKey,
    ) -> CardId {
        let day = if column == ColumnKey::Sidebar {
            None
        } else {
            day
        };
        if let Some(day) = day {
            self.ensure_day(day);
        }
        let now = Utc::now().timestamp();
        let mut card = Card {
            id: 0,
            uid: new_uid(),
            title,
            description,
            day,
            position: self.end_position(day, column),
            completed_at: (column == ColumnKey::Done).then_some(now),
            column,
            created_at: now,
        };
        match self.db.insert(&card) {
            Ok(id) => card.id = id,
            Err(err) => {
                eprintln!("hours: could not save new card: {err:#}");
                return 0;
            }
        }
        let id = card.id;
        self.commit(vec![Change {
            before: None,
            after: Some(card),
        }]);
        id
    }

    pub fn update_text(&mut self, id: CardId, title: String, description: String) {
        let Some(before) = self.get(id).cloned() else {
            return;
        };
        if before.title == title && before.description == description {
            return;
        }
        let after = Card {
            title,
            description,
            ..before.clone()
        };
        self.commit(vec![Change {
            before: Some(before),
            after: Some(after),
        }]);
    }

    /// Moves a card to `column` on `day`, placed before `before` if given,
    /// otherwise at the end of the column.
    pub fn move_card(
        &mut self,
        id: CardId,
        day: Option<NaiveDate>,
        column: ColumnKey,
        before: Option<CardId>,
    ) {
        if before == Some(id) {
            return;
        }
        let Some(card) = self.get(id).cloned() else {
            return;
        };
        let day = if column == ColumnKey::Sidebar {
            None
        } else {
            day
        };
        if let Some(day) = day {
            self.ensure_day(day);
        }

        let mut changes = Vec::new();
        let position = match before {
            Some(anchor) => self.position_before(day, column, anchor, id, &mut changes),
            None => self.end_position_excluding(day, column, id),
        };

        let completed_at = match (card.column == ColumnKey::Done, column == ColumnKey::Done) {
            (false, true) => Some(Utc::now().timestamp()),
            (true, false) => None,
            _ => card.completed_at,
        };
        let after = Card {
            day,
            column,
            position,
            completed_at,
            ..card.clone()
        };
        if after == card {
            return;
        }
        changes.push(Change {
            before: Some(card),
            after: Some(after),
        });
        self.commit(changes);
    }

    pub fn delete(&mut self, id: CardId) {
        let Some(card) = self.get(id).cloned() else {
            return;
        };
        self.commit(vec![Change {
            before: Some(card),
            after: None,
        }]);
    }

    /// Moves every unfinished card from days before `today` into today's
    /// To-Do column. Not undoable: it is bookkeeping, not a user action.
    pub fn rollover(&mut self, today: NaiveDate) -> usize {
        let stale = match self.db.unfinished_before(today) {
            Ok(cards) => cards,
            Err(err) => {
                eprintln!("hours: rollover query failed: {err:#}");
                return 0;
            }
        };
        if stale.is_empty() {
            return 0;
        }
        self.ensure_day(today);
        let mut position = self.end_position(Some(today), ColumnKey::Todo);
        let changes: Vec<Change> = stale
            .into_iter()
            .map(|card| {
                let after = Card {
                    day: Some(today),
                    column: ColumnKey::Todo,
                    position,
                    ..card.clone()
                };
                position += 1.0;
                Change {
                    before: Some(card),
                    after: Some(after),
                }
            })
            .collect();
        let count = changes.len();
        self.apply(&changes, false);
        count
    }

    pub fn undo(&mut self) -> bool {
        let Some(changes) = self.undo.pop() else {
            return false;
        };
        self.apply(&changes, true);
        self.redo.push(changes);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(changes) = self.redo.pop() else {
            return false;
        };
        self.apply(&changes, false);
        self.undo.push(changes);
        true
    }

    // ---- internals ---------------------------------------------------------

    fn commit(&mut self, changes: Vec<Change>) {
        self.apply(&changes, false);
        self.undo.push(changes);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Applies changes forward, or backward when `reverse` is set.
    fn apply(&mut self, changes: &[Change], reverse: bool) {
        let ordered: Box<dyn Iterator<Item = &Change>> = if reverse {
            Box::new(changes.iter().rev())
        } else {
            Box::new(changes.iter())
        };
        for change in ordered {
            let (from, to) = if reverse {
                (&change.after, &change.before)
            } else {
                (&change.before, &change.after)
            };
            if let Some(old) = from {
                self.remove_in_memory(old.id);
            }
            let result = match to {
                Some(card) => {
                    self.insert_in_memory(card.clone());
                    self.db.upsert(card)
                }
                None => from.as_ref().map_or(Ok(()), |old| self.db.delete(old.id)),
            };
            if let Err(err) = result {
                eprintln!("hours: write failed: {err:#}");
            }
        }
    }

    fn remove_in_memory(&mut self, id: CardId) {
        self.sidebar.retain(|c| c.id != id);
        for cards in self.days.values_mut() {
            cards.retain(|c| c.id != id);
        }
    }

    fn insert_in_memory(&mut self, card: Card) {
        let list = match card.day {
            None => &mut self.sidebar,
            Some(day) => match self.days.get_mut(&day) {
                Some(list) => list,
                // Day not loaded: the DB write is enough, it loads on demand.
                None => return,
            },
        };
        let ix = list.partition_point(|c| c.position <= card.position);
        list.insert(ix, card);
    }

    fn list(&self, day: Option<NaiveDate>) -> &[Card] {
        match day {
            None => &self.sidebar,
            Some(day) => self.days.get(&day).map(Vec::as_slice).unwrap_or(&[]),
        }
    }

    fn end_position(&self, day: Option<NaiveDate>, column: ColumnKey) -> f64 {
        self.end_position_excluding(day, column, CardId::MIN)
    }

    fn end_position_excluding(
        &self,
        day: Option<NaiveDate>,
        column: ColumnKey,
        skip: CardId,
    ) -> f64 {
        self.list(day)
            .iter()
            .filter(|c| c.column == column && c.id != skip)
            .map(|c| c.position)
            .fold(0.0, f64::max)
            + 1.0
    }

    /// A position just before `anchor`. If the gap has run out, the column
    /// is renumbered and those rewrites are pushed onto `changes`.
    fn position_before(
        &self,
        day: Option<NaiveDate>,
        column: ColumnKey,
        anchor: CardId,
        moving: CardId,
        changes: &mut Vec<Change>,
    ) -> f64 {
        let siblings: Vec<&Card> = self
            .list(day)
            .iter()
            .filter(|c| c.column == column && c.id != moving)
            .collect();
        let Some(ix) = siblings.iter().position(|c| c.id == anchor) else {
            return self.end_position_excluding(day, column, moving);
        };
        let next = siblings[ix].position;
        let prev = if ix == 0 {
            next - 2.0
        } else {
            siblings[ix - 1].position
        };
        let mid = (prev + next) / 2.0;
        if mid > prev && mid < next {
            return mid;
        }
        // Renumber the column with whole-number gaps, leaving room at `ix`.
        let mut slot = 0.0;
        for (i, sibling) in siblings.iter().enumerate() {
            let position = (i as f64 + if i >= ix { 2.0 } else { 1.0 }) * 1.0;
            if i == ix {
                slot = position - 1.0;
            }
            if sibling.position != position {
                changes.push(Change {
                    before: Some((*sibling).clone()),
                    after: Some(Card {
                        position,
                        ..(*sibling).clone()
                    }),
                });
            }
        }
        slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::with_db(Db::in_memory().unwrap()).unwrap()
    }

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    fn titles(s: &Store, d: NaiveDate, col: ColumnKey) -> Vec<String> {
        s.column(d, col).map(|c| c.title.clone()).collect()
    }

    #[test]
    fn create_move_and_reorder() {
        let mut s = store();
        let d = day(14);
        let a = s.create("a".into(), "".into(), Some(d), ColumnKey::Todo);
        let b = s.create("b".into(), "".into(), Some(d), ColumnKey::Todo);
        let c = s.create("c".into(), "".into(), Some(d), ColumnKey::Todo);
        s.move_card(c, Some(d), ColumnKey::Todo, Some(a));
        assert_eq!(titles(&s, d, ColumnKey::Todo), ["c", "a", "b"]);
        s.move_card(a, Some(d), ColumnKey::Hour(9), None);
        assert_eq!(titles(&s, d, ColumnKey::Todo), ["c", "b"]);
        assert_eq!(titles(&s, d, ColumnKey::Hour(9)), ["a"]);
        s.move_card(b, Some(d), ColumnKey::Done, None);
        assert!(s.get(b).unwrap().completed_at.is_some());
    }

    #[test]
    fn many_inserts_at_front_renumber() {
        let mut s = store();
        let d = day(14);
        let first = s.create("first".into(), "".into(), Some(d), ColumnKey::Todo);
        let mut front = first;
        for i in 0..80 {
            let id = s.create(format!("{i}"), "".into(), Some(d), ColumnKey::Todo);
            s.move_card(id, Some(d), ColumnKey::Todo, Some(front));
            front = id;
        }
        let t = titles(&s, d, ColumnKey::Todo);
        assert_eq!(t.first().unwrap(), "79");
        assert_eq!(t.last().unwrap(), "first");
        assert_eq!(t.len(), 81);
    }

    #[test]
    fn undo_redo() {
        let mut s = store();
        let d = day(14);
        let a = s.create("a".into(), "".into(), Some(d), ColumnKey::Todo);
        s.move_card(a, Some(d), ColumnKey::Hour(10), None);
        assert!(s.undo());
        assert_eq!(s.get(a).unwrap().column, ColumnKey::Todo);
        assert!(s.redo());
        assert_eq!(s.get(a).unwrap().column, ColumnKey::Hour(10));
        s.delete(a);
        assert!(s.get(a).is_none());
        s.undo();
        assert!(s.get(a).is_some());
    }

    #[test]
    fn rollover_moves_unfinished_to_today_todo() {
        let mut s = store();
        let a = s.create("a".into(), "".into(), Some(day(12)), ColumnKey::Hour(9));
        let b = s.create("b".into(), "".into(), Some(day(13)), ColumnKey::Done);
        let side = s.create("side".into(), "".into(), None, ColumnKey::Sidebar);
        assert_eq!(s.rollover(day(14)), 1);
        let card = s.get(a).unwrap();
        assert_eq!((card.day, card.column), (Some(day(14)), ColumnKey::Todo));
        assert_eq!(s.get(b).unwrap().day, Some(day(13)));
        assert_eq!(s.get(side).unwrap().column, ColumnKey::Sidebar);
        assert_eq!(s.rollover(day(14)), 0);
    }

    #[test]
    fn search_finds_everything_and_escapes_wildcards() {
        let mut s = store();
        s.create(
            "Book UK flight".into(),
            "".into(),
            Some(day(1)),
            ColumnKey::Done,
        );
        s.create(
            "Gym".into(),
            "flight of stairs".into(),
            Some(day(20)),
            ColumnKey::Hour(9),
        );
        s.create(
            "Long flight plan".into(),
            "".into(),
            None,
            ColumnKey::Sidebar,
        );
        s.create(
            "100% done".into(),
            "".into(),
            Some(day(14)),
            ColumnKey::Todo,
        );
        s.create(
            "1000 done".into(),
            "".into(),
            Some(day(14)),
            ColumnKey::Todo,
        );
        let hits: Vec<String> = s
            .search("FLIGHT", 50)
            .into_iter()
            .map(|c| c.title)
            .collect();
        assert_eq!(hits.len(), 3);
        // Title matches rank above description matches.
        assert_eq!(hits.last().unwrap(), "Gym");
        let pct: Vec<String> = s.search("0%", 50).into_iter().map(|c| c.title).collect();
        assert_eq!(pct, ["100% done"]);
        assert!(s.search("   ", 50).is_empty());
    }

    #[test]
    fn sidebar_round_trip_and_persistence() {
        let path = std::env::temp_dir().join(format!("hours-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let mut s = Store::open(&path).unwrap();
            let t = s.create("long".into(), "notes".into(), None, ColumnKey::Sidebar);
            s.move_card(t, Some(day(14)), ColumnKey::Hour(11), None);
        }
        let mut s = Store::open(&path).unwrap();
        assert!(s.sidebar().is_empty());
        s.ensure_day(day(14));
        assert_eq!(titles(&s, day(14), ColumnKey::Hour(11)), ["long"]);
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod reload_tests {
    use super::*;
    use crate::model::ColumnKey;

    #[test]
    fn sees_writes_from_another_connection() {
        let dir = std::env::temp_dir().join(format!("hours-reload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        let _ = std::fs::remove_file(&path);
        let day = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();

        let mut app = Store::open(&path).unwrap();
        app.ensure_day(day);
        assert!(!app.reload_if_changed());

        let mut cli = Store::open(&path).unwrap();
        let id = cli.create(
            "from cli".into(),
            String::new(),
            Some(day),
            ColumnKey::Hour(9),
        );
        assert!(id > 0);

        assert!(app.reload_if_changed());
        app.ensure_day(day);
        assert_eq!(app.get(id).map(|c| c.title.as_str()), Some("from cli"));

        // The app's own writes do not count as outside changes.
        app.create("from app".into(), String::new(), Some(day), ColumnKey::Todo);
        assert!(!app.reload_if_changed());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
