//! Swift's view of hours-core, generated with UniFFI.
//!
//! `Planner` wraps a `Store` behind a mutex. Days, columns and cards cross
//! as plain records with string keys (`todo`, `h09`, `done`, `sidebar`;
//! days as `YYYY-MM-DD`), so Swift never sees Rust types.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{Local, NaiveDate, Timelike as _};
use hours_core::model::{default_color_name, hour_label};
use hours_core::{Card, ColumnKey, Store, SyncRecord};

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
pub enum PlannerError {
    Failed { message: String },
}

impl std::error::Error for PlannerError {}

impl std::fmt::Display for PlannerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlannerError::Failed { message } => f.write_str(message),
        }
    }
}

impl From<anyhow::Error> for PlannerError {
    fn from(err: anyhow::Error) -> Self {
        PlannerError::Failed {
            message: format!("{err:#}"),
        }
    }
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct CardInfo {
    pub id: i64,
    pub uid: String,
    pub title: String,
    pub description: String,
    /// `todo`, `h09`…, `done` or `sidebar`.
    pub column: String,
    /// `YYYY-MM-DD`, or `None` for long-running tasks.
    pub day: Option<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct ColumnInfo {
    pub key: String,
    /// "To-Do", "9am – 10am", "Done".
    pub title: String,
    /// Palette color name: `green`, `yellow`, `red`, …
    pub color: String,
    /// This is the current hour of today.
    pub is_now: bool,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SyncCard {
    pub uid: String,
    pub title: String,
    pub description: String,
    pub day: Option<String>,
    pub column: String,
    pub position: f64,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    pub updated_at: i64,
    pub deleted: bool,
}

#[derive(uniffi::Record, Clone, Debug)]
pub struct SyncAck {
    pub uid: String,
    pub updated_at: i64,
}

impl From<SyncRecord> for SyncCard {
    fn from(r: SyncRecord) -> Self {
        Self {
            uid: r.uid,
            title: r.title,
            description: r.description,
            day: r.day,
            column: r.column,
            position: r.position,
            created_at: r.created_at,
            completed_at: r.completed_at,
            updated_at: r.updated_at,
            deleted: r.deleted,
        }
    }
}

impl From<SyncCard> for SyncRecord {
    fn from(r: SyncCard) -> Self {
        Self {
            uid: r.uid,
            title: r.title,
            description: r.description,
            day: r.day,
            column: r.column,
            position: r.position,
            created_at: r.created_at,
            completed_at: r.completed_at,
            updated_at: r.updated_at,
            deleted: r.deleted,
        }
    }
}

fn info(card: &Card) -> CardInfo {
    CardInfo {
        id: card.id,
        uid: card.uid.clone(),
        title: card.title.clone(),
        description: card.description.clone(),
        column: card.column.as_db(),
        day: card.day.map(|d| d.to_string()),
    }
}

fn parse_day(day: &str) -> Result<NaiveDate, PlannerError> {
    day.parse().map_err(|_| PlannerError::Failed {
        message: format!("bad day `{day}`"),
    })
}

fn parse_column(column: &str) -> Result<ColumnKey, PlannerError> {
    ColumnKey::from_db(column).ok_or_else(|| PlannerError::Failed {
        message: format!("bad column `{column}`"),
    })
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[derive(uniffi::Object)]
pub struct Planner {
    store: Mutex<Store>,
}

impl Planner {
    fn store(&self) -> MutexGuard<'_, Store> {
        // A panic while holding the lock leaves the store usable; recover it.
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The configured hour range (settings shared with the Mac app).
    fn hour_range(store: &Store) -> (u8, u8) {
        let (mut start, mut end) = (9u8, 17u8);
        for (key, value) in store.db().all_settings().unwrap_or_default() {
            match key.as_str() {
                "start_hour" => start = value.parse().unwrap_or(start).min(23),
                "end_hour" => end = value.parse().unwrap_or(end).clamp(1, 24),
                _ => {}
            }
        }
        if end <= start {
            end = (start + 1).min(24);
        }
        (start, end)
    }
}

#[uniffi::export]
impl Planner {
    /// Opens (or creates) the database file and moves unfinished cards from
    /// earlier days to today.
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Arc<Self>, PlannerError> {
        let mut store = Store::open(Path::new(&path))?;
        store.rollover(today());
        Ok(Arc::new(Self {
            store: Mutex::new(store),
        }))
    }

    pub fn today(&self) -> String {
        today().to_string()
    }

    /// Run after midnight or when the app comes back to the foreground.
    pub fn rollover(&self) -> u32 {
        self.store().rollover(today()) as u32
    }

    /// Re-reads after another process wrote to the file. Returns whether
    /// anything changed.
    pub fn reload_if_changed(&self) -> bool {
        self.store().reload_if_changed()
    }

    /// To-Do, the configured hours plus any hour holding cards, then Done.
    pub fn columns(&self, day: String) -> Result<Vec<ColumnInfo>, PlannerError> {
        let day = parse_day(&day)?;
        let mut store = self.store();
        store.ensure_day(day);
        let (start, end) = Self::hour_range(&store);
        let mut hours: Vec<u8> = (start..end).collect();
        hours.extend(store.occupied_hours(day));
        hours.sort_unstable();
        hours.dedup();
        let custom: Vec<(String, String)> = store.db().column_colors().unwrap_or_default();
        let now = (day == today()).then(|| Local::now().hour() as u8);
        let columns = std::iter::once(ColumnKey::Todo)
            .chain(hours.into_iter().map(ColumnKey::Hour))
            .chain(std::iter::once(ColumnKey::Done));
        Ok(columns
            .map(|column| {
                let key = column.as_db();
                let color = custom
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, c)| c.clone())
                    .unwrap_or_else(|| default_color_name(column).to_string());
                ColumnInfo {
                    is_now: matches!(column, ColumnKey::Hour(h) if Some(h) == now),
                    title: column.title(),
                    key,
                    color,
                }
            })
            .collect())
    }

    /// All of a day's cards, in column then position order.
    pub fn day_cards(&self, day: String) -> Result<Vec<CardInfo>, PlannerError> {
        let day = parse_day(&day)?;
        let mut store = self.store();
        store.ensure_day(day);
        let mut cards: Vec<Card> = [ColumnKey::Todo, ColumnKey::Done]
            .into_iter()
            .chain((0..24).map(ColumnKey::Hour))
            .flat_map(|c| store.column(day, c).cloned().collect::<Vec<_>>())
            .collect();
        cards.sort_by(|a, b| {
            a.column
                .cmp(&b.column)
                .then(a.position.total_cmp(&b.position))
        });
        Ok(cards.iter().map(info).collect())
    }

    pub fn sidebar(&self) -> Vec<CardInfo> {
        self.store().sidebar().iter().map(info).collect()
    }

    pub fn card(&self, id: i64) -> Option<CardInfo> {
        self.store().db().card(id).ok().flatten().as_ref().map(info)
    }

    pub fn create(
        &self,
        title: String,
        description: String,
        day: Option<String>,
        column: String,
    ) -> Result<i64, PlannerError> {
        let day = day.as_deref().map(parse_day).transpose()?;
        let column = parse_column(&column)?;
        let id = self.store().create(title, description, day, column);
        if id == 0 {
            return Err(PlannerError::Failed {
                message: "could not save the card".into(),
            });
        }
        Ok(id)
    }

    pub fn update_text(&self, id: i64, title: String, description: String) {
        let mut store = self.store();
        Self::load(&mut store, id);
        store.update_text(id, title, description);
    }

    /// Moves a card to a day and column, before `before` (or to the end).
    pub fn move_card(
        &self,
        id: i64,
        day: Option<String>,
        column: String,
        before: Option<i64>,
    ) -> Result<(), PlannerError> {
        let day = day.as_deref().map(parse_day).transpose()?;
        let column = parse_column(&column)?;
        let mut store = self.store();
        Self::load(&mut store, id);
        store.move_card(id, day, column, before);
        Ok(())
    }

    pub fn delete(&self, id: i64) {
        let mut store = self.store();
        Self::load(&mut store, id);
        store.delete(id);
    }

    pub fn undo(&self) -> bool {
        self.store().undo()
    }

    pub fn redo(&self) -> bool {
        self.store().redo()
    }

    pub fn search(&self, query: String) -> Vec<CardInfo> {
        self.store()
            .search(query.trim(), 200)
            .iter()
            .map(info)
            .collect()
    }

    /// "9am" for `h09`, for compact labels.
    pub fn hour_label(&self, hour: u8) -> String {
        hour_label(hour)
    }

    // ---- sync ---------------------------------------------------------------

    pub fn pending_sync(&self) -> Result<Vec<SyncCard>, PlannerError> {
        Ok(self
            .store()
            .db()
            .pending_sync()?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    pub fn mark_synced(&self, sent: Vec<SyncAck>) -> Result<(), PlannerError> {
        let sent: Vec<(String, i64)> = sent.into_iter().map(|a| (a.uid, a.updated_at)).collect();
        self.store().db().mark_synced(&sent)?;
        Ok(())
    }

    /// Applies records from iCloud; returns how many changed something.
    pub fn apply_remote(&self, records: Vec<SyncCard>) -> Result<u32, PlannerError> {
        let records: Vec<SyncRecord> = records.into_iter().map(Into::into).collect();
        Ok(self.store().apply_remote(&records)? as u32)
    }

    pub fn sync_token(&self) -> Option<String> {
        self.store().db().sync_token()
    }

    pub fn set_sync_token(&self, token: Option<String>) -> Result<(), PlannerError> {
        self.store().db().set_sync_token(token.as_deref())?;
        Ok(())
    }
}

impl Planner {
    /// Store mutations look cards up among loaded days; load the card's.
    fn load(store: &mut Store, id: i64) {
        if let Ok(Some(card)) = store.db().card(id)
            && let Some(day) = card.day
        {
            store.ensure_day(day);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_through_the_api() {
        let dir = std::env::temp_dir().join(format!("hours-ffi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        let _ = std::fs::remove_file(&path);
        let p = Planner::open(path.to_string_lossy().into()).unwrap();
        let day = p.today();

        let cols = p.columns(day.clone()).unwrap();
        assert_eq!(cols.first().unwrap().key, "todo");
        assert_eq!(cols.last().unwrap().key, "done");
        assert_eq!(cols[1].title, "9am – 10am");
        assert_eq!(cols[1].color, "yellow");

        let a = p
            .create("A".into(), "".into(), Some(day.clone()), "todo".into())
            .unwrap();
        let b = p
            .create("B".into(), "".into(), Some(day.clone()), "todo".into())
            .unwrap();
        p.move_card(b, Some(day.clone()), "todo".into(), Some(a))
            .unwrap();
        let titles: Vec<String> = p
            .day_cards(day.clone())
            .unwrap()
            .into_iter()
            .map(|c| c.title)
            .collect();
        assert_eq!(titles, ["B", "A"]);

        p.move_card(a, Some(day.clone()), "h14".into(), None)
            .unwrap();
        assert!(
            p.columns(day.clone())
                .unwrap()
                .iter()
                .any(|c| c.key == "h14")
        );
        assert_eq!(p.pending_sync().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
