//! Colors. Each palette color has a pastel and a bold variant, for both
//! light and dark mode, derived from one hue.

use gpui_kit::{Hsla, hsla};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteColor {
    Gray,
    Brown,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Red,
}

impl PaletteColor {
    pub const ALL: [PaletteColor; 10] = [
        Self::Gray,
        Self::Brown,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Red,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Gray => "gray",
            Self::Brown => "brown",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Red => "red",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    /// (hue 0..1, saturation 0..1)
    fn hue_sat(self) -> (f32, f32) {
        match self {
            Self::Gray => (0.0, 0.0),
            Self::Brown => (25. / 360., 0.30),
            Self::Orange => (28. / 360., 0.75),
            Self::Yellow => (43. / 360., 0.72),
            Self::Green => (145. / 360., 0.38),
            Self::Teal => (178. / 360., 0.42),
            Self::Blue => (212. / 360., 0.62),
            Self::Purple => (270. / 360., 0.45),
            Self::Pink => (330. / 360., 0.55),
            Self::Red => (4. / 360., 0.62),
        }
    }
}

/// Colors used to draw one column (or anything tinted by a palette color).
#[derive(Clone, Copy)]
pub struct Tint {
    pub column_bg: Hsla,
    pub card_bg: Hsla,
    pub card_hover: Hsla,
    pub pill_bg: Hsla,
    pub pill_text: Hsla,
    pub accent: Hsla,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bold: bool,
    pub app_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub surface: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_faint: Hsla,
    pub selection: Hsla,
    pub overlay: Hsla,
    pub button_bg: Hsla,
    pub button_hover: Hsla,
    pub primary: Hsla,
}

impl Theme {
    pub fn new(dark: bool, bold: bool) -> Self {
        if dark {
            Self {
                dark,
                bold,
                app_bg: hsla(0., 0., 0.098, 1.),
                sidebar_bg: hsla(0., 0., 0.125, 1.),
                surface: hsla(0., 0., 0.145, 1.),
                border: hsla(0., 0., 1., 0.08),
                text: hsla(0., 0., 0.92, 1.),
                text_muted: hsla(0., 0., 0.92, 0.62),
                text_faint: hsla(0., 0., 0.92, 0.38),
                selection: hsla(212. / 360., 0.9, 0.62, 1.),
                overlay: hsla(0., 0., 0., 0.55),
                button_bg: hsla(0., 0., 1., 0.06),
                button_hover: hsla(0., 0., 1., 0.11),
                primary: hsla(212. / 360., 0.85, 0.52, 1.),
            }
        } else {
            Self {
                dark,
                bold,
                app_bg: hsla(0., 0., 1., 1.),
                sidebar_bg: hsla(40. / 360., 0.12, 0.975, 1.),
                surface: hsla(0., 0., 1., 1.),
                border: hsla(0., 0., 0., 0.09),
                text: hsla(0., 0., 0.13, 1.),
                text_muted: hsla(0., 0., 0.13, 0.62),
                text_faint: hsla(0., 0., 0.13, 0.4),
                selection: hsla(212. / 360., 0.9, 0.5, 1.),
                overlay: hsla(0., 0., 0., 0.28),
                button_bg: hsla(0., 0., 0., 0.04),
                button_hover: hsla(0., 0., 0., 0.08),
                primary: hsla(212. / 360., 0.85, 0.5, 1.),
            }
        }
    }

    pub fn tint(&self, color: PaletteColor) -> Tint {
        let (h, s) = color.hue_sat();
        match (self.dark, self.bold) {
            // Dark + pastel: Notion-style dim tinted panels.
            (true, false) => Tint {
                column_bg: hsla(h, s * 0.35, 0.13, 1.),
                card_bg: hsla(h, s * 0.30, 0.17, 1.),
                card_hover: hsla(h, s * 0.32, 0.20, 1.),
                pill_bg: hsla(h, s * 0.75, 0.32, 1.),
                pill_text: hsla(h, s * 0.5, 0.92, 1.),
                accent: hsla(h, s, 0.65, 1.),
            },
            (true, true) => Tint {
                column_bg: hsla(h, s * 0.6, 0.15, 1.),
                card_bg: hsla(h, s * 0.75, 0.24, 1.),
                card_hover: hsla(h, s * 0.8, 0.28, 1.),
                pill_bg: hsla(h, s, 0.45, 1.),
                pill_text: hsla(0., 0., 1., 1.),
                accent: hsla(h, s, 0.62, 1.),
            },
            (false, false) => Tint {
                column_bg: hsla(h, s * 0.55, 0.965, 1.),
                card_bg: hsla(0., 0., 1., 1.),
                card_hover: hsla(h, s * 0.5, 0.985, 1.),
                pill_bg: hsla(h, s * 0.7, 0.88, 1.),
                pill_text: hsla(h, s * 0.8, 0.25, 1.),
                accent: hsla(h, s, 0.5, 1.),
            },
            (false, true) => Tint {
                column_bg: hsla(h, s * 0.8, 0.92, 1.),
                card_bg: hsla(h, s * 0.6, 0.985, 1.),
                card_hover: hsla(h, s * 0.6, 1.0, 1.),
                pill_bg: hsla(h, s, 0.5, 1.),
                pill_text: hsla(0., 0., 1., 1.),
                accent: hsla(h, s, 0.45, 1.),
            },
        }
    }
}
