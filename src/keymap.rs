//! Board commands and their user-configurable shortcuts.
//!
//! Shortcuts are matched by the board itself (not GPUI's global keymap),
//! so rebinding is just a settings write and never touches text inputs.

use std::fmt;

use gpui_kit::Keystroke;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    Search,
    NewCard,
    NewSidebarTask,
    SelectLeft,
    SelectRight,
    SelectUp,
    SelectDown,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    OpenCard,
    MarkDone,
    SendToTomorrow,
    DeleteCard,
    PrevDay,
    NextDay,
    Today,
    ToggleSidebar,
    ToggleBold,
    Undo,
    Redo,
    OpenSettings,
}

impl Command {
    pub const ALL: [Command; 23] = [
        Self::Search,
        Self::NewCard,
        Self::NewSidebarTask,
        Self::SelectLeft,
        Self::SelectRight,
        Self::SelectUp,
        Self::SelectDown,
        Self::MoveLeft,
        Self::MoveRight,
        Self::MoveUp,
        Self::MoveDown,
        Self::OpenCard,
        Self::MarkDone,
        Self::SendToTomorrow,
        Self::DeleteCard,
        Self::PrevDay,
        Self::NextDay,
        Self::Today,
        Self::ToggleSidebar,
        Self::ToggleBold,
        Self::Undo,
        Self::Redo,
        Self::OpenSettings,
    ];

    /// Stable identifier stored in the database.
    pub fn name(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::NewCard => "new_card",
            Self::NewSidebarTask => "new_sidebar_task",
            Self::SelectLeft => "select_left",
            Self::SelectRight => "select_right",
            Self::SelectUp => "select_up",
            Self::SelectDown => "select_down",
            Self::MoveLeft => "move_left",
            Self::MoveRight => "move_right",
            Self::MoveUp => "move_up",
            Self::MoveDown => "move_down",
            Self::OpenCard => "open_card",
            Self::MarkDone => "mark_done",
            Self::SendToTomorrow => "send_to_tomorrow",
            Self::DeleteCard => "delete_card",
            Self::PrevDay => "prev_day",
            Self::NextDay => "next_day",
            Self::Today => "today",
            Self::ToggleSidebar => "toggle_sidebar",
            Self::ToggleBold => "toggle_bold",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::OpenSettings => "open_settings",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Search => "Search all tasks",
            Self::NewCard => "New card",
            Self::NewSidebarTask => "New long-running task",
            Self::SelectLeft => "Select column to the left",
            Self::SelectRight => "Select column to the right",
            Self::SelectUp => "Select card above",
            Self::SelectDown => "Select card below",
            Self::MoveLeft => "Move card left",
            Self::MoveRight => "Move card right",
            Self::MoveUp => "Move card up",
            Self::MoveDown => "Move card down",
            Self::OpenCard => "Open card",
            Self::MarkDone => "Mark card done",
            Self::SendToTomorrow => "Send card to next day",
            Self::DeleteCard => "Delete card",
            Self::PrevDay => "Previous day",
            Self::NextDay => "Next day",
            Self::Today => "Go to today",
            Self::ToggleSidebar => "Toggle sidebar",
            Self::ToggleBold => "Toggle pastel / bold colors",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::OpenSettings => "Settings",
        }
    }

    pub fn default_shortcut(self) -> Shortcut {
        let s = match self {
            Self::Search => "cmd-f",
            Self::NewCard => "n",
            Self::NewSidebarTask => "shift-n",
            Self::SelectLeft => "left",
            Self::SelectRight => "right",
            Self::SelectUp => "up",
            Self::SelectDown => "down",
            Self::MoveLeft => "alt-left",
            Self::MoveRight => "alt-right",
            Self::MoveUp => "alt-up",
            Self::MoveDown => "alt-down",
            Self::OpenCard => "enter",
            Self::MarkDone => "cmd-enter",
            Self::SendToTomorrow => "cmd-right",
            Self::DeleteCard => "backspace",
            Self::PrevDay => "[",
            Self::NextDay => "]",
            Self::Today => "t",
            Self::ToggleSidebar => "cmd-\\",
            Self::ToggleBold => "b",
            Self::Undo => "cmd-z",
            Self::Redo => "cmd-shift-z",
            Self::OpenSettings => "cmd-,",
        };
        Shortcut::parse(s).expect("default shortcuts are valid")
    }
}

/// A key plus modifiers, stored as e.g. `cmd-shift-z`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl Shortcut {
    pub fn parse(source: &str) -> Option<Self> {
        let mut s = Shortcut {
            cmd: false,
            ctrl: false,
            alt: false,
            shift: false,
            key: String::new(),
        };
        // Split on '-' but keep a trailing '-' as the key itself.
        let (mods, key) = match source.strip_suffix("--") {
            Some(rest) => (rest, "-"),
            None => match source.rsplit_once('-') {
                Some((mods, key)) if !key.is_empty() => (mods, key),
                _ => ("", source),
            },
        };
        for m in mods.split('-').filter(|m| !m.is_empty()) {
            match m {
                "cmd" => s.cmd = true,
                "ctrl" => s.ctrl = true,
                "alt" => s.alt = true,
                "shift" => s.shift = true,
                _ => return None,
            }
        }
        if key.is_empty() {
            return None;
        }
        s.key = key.to_lowercase();
        Some(s)
    }

    pub fn from_keystroke(k: &Keystroke) -> Self {
        Shortcut {
            cmd: k.modifiers.platform,
            ctrl: k.modifiers.control,
            alt: k.modifiers.alt,
            shift: k.modifiers.shift,
            key: k.key.to_lowercase(),
        }
    }

    /// True for keys that only make sense as part of a chord.
    pub fn is_modifier_only(&self) -> bool {
        matches!(
            self.key.as_str(),
            "shift" | "control" | "alt" | "platform" | "function" | "capslock" | "fn"
        )
    }

    /// Human-readable form, e.g. `⌘⇧Z`.
    pub fn display(&self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push('⌃');
        }
        if self.alt {
            out.push('⌥');
        }
        if self.shift {
            out.push('⇧');
        }
        if self.cmd {
            out.push('⌘');
        }
        let key = match self.key.as_str() {
            "left" => "←".into(),
            "right" => "→".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "enter" => "↵".into(),
            "backspace" => "⌫".into(),
            "delete" => "⌦".into(),
            "escape" => "esc".into(),
            "space" => "space".into(),
            "tab" => "⇥".into(),
            k => k.to_uppercase(),
        };
        out.push_str(&key);
        out
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.cmd, "cmd"),
            (self.ctrl, "ctrl"),
            (self.alt, "alt"),
            (self.shift, "shift"),
        ] {
            if on {
                write!(f, "{name}-")?;
            }
        }
        write!(f, "{}", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for c in Command::ALL {
            let s = c.default_shortcut();
            assert_eq!(Shortcut::parse(&s.to_string()), Some(s));
        }
        assert_eq!(Shortcut::parse("cmd--").unwrap().key, "-");
        assert_eq!(Shortcut::parse("-").unwrap().key, "-");
        assert!(Shortcut::parse("hyper-x").is_none());
    }

    #[test]
    fn defaults_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for c in Command::ALL {
            assert!(
                seen.insert(c.default_shortcut()),
                "duplicate default for {c:?}"
            );
        }
    }
}
