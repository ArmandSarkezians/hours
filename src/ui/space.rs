//! The spacing scale. Every gap, padding and margin in the UI is one of
//! these three; nothing else.

/// Inside a control: between an icon and its label, a pill's padding.
pub const S: f32 = 4.;
/// Between related items: cards in a column, a card's padding.
pub const M: f32 = 8.;
/// Between groups, and the window's outer margin (left and top alike).
pub const L: f32 = 16.;

/// Height of the top row: traffic lights, sidebar toggle, date, search.
pub const TOP_ROW: f32 = 32.;
/// Width of the three macOS traffic lights.
pub const TRAFFIC_LIGHTS: f32 = 60.;
/// A traffic light's height.
const LIGHT: f32 = 14.;
/// Where the traffic lights sit: at the outer margin, centered on the top row.
pub const TRAFFIC_LIGHT_X: f32 = L;
pub const TRAFFIC_LIGHT_Y: f32 = L + (TOP_ROW - LIGHT) / 2.;
