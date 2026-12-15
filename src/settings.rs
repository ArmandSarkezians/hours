//! User settings, persisted in the `settings` and `column_colors` tables.

use std::collections::HashMap;

use crate::keymap::{Command, Shortcut};
use crate::store::{ColumnKey, Db};
use crate::theme::PaletteColor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

pub struct Settings {
    /// First hour column, inclusive (0–23).
    pub start_hour: u8,
    /// Last hour column ends at this hour, exclusive (1–24).
    pub end_hour: u8,
    pub appearance: Appearance,
    pub bold: bool,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub shortcuts: HashMap<Command, Shortcut>,
    pub column_colors: HashMap<ColumnKey, PaletteColor>,
}

impl Settings {
    pub fn load(db: &Db) -> Self {
        let mut s = Self {
            start_hour: 9,
            end_hour: 17,
            appearance: Appearance::System,
            bold: false,
            sidebar_open: true,
            sidebar_width: 272.,
            shortcuts: Command::ALL
                .iter()
                .map(|c| (*c, c.default_shortcut()))
                .collect(),
            column_colors: HashMap::new(),
        };
        for (key, value) in db.all_settings().unwrap_or_default() {
            match key.as_str() {
                "start_hour" => s.start_hour = value.parse().unwrap_or(s.start_hour).min(23),
                "end_hour" => s.end_hour = value.parse().unwrap_or(s.end_hour).clamp(1, 24),
                "appearance" => {
                    if let Some(a) = Appearance::ALL.into_iter().find(|a| a.name() == value) {
                        s.appearance = a;
                    }
                }
                "bold" => s.bold = value == "true",
                "sidebar_open" => s.sidebar_open = value == "true",
                "sidebar_width" => {
                    if let Ok(w) = value.parse::<f32>() {
                        s.sidebar_width = w.clamp(200., 560.);
                    }
                }
                _ => {
                    if let Some(name) = key.strip_prefix("shortcut.")
                        && let Some(cmd) = Command::from_name(name)
                        && let Some(shortcut) = Shortcut::parse(&value)
                    {
                        s.shortcuts.insert(cmd, shortcut);
                    }
                }
            }
        }
        if s.end_hour <= s.start_hour {
            s.end_hour = (s.start_hour + 1).min(24);
        }
        for (column, color) in db.column_colors().unwrap_or_default() {
            if let (Some(column), Some(color)) =
                (ColumnKey::from_db(&column), PaletteColor::from_name(&color))
            {
                s.column_colors.insert(column, color);
            }
        }
        s
    }

    pub fn hours(&self) -> impl Iterator<Item = u8> {
        self.start_hour..self.end_hour
    }

    pub fn column_color(&self, column: ColumnKey) -> PaletteColor {
        if let Some(color) = self.column_colors.get(&column) {
            return *color;
        }
        match column {
            ColumnKey::Todo => PaletteColor::Green,
            ColumnKey::Done | ColumnKey::Sidebar => PaletteColor::Gray,
            ColumnKey::Hour(h) => {
                const CYCLE: [PaletteColor; 8] = [
                    PaletteColor::Yellow,
                    PaletteColor::Red,
                    PaletteColor::Blue,
                    PaletteColor::Purple,
                    PaletteColor::Teal,
                    PaletteColor::Orange,
                    PaletteColor::Pink,
                    PaletteColor::Brown,
                ];
                CYCLE[(h as usize + 7) % CYCLE.len()]
            }
        }
    }

    /// The command bound to a key press, if any.
    pub fn command_for(&self, pressed: &Shortcut) -> Option<Command> {
        Command::ALL
            .iter()
            .copied()
            .find(|c| self.shortcuts.get(c) == Some(pressed))
    }

    pub fn save(&self, db: &Db) {
        let mut pairs: Vec<(String, String)> = vec![
            ("start_hour".into(), self.start_hour.to_string()),
            ("end_hour".into(), self.end_hour.to_string()),
            ("appearance".into(), self.appearance.name().into()),
            ("bold".into(), self.bold.to_string()),
            ("sidebar_open".into(), self.sidebar_open.to_string()),
            (
                "sidebar_width".into(),
                self.sidebar_width.round().to_string(),
            ),
        ];
        for (cmd, shortcut) in &self.shortcuts {
            pairs.push((format!("shortcut.{}", cmd.name()), shortcut.to_string()));
        }
        for (key, value) in pairs {
            if let Err(err) = db.set_setting(&key, &value) {
                eprintln!("hours: saving setting {key} failed: {err:#}");
            }
        }
    }

    pub fn set_column_color(&mut self, db: &Db, column: ColumnKey, color: PaletteColor) {
        self.column_colors.insert(column, color);
        if let Err(err) = db.set_column_color(&column.as_db(), color.name()) {
            eprintln!("hours: saving column color failed: {err:#}");
        }
    }
}
