//! Plain data types shared by the store and the UI.

use chrono::NaiveDate;

pub type CardId = i64;

/// Where a card lives. Board columns are scoped to a day; the sidebar is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ColumnKey {
    Sidebar,
    Todo,
    Hour(u8),
    Done,
}

impl ColumnKey {
    pub fn as_db(&self) -> String {
        match self {
            ColumnKey::Sidebar => "sidebar".into(),
            ColumnKey::Todo => "todo".into(),
            ColumnKey::Hour(h) => format!("h{h:02}"),
            ColumnKey::Done => "done".into(),
        }
    }

    pub fn from_db(s: &str) -> Option<Self> {
        match s {
            "sidebar" => Some(ColumnKey::Sidebar),
            "todo" => Some(ColumnKey::Todo),
            "done" => Some(ColumnKey::Done),
            _ => s
                .strip_prefix('h')
                .and_then(|h| h.parse::<u8>().ok())
                .filter(|h| *h < 24)
                .map(ColumnKey::Hour),
        }
    }

    pub fn title(&self) -> String {
        match self {
            ColumnKey::Sidebar => "Long-running".into(),
            ColumnKey::Todo => "To-Do".into(),
            ColumnKey::Done => "Done".into(),
            ColumnKey::Hour(h) => format!("{} – {}", hour_label(*h), hour_label((*h + 1) % 24)),
        }
    }
}

pub fn hour_label(h: u8) -> String {
    match h {
        0 => "12am".into(),
        12 => "12pm".into(),
        h if h < 12 => format!("{h}am"),
        h => format!("{}pm", h - 12),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: CardId,
    /// Stable id shared across devices for sync (a UUID). `id` is local.
    pub uid: String,
    pub title: String,
    pub description: String,
    /// `None` only for sidebar (long-running) tasks.
    pub day: Option<NaiveDate>,
    pub column: ColumnKey,
    /// Fractional sort key, so a move only rewrites the moved row.
    pub position: f64,
    pub created_at: i64,
    pub completed_at: Option<i64>,
}

/// The palette color a column gets unless the user picked one. Names match
/// the app's palette (`yellow`, `red`, …).
pub fn default_color_name(column: ColumnKey) -> &'static str {
    match column {
        ColumnKey::Todo => "green",
        ColumnKey::Done | ColumnKey::Sidebar => "gray",
        ColumnKey::Hour(h) => {
            const CYCLE: [&str; 8] = [
                "yellow", "red", "blue", "purple", "teal", "orange", "pink", "brown",
            ];
            CYCLE[(h as usize + 7) % CYCLE.len()]
        }
    }
}
