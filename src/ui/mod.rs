//! Views. `Workspace` owns all state; the other modules add `render_*`
//! methods to it, one per region of the window.

mod board;
mod card;
mod card_editor;
mod header;
mod next_day_zone;
mod search;
mod settings_panel;
mod sidebar;
pub mod space;
mod widgets;
mod workspace;

pub use workspace::{Workspace, today};
