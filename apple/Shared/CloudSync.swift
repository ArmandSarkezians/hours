// Syncs the local Hours database with the user's private iCloud database.
//
// Used by the iPhone app and by Hours Sync on the Mac. Conflict rules live
// in the Rust core (hours-core/src/sync.rs): the newest edit of a card wins,
// deletions travel as tombstones. This file only moves records:
//
//   pull: fetch zone changes since the saved token -> planner.applyRemote
//   push: planner.pendingSync -> save as CKRecords -> planner.markSynced
//
// Each card is one CKRecord of type "Card" in a custom zone, named by the
// card's uid. Deletions are records with deleted = 1, so the same
// newest-wins rule covers them.

import CloudKit
import Foundation

final class CloudSync {
    static let containerID = "iCloud.app.hours.planner"
    private static let zoneID = CKRecordZone.ID(zoneName: "Hours", ownerName: CKCurrentUserDefaultName)
    private static let recordType = "Card"

    private let planner: Planner
    private let container: CKContainer
    private var database: CKDatabase { container.privateCloudDatabase }

    /// Called on the main queue after remote changes were applied.
    var onRemoteChanges: (() -> Void)?
    /// Called on the main queue with a short status for the UI or logs.
    var onStatus: ((String) -> Void)?

    private var running = false
    private var runAgain = false
    private var debounce: DispatchWorkItem?
    private var zoneReady = UserDefaults.standard.bool(forKey: "hours.zoneReady")

    init(planner: Planner) {
        self.planner = planner
        self.container = CKContainer(identifier: CloudSync.containerID)
    }

    /// Sync shortly; repeated calls within the delay coalesce into one.
    func syncSoon(after delay: TimeInterval = 1.0) {
        debounce?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.syncNow() }
        debounce = work
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    /// Sync now. If a sync is running, one more runs after it.
    func syncNow() {
        if running {
            runAgain = true
            return
        }
        running = true
        Task {
            do {
                try await self.run()
                await MainActor.run { self.onStatus?("Synced") }
            } catch {
                await MainActor.run { self.onStatus?("Sync failed: \(error.localizedDescription)") }
            }
            await MainActor.run {
                self.running = false
                if self.runAgain {
                    self.runAgain = false
                    self.syncNow()
                }
            }
        }
    }

    // MARK: - One round

    private func run() async throws {
        let status = try await container.accountStatus()
        guard status == .available else {
            throw SyncError.noAccount
        }
        try await ensureZone()
        try await pull()
        try await push()
    }

    private func ensureZone() async throws {
        if zoneReady { return }
        _ = try await database.modifyRecordZones(saving: [CKRecordZone(zoneID: Self.zoneID)], deleting: [])
        zoneReady = true
        UserDefaults.standard.set(true, forKey: "hours.zoneReady")
    }

    private func pull() async throws {
        var token = loadToken()
        var records: [SyncCard] = []
        var more = true
        while more {
            let changes: (
                modificationResultsByID: [CKRecord.ID: Result<CKDatabase.RecordZoneChange.Modification, Error>],
                deletions: [CKDatabase.RecordZoneChange.Deletion],
                changeToken: CKServerChangeToken,
                moreComing: Bool
            )
            do {
                changes = try await database.recordZoneChanges(inZoneWith: Self.zoneID, since: token)
            } catch let error as CKError where error.code == .changeTokenExpired {
                token = nil
                saveToken(nil)
                continue
            } catch let error as CKError where error.code == .zoneNotFound {
                zoneReady = false
                UserDefaults.standard.set(false, forKey: "hours.zoneReady")
                saveToken(nil)
                try await ensureZone()
                return
            }
            for result in changes.modificationResultsByID.values {
                if case .success(let modification) = result, let card = Self.card(from: modification.record) {
                    records.append(card)
                }
            }
            token = changes.changeToken
            more = changes.moreComing
        }
        if !records.isEmpty {
            let changed = try planner.applyRemote(records: records)
            if changed > 0 {
                await MainActor.run { self.onRemoteChanges?() }
            }
        }
        saveToken(token)
    }

    private func push() async throws {
        let pending = try planner.pendingSync()
        guard !pending.isEmpty else { return }
        // CloudKit takes at most 400 records per request.
        for start in stride(from: 0, to: pending.count, by: 300) {
            let batch = Array(pending[start..<min(start + 300, pending.count)])
            let records = batch.map(Self.record(from:))
            let result = try await database.modifyRecords(
                saving: records, deleting: [], savePolicy: .allKeys, atomically: false)
            var acks: [SyncAck] = []
            for card in batch {
                let id = CKRecord.ID(recordName: card.uid, zoneID: Self.zoneID)
                if case .success = result.saveResults[id] {
                    acks.append(SyncAck(uid: card.uid, updatedAt: card.updatedAt))
                }
            }
            try planner.markSynced(sent: acks)
        }
    }

    // MARK: - Records

    private static func record(from card: SyncCard) -> CKRecord {
        let record = CKRecord(recordType: recordType, recordID: CKRecord.ID(recordName: card.uid, zoneID: zoneID))
        record["title"] = card.title as NSString
        record["details"] = card.description as NSString
        record["day"] = card.day.map { $0 as NSString }
        record["column"] = card.column as NSString
        record["position"] = card.position as NSNumber
        record["createdAt"] = card.createdAt as NSNumber
        record["completedAt"] = card.completedAt.map { $0 as NSNumber }
        record["updatedAt"] = card.updatedAt as NSNumber
        record["deleted"] = (card.deleted ? 1 : 0) as NSNumber
        return record
    }

    private static func card(from record: CKRecord) -> SyncCard? {
        guard record.recordType == recordType,
              let updatedAt = (record["updatedAt"] as? NSNumber)?.int64Value
        else { return nil }
        return SyncCard(
            uid: record.recordID.recordName,
            title: record["title"] as? String ?? "",
            description: record["details"] as? String ?? "",
            day: record["day"] as? String,
            column: record["column"] as? String ?? "todo",
            position: (record["position"] as? NSNumber)?.doubleValue ?? 0,
            createdAt: (record["createdAt"] as? NSNumber)?.int64Value ?? 0,
            completedAt: (record["completedAt"] as? NSNumber)?.int64Value,
            updatedAt: updatedAt,
            deleted: ((record["deleted"] as? NSNumber)?.intValue ?? 0) != 0
        )
    }

    // MARK: - Change token (stored in the database's settings table)

    private func loadToken() -> CKServerChangeToken? {
        guard let text = planner.syncToken(), let data = Data(base64Encoded: text) else { return nil }
        return try? NSKeyedUnarchiver.unarchivedObject(ofClass: CKServerChangeToken.self, from: data)
    }

    private func saveToken(_ token: CKServerChangeToken?) {
        let text = token.flatMap {
            try? NSKeyedArchiver.archivedData(withRootObject: $0, requiringSecureCoding: true)
        }?.base64EncodedString()
        try? planner.setSyncToken(token: text)
    }

    enum SyncError: LocalizedError {
        case noAccount
        var errorDescription: String? { "Not signed in to iCloud" }
    }
}
