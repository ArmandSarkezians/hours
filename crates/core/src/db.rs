//! SQLite persistence. One file, WAL mode, versioned migrations.
//!
//! Writes are tiny single-row statements. In WAL mode with
//! `synchronous = NORMAL` a commit does not fsync, so each write costs
//! microseconds and runs inline on the UI thread without a frame hitch.

use std::path::Path;

use anyhow::{Context as _, Result};
use chrono::NaiveDate;
use rusqlite::{Connection, Row, params};

use super::model::{Card, CardId, ColumnKey};

const MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE cards (
        id           INTEGER PRIMARY KEY,
        title        TEXT NOT NULL,
        description  TEXT NOT NULL DEFAULT '',
        day          TEXT,
        column_key   TEXT NOT NULL,
        position     REAL NOT NULL,
        created_at   INTEGER NOT NULL,
        completed_at INTEGER
     );
     CREATE INDEX cards_day ON cards(day, column_key, position);
     CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
     CREATE TABLE column_colors (column_key TEXT PRIMARY KEY, color TEXT NOT NULL);",
    // v2: AUTOINCREMENT, so ids are never reused. The app and the `hours`
    // command line both write to this file; a reused id could let one
    // process's undo overwrite a card the other created.
    "CREATE TABLE cards_v2 (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        title        TEXT NOT NULL,
        description  TEXT NOT NULL DEFAULT '',
        day          TEXT,
        column_key   TEXT NOT NULL,
        position     REAL NOT NULL,
        created_at   INTEGER NOT NULL,
        completed_at INTEGER
     );
     INSERT INTO cards_v2 SELECT * FROM cards;
     DROP TABLE cards;
     ALTER TABLE cards_v2 RENAME TO cards;
     CREATE INDEX cards_day ON cards(day, column_key, position);",
    // v3: sync. `uid` is the card's id across devices (filled in by
    // `backfill_uids`), `updated_at` (ms) decides which edit wins, `dirty`
    // marks rows not yet sent to iCloud. Deleted cards leave a tombstone so
    // the deletion syncs too.
    "ALTER TABLE cards ADD COLUMN uid TEXT;
     ALTER TABLE cards ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE cards ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
     UPDATE cards SET updated_at = created_at * 1000;
     CREATE UNIQUE INDEX cards_uid ON cards(uid);
     CREATE TABLE tombstones (
        uid        TEXT PRIMARY KEY,
        deleted_at INTEGER NOT NULL,
        dirty      INTEGER NOT NULL DEFAULT 1
     );",
];

/// Milliseconds since the epoch: the clock sync compares.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).context("creating data directory")?;
        }
        let conn = Connection::open(path).context("opening database")?;
        Self::init(conn)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )?;
        // Another process (the app or the CLI) may hold the write lock briefly.
        conn.busy_timeout(std::time::Duration::from_secs(2))?;
        let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        let db = Self { conn };
        db.backfill_uids()?;
        Ok(db)
    }

    /// Gives every card a sync uid (rows from before v3, or written by an
    /// older build of the app).
    fn backfill_uids(&self) -> Result<()> {
        let ids: Vec<CardId> = self
            .conn
            .prepare("SELECT id FROM cards WHERE uid IS NULL")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in ids {
            self.conn.execute(
                "UPDATE cards SET uid = ?1 WHERE id = ?2",
                params![crate::new_uid(), id],
            )?;
        }
        Ok(())
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Inserts a new card, ignoring `card.id`, and returns the id SQLite
    /// assigned. Ids come from the database, so concurrent writers never
    /// collide.
    pub fn insert(&self, card: &Card) -> Result<CardId> {
        Ok(self
            .conn
            .prepare_cached(
                "INSERT INTO cards (title, description, day, column_key, position, created_at, completed_at, uid, updated_at, dirty)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1) RETURNING id",
            )?
            .query_row(
                params![
                    card.title,
                    card.description,
                    card.day.map(|d| d.to_string()),
                    card.column.as_db(),
                    card.position,
                    card.created_at,
                    card.completed_at,
                    card.uid,
                    now_ms(),
                ],
                |r| r.get(0),
            )?)
    }

    pub fn card(&self, id: CardId) -> Result<Option<Card>> {
        Ok(self.query_cards("WHERE id = ?1", [id])?.into_iter().next())
    }

    /// Changes whenever another connection commits to the file.
    pub fn data_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    pub fn sidebar_cards(&self) -> Result<Vec<Card>> {
        self.query_cards("WHERE column_key = 'sidebar' ORDER BY position", [])
    }

    pub fn cards_for_day(&self, day: NaiveDate) -> Result<Vec<Card>> {
        self.query_cards(
            "WHERE day = ?1 AND column_key != 'sidebar' ORDER BY position",
            [day.to_string()],
        )
    }

    /// Unfinished cards on days before `day`.
    pub fn unfinished_before(&self, day: NaiveDate) -> Result<Vec<Card>> {
        self.query_cards(
            "WHERE day < ?1 AND column_key NOT IN ('done', 'sidebar') ORDER BY day, position",
            [day.to_string()],
        )
    }

    fn query_cards<P: rusqlite::Params>(&self, clause: &str, params: P) -> Result<Vec<Card>> {
        let sql = format!(
            "SELECT id, title, description, day, column_key, position, created_at, completed_at, uid
             FROM cards {clause}"
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params, card_from_row)?;
        Ok(rows.filter_map(|r| r.ok()).flatten().collect())
    }

    /// Cards whose title or description contains `query` (case-insensitive
    /// for ASCII), across every day and the sidebar.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Card>> {
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        self.query_cards(
            "WHERE title LIKE ?1 ESCAPE '\\' OR description LIKE ?1 ESCAPE '\\'
             ORDER BY (title LIKE ?1 ESCAPE '\\') DESC, day DESC, position
             LIMIT ?2",
            rusqlite::params![pattern, limit as i64],
        )
    }

    /// Writes a local change: stamps it now and marks it for sync.
    pub fn upsert(&self, card: &Card) -> Result<()> {
        // Undoing a delete brings the card back; drop its tombstone.
        self.conn
            .prepare_cached("DELETE FROM tombstones WHERE uid = ?1")?
            .execute([&card.uid])?;
        self.conn
            .prepare_cached(
                "INSERT INTO cards (id, title, description, day, column_key, position, created_at, completed_at, uid, updated_at, dirty)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1)
                 ON CONFLICT(id) DO UPDATE SET
                   title = excluded.title, description = excluded.description,
                   day = excluded.day, column_key = excluded.column_key,
                   position = excluded.position, completed_at = excluded.completed_at,
                   uid = excluded.uid, updated_at = excluded.updated_at, dirty = 1",
            )?
            .execute(params![
                card.id,
                card.title,
                card.description,
                card.day.map(|d| d.to_string()),
                card.column.as_db(),
                card.position,
                card.created_at,
                card.completed_at,
                card.uid,
                now_ms(),
            ])?;
        Ok(())
    }

    /// Deletes a card locally and leaves a tombstone so the deletion syncs.
    pub fn delete(&self, id: CardId) -> Result<()> {
        self.conn
            .prepare_cached(
                "INSERT OR REPLACE INTO tombstones (uid, deleted_at, dirty)
                 SELECT uid, ?2, 1 FROM cards WHERE id = ?1 AND uid IS NOT NULL",
            )?
            .execute(params![id, now_ms()])?;
        self.conn
            .prepare_cached("DELETE FROM cards WHERE id = ?1")?
            .execute([id])?;
        Ok(())
    }

    pub fn all_settings(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn
            .prepare_cached(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?
            .execute([key, value])?;
        Ok(())
    }

    pub fn column_colors(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT column_key, color FROM column_colors")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn set_column_color(&self, column: &str, color: &str) -> Result<()> {
        self.conn
            .prepare_cached(
                "INSERT INTO column_colors (column_key, color) VALUES (?1, ?2)
                 ON CONFLICT(column_key) DO UPDATE SET color = excluded.color",
            )?
            .execute([column, color])?;
        Ok(())
    }
}

/// Rows with an unknown column key or malformed date are skipped, not fatal.
fn card_from_row(r: &Row) -> rusqlite::Result<Option<Card>> {
    let day: Option<String> = r.get(3)?;
    let column: String = r.get(4)?;
    let Some(column) = ColumnKey::from_db(&column) else {
        return Ok(None);
    };
    let day = match day {
        Some(d) => match d.parse::<NaiveDate>() {
            Ok(d) => Some(d),
            Err(_) => return Ok(None),
        },
        None => None,
    };
    Ok(Some(Card {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        day,
        column,
        position: r.get(5)?,
        created_at: r.get(6)?,
        completed_at: r.get(7)?,
        uid: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
    }))
}
