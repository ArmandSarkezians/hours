// Hours Sync: a background helper (no Dock icon, no window) that keeps
// the Mac's Hours database in step with iCloud.
//
// The Mac app, the `hours` CLI and the TUI all write to the same SQLite
// file and pick up each other's changes within a second. This helper is
// one more writer: it pulls changes from iCloud into the file and pushes
// local changes up. Hours.app launches it on start.

import AppKit

final class Helper: NSObject, NSApplicationDelegate {
    private var planner: Planner?
    private var sync: CloudSync?
    private var timers: [Timer] = []

    func applicationDidFinishLaunching(_ notification: Notification) {
        let path = ProcessInfo.processInfo.environment["HOURS_DB"]
            ?? FileManager.default.homeDirectoryForCurrentUser
                .appendingPathComponent("Library/Application Support/Hours/hours.db").path
        do {
            let planner = try Planner.open(path: path)
            let sync = CloudSync(planner: planner)
            sync.onStatus = { NSLog("Hours Sync: %@", $0) }
            self.planner = planner
            self.sync = sync
        } catch {
            NSLog("Hours Sync: could not open %@: %@", path, "\(error)")
            NSApp.terminate(nil)
            return
        }

        sync?.syncNow()
        // Local writes (the app, CLI, TUI) bump the file's data version: push soon.
        timers.append(Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            if self?.planner?.reloadIfChanged() == true {
                self?.sync?.syncSoon()
            }
        })
        // Pull what other devices changed.
        timers.append(Timer.scheduledTimer(withTimeInterval: 15, repeats: true) { [weak self] _ in
            self?.sync?.syncNow()
        })
        // Pull right away when waking from sleep.
        NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: .main
        ) { [weak self] _ in self?.sync?.syncNow() }
    }
}

let app = NSApplication.shared
let helper = Helper()
app.delegate = helper
app.setActivationPolicy(.accessory)
app.run()
