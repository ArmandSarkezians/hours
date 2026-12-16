// The Mac app's palette (src/theme.rs), so columns keep their colors on
// the phone. Each color adapts to light and dark mode.

import UIKit

struct Tint {
    let cardBackground: UIColor
    let cardPressed: UIColor
    let pillBackground: UIColor
    let pillText: UIColor
    let accent: UIColor
}

enum Palette {
    /// Hue (0–1) and saturation per palette name, as on the Mac.
    private static let hueSat: [String: (CGFloat, CGFloat)] = [
        "gray": (0, 0),
        "brown": (25 / 360, 0.30),
        "orange": (28 / 360, 0.75),
        "yellow": (43 / 360, 0.72),
        "green": (145 / 360, 0.38),
        "teal": (178 / 360, 0.42),
        "blue": (212 / 360, 0.62),
        "purple": (270 / 360, 0.45),
        "pink": (330 / 360, 0.55),
        "red": (4 / 360, 0.62),
    ]

    private static var cache: [String: Tint] = [:]

    static func tint(_ name: String) -> Tint {
        if let tint = cache[name] { return tint }
        let (h, s) = hueSat[name] ?? (0, 0)
        let tint = Tint(
            cardBackground: dynamic(light: hsl(h, s * 0.55, 0.955), dark: hsl(h, s * 0.30, 0.17)),
            cardPressed: dynamic(light: hsl(h, s * 0.60, 0.91), dark: hsl(h, s * 0.35, 0.22)),
            pillBackground: dynamic(light: hsl(h, s * 0.7, 0.88), dark: hsl(h, s * 0.75, 0.32)),
            pillText: dynamic(light: hsl(h, s * 0.8, 0.25), dark: hsl(h, s * 0.5, 0.92)),
            accent: dynamic(light: hsl(h, s, 0.5), dark: hsl(h, s, 0.65))
        )
        cache[name] = tint
        return tint
    }

    private static func dynamic(light: UIColor, dark: UIColor) -> UIColor {
        UIColor { $0.userInterfaceStyle == .dark ? dark : light }
    }

    /// HSL to UIColor (UIKit speaks HSB).
    private static func hsl(_ h: CGFloat, _ s: CGFloat, _ l: CGFloat) -> UIColor {
        let v = l + s * min(l, 1 - l)
        let sv = v == 0 ? 0 : 2 * (1 - l / v)
        return UIColor(hue: h, saturation: sv, brightness: v, alpha: 1)
    }
}
