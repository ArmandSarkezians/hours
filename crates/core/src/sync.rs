//! Sync between devices. The transport (iCloud) lives outside this crate;
//! it moves `SyncRecord`s. The rules live here, so every device agrees:
//!
//! - Each card has a `uid` shared by all devices and an `updated_at` stamp.
//! - The newest edit of a card wins, field for field as a whole record.
//! - Deleting leaves a tombstone, which wins over older edits and loses to
//!   newer ones (undo after a sync brings the card back everywhere).
//! - Local writes are marked dirty until the transport confirms them.

use anyhow::Result;
use chrono::NaiveDate;
use rusqlite::{OptionalExtension as _, Row, params};

use crate::Store;
use crate::db::Db;
use crate::model::ColumnKey;

/// One card's state as it travels between devices.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncRecord {
    pub uid: String,
    pub title: String,
    pub description: String,
    /// `YYYY-MM-DD`, or `None` for long-running tasks.
    pub day: Option<String>,
    /// `todo`, `h09`…`h23`, `done` or `sidebar`.
    pub column: String,
    pub position: f64,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    /// Milliseconds since the epoch of the last edit (or the deletion).
    pub updated_at: i64,
    pub deleted: bool,
}

fn record_from_row(r: &Row) -> rusqlite::Result<SyncRecord> {
    Ok(SyncRecord {
        uid: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        day: r.get(3)?,
        column: r.get(4)?,
        position: r.get(5)?,
        created_at: r.get(6)?,
        completed_at: r.get(7)?,
        updated_at: r.get(8)?,
        deleted: false,
    })
}

const SYNC_TOKEN: &str = "sync.token";

impl Db {
    /// Local changes not yet confirmed by the transport.
    pub fn pending_sync(&self) -> Result<Vec<SyncRecord>> {
        let conn = self.conn();
        let mut records: Vec<SyncRecord> = conn
            .prepare_cached(
                "SELECT uid, title, description, day, column_key, position, created_at, completed_at, updated_at
                 FROM cards WHERE dirty = 1 AND uid IS NOT NULL",
            )?
            .query_map([], record_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        let deleted = conn
            .prepare_cached("SELECT uid, deleted_at FROM tombstones WHERE dirty = 1")?
            .query_map([], |r| {
                Ok(SyncRecord {
                    uid: r.get(0)?,
                    title: String::new(),
                    description: String::new(),
                    day: None,
                    column: "todo".into(),
                    position: 0.,
                    created_at: 0,
                    completed_at: None,
                    updated_at: r.get(1)?,
                    deleted: true,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        records.extend(deleted);
        Ok(records)
    }

    /// The transport stored these versions. A card edited again since stays
    /// dirty.
    pub fn mark_synced(&self, sent: &[(String, i64)]) -> Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        for (uid, updated_at) in sent {
            tx.execute(
                "UPDATE cards SET dirty = 0 WHERE uid = ?1 AND updated_at <= ?2",
                params![uid, updated_at],
            )?;
            tx.execute(
                "UPDATE tombstones SET dirty = 0 WHERE uid = ?1 AND deleted_at <= ?2",
                params![uid, updated_at],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Applies records from other devices; the newest version of each card
    /// wins. Returns how many changed something here.
    pub fn apply_remote(&self, records: &[SyncRecord]) -> Result<usize> {
        let tx = self.conn().unchecked_transaction()?;
        let mut changed = 0;
        for remote in records {
            if remote.uid.is_empty() {
                continue;
            }
            if !remote.deleted
                && (ColumnKey::from_db(&remote.column).is_none()
                    || remote
                        .day
                        .as_deref()
                        .is_some_and(|d| d.parse::<NaiveDate>().is_err()))
            {
                continue; // From a newer app version, or damaged: leave it.
            }
            let local: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT id, updated_at FROM cards WHERE uid = ?1",
                    [&remote.uid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let tombstone: Option<i64> = tx
                .query_row(
                    "SELECT deleted_at FROM tombstones WHERE uid = ?1",
                    [&remote.uid],
                    |r| r.get(0),
                )
                .optional()?;
            let local_stamp = local.map(|(_, t)| t).max(tombstone).unwrap_or(i64::MIN);
            if local_stamp >= remote.updated_at {
                continue; // Ours is as new or newer; it will be sent.
            }

            if remote.deleted {
                tx.execute("DELETE FROM cards WHERE uid = ?1", [&remote.uid])?;
                tx.execute(
                    "INSERT OR REPLACE INTO tombstones (uid, deleted_at, dirty) VALUES (?1, ?2, 0)",
                    params![remote.uid, remote.updated_at],
                )?;
            } else {
                tx.execute("DELETE FROM tombstones WHERE uid = ?1", [&remote.uid])?;
                match local {
                    Some((id, _)) => tx.execute(
                        "UPDATE cards SET title = ?2, description = ?3, day = ?4, column_key = ?5,
                           position = ?6, created_at = ?7, completed_at = ?8, updated_at = ?9, dirty = 0
                         WHERE id = ?1",
                        params![
                            id,
                            remote.title,
                            remote.description,
                            remote.day,
                            remote.column,
                            remote.position,
                            remote.created_at,
                            remote.completed_at,
                            remote.updated_at,
                        ],
                    )?,
                    None => tx.execute(
                        "INSERT INTO cards (uid, title, description, day, column_key, position,
                           created_at, completed_at, updated_at, dirty)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)",
                        params![
                            remote.uid,
                            remote.title,
                            remote.description,
                            remote.day,
                            remote.column,
                            remote.position,
                            remote.created_at,
                            remote.completed_at,
                            remote.updated_at,
                        ],
                    )?,
                };
            }
            changed += 1;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// The transport's place in the remote change stream, opaque here.
    pub fn sync_token(&self) -> Option<String> {
        self.all_settings()
            .ok()?
            .into_iter()
            .find(|(k, _)| k == SYNC_TOKEN)
            .map(|(_, v)| v)
    }

    pub fn set_sync_token(&self, token: Option<&str>) -> Result<()> {
        match token {
            Some(token) => self.set_setting(SYNC_TOKEN, token),
            None => {
                self.conn()
                    .execute("DELETE FROM settings WHERE key = ?1", [SYNC_TOKEN])?;
                Ok(())
            }
        }
    }
}

impl Store {
    /// Applies remote records and reloads what this store holds in memory.
    pub fn apply_remote(&mut self, records: &[SyncRecord]) -> Result<usize> {
        let changed = self.db().apply_remote(records)?;
        if changed > 0 {
            self.reload_all();
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ColumnKey;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 16).unwrap()
    }

    fn pair() -> (Store, Store) {
        (
            Store::with_db(Db::in_memory().unwrap()).unwrap(),
            Store::with_db(Db::in_memory().unwrap()).unwrap(),
        )
    }

    /// One sync round: each side sends its changes to the other.
    fn exchange(a: &mut Store, b: &mut Store) {
        let from_a = a.db().pending_sync().unwrap();
        let from_b = b.db().pending_sync().unwrap();
        b.apply_remote(&from_a).unwrap();
        a.apply_remote(&from_b).unwrap();
        let ack = |r: &Vec<SyncRecord>| {
            r.iter()
                .map(|r| (r.uid.clone(), r.updated_at))
                .collect::<Vec<_>>()
        };
        a.db().mark_synced(&ack(&from_a)).unwrap();
        b.db().mark_synced(&ack(&from_b)).unwrap();
    }

    fn titles(s: &mut Store, column: ColumnKey) -> Vec<String> {
        s.ensure_day(day());
        s.column(day(), column).map(|c| c.title.clone()).collect()
    }

    #[test]
    fn creates_edits_and_deletes_travel() {
        let (mut mac, mut phone) = pair();
        let id = mac.create(
            "Call the bank".into(),
            String::new(),
            Some(day()),
            ColumnKey::Hour(9),
        );
        exchange(&mut mac, &mut phone);
        assert_eq!(titles(&mut phone, ColumnKey::Hour(9)), ["Call the bank"]);
        assert!(mac.db().pending_sync().unwrap().is_empty(), "acknowledged");

        // Phone edits; the edit reaches the Mac.
        phone.ensure_day(day());
        let phone_id = phone.column(day(), ColumnKey::Hour(9)).next().unwrap().id;
        std::thread::sleep(std::time::Duration::from_millis(2));
        phone.update_text(phone_id, "Call the bank at 2".into(), String::new());
        exchange(&mut mac, &mut phone);
        mac.ensure_day(day());
        assert_eq!(mac.get(id).unwrap().title, "Call the bank at 2");

        // Mac deletes; the phone loses it too.
        std::thread::sleep(std::time::Duration::from_millis(2));
        mac.ensure_day(day());
        mac.delete(id);
        exchange(&mut mac, &mut phone);
        assert!(titles(&mut phone, ColumnKey::Hour(9)).is_empty());
    }

    #[test]
    fn newest_edit_wins_both_ways() {
        let (mut mac, mut phone) = pair();
        let id = mac.create("Draft".into(), String::new(), Some(day()), ColumnKey::Todo);
        exchange(&mut mac, &mut phone);
        phone.ensure_day(day());
        let phone_id = phone.column(day(), ColumnKey::Todo).next().unwrap().id;

        // Both edit offline; the phone edits last.
        mac.ensure_day(day());
        mac.update_text(id, "Mac version".into(), String::new());
        std::thread::sleep(std::time::Duration::from_millis(2));
        phone.update_text(phone_id, "Phone version".into(), String::new());
        exchange(&mut mac, &mut phone);
        exchange(&mut mac, &mut phone);
        assert_eq!(titles(&mut mac, ColumnKey::Todo), ["Phone version"]);
        assert_eq!(titles(&mut phone, ColumnKey::Todo), ["Phone version"]);
    }

    #[test]
    fn undo_after_sync_restores_everywhere() {
        let (mut mac, mut phone) = pair();
        let id = mac.create(
            "Keep me".into(),
            String::new(),
            Some(day()),
            ColumnKey::Todo,
        );
        exchange(&mut mac, &mut phone);
        mac.delete(id);
        exchange(&mut mac, &mut phone);
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(mac.undo());
        exchange(&mut mac, &mut phone);
        assert_eq!(titles(&mut phone, ColumnKey::Todo), ["Keep me"]);
    }

    #[test]
    fn token_round_trips() {
        let db = Db::in_memory().unwrap();
        assert_eq!(db.sync_token(), None);
        db.set_sync_token(Some("abc")).unwrap();
        assert_eq!(db.sync_token().as_deref(), Some("abc"));
        db.set_sync_token(None).unwrap();
        assert_eq!(db.sync_token(), None);
    }
}
