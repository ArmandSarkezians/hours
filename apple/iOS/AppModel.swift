// The app's state: the Rust planner, the day on screen, and iCloud sync.
// Views read from here and call `changed()` after writing, which redraws
// and schedules a sync.

import UIKit

extension Notification.Name {
    /// Cards changed (locally or from iCloud): redraw.
    static let hoursChanged = Notification.Name("hoursChanged")
}

final class AppModel {
    static let shared = AppModel()

    let planner: Planner
    let sync: CloudSync
    /// `YYYY-MM-DD`, the day on screen.
    private(set) var day: String

    private init() {
        let url = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        let path = url.appendingPathComponent("hours.db").path
        // The store is local and always opens; a failure here is a bug.
        planner = try! Planner.open(path: path)
        sync = CloudSync(planner: planner)
        day = planner.today()
        sync.onRemoteChanges = { NotificationCenter.default.post(name: .hoursChanged, object: nil) }
    }

    var today: String { planner.today() }
    var isToday: Bool { day == today }

    func go(to day: String) {
        self.day = day
        NotificationCenter.default.post(name: .hoursChanged, object: nil)
    }

    func shiftDay(by days: Int) {
        go(to: DayFormat.shift(day, by: days))
    }

    /// After a local write: redraw now, sync shortly.
    func changed() {
        NotificationCenter.default.post(name: .hoursChanged, object: nil)
        sync.syncSoon()
    }

    /// Foreground: new day? move unfinished cards; then pull from iCloud.
    func becameActive() {
        let wasToday = day == lastToday
        lastToday = today
        if planner.rollover() > 0 || (wasToday && day != today) {
            if wasToday { day = today }
            NotificationCenter.default.post(name: .hoursChanged, object: nil)
        }
        sync.syncNow()
    }
    private lazy var lastToday = today

    // MARK: - Card actions shared by the board, long-running and search

    func toggleDone(_ card: CardInfo) {
        let target = card.column == "done" ? "todo" : "done"
        try? planner.moveCard(id: card.id, day: card.day ?? day, column: target, before: nil)
        changed()
    }

    func sendToTomorrow(_ card: CardInfo) {
        let next = DayFormat.shift(card.day ?? day, by: 1)
        try? planner.moveCard(id: card.id, day: next, column: "todo", before: nil)
        changed()
    }

    func moveToLongRunning(_ card: CardInfo) {
        try? planner.moveCard(id: card.id, day: nil, column: "sidebar", before: nil)
        changed()
    }

    func moveToDay(_ card: CardInfo) {
        try? planner.moveCard(id: card.id, day: day, column: "todo", before: nil)
        changed()
    }

    func delete(_ card: CardInfo) {
        planner.delete(id: card.id)
        changed()
    }
}

/// Day strings (`YYYY-MM-DD`) and their labels.
enum DayFormat {
    private static let iso: DateFormatter = {
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        return f
    }()

    static func date(_ day: String) -> Date { iso.date(from: day) ?? Date() }

    static func shift(_ day: String, by days: Int) -> String {
        let date = Calendar.current.date(byAdding: .day, value: days, to: Self.date(day)) ?? Date()
        return iso.string(from: date)
    }

    /// "Wednesday, December 16"
    static func title(_ day: String) -> String {
        date(day).formatted(.dateTime.weekday(.wide).month(.wide).day())
    }

    /// "Wednesday"
    static func weekday(_ day: String) -> String {
        date(day).formatted(.dateTime.weekday(.wide))
    }

    /// "December 16"
    static func monthDay(_ day: String) -> String {
        date(day).formatted(.dateTime.month(.wide).day())
    }

    /// "Wed, Dec 16"
    static func short(_ day: String) -> String {
        date(day).formatted(.dateTime.weekday(.abbreviated).month(.abbreviated).day())
    }

    /// "Today", "Tomorrow", "Yesterday", "in 3 days", "2 days ago"
    static func relative(_ day: String, today: String) -> String {
        let n = Calendar.current.dateComponents([.day], from: date(today), to: date(day)).day ?? 0
        switch n {
        case 0: return "Today"
        case 1: return "Tomorrow"
        case -1: return "Yesterday"
        case let n where n > 1: return "in \(n) days"
        default: return "\(-n) days ago"
        }
    }

    static func columnTitle(_ key: String) -> String {
        switch key {
        case "todo": return "To-Do"
        case "done": return "Done"
        case "sidebar": return "Long-running"
        default:
            guard key.hasPrefix("h"), let h = Int(key.dropFirst()) else { return key }
            return "\(hour(h)) – \(hour(h + 1))"
        }
    }

    private static func hour(_ h: Int) -> String {
        switch h % 24 {
        case 0: return "12am"
        case 12: return "12pm"
        case let x where x < 12: return "\(x)am"
        case let x: return "\(x - 12)pm"
        }
    }
}
