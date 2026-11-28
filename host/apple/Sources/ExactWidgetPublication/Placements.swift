import Foundation
import ExactCore
import os

package enum WidgetPlacements {
    static let interval: TimeInterval = 30, slow: TimeInterval = 300
    static let settling = WidgetPlacementRecords.lag + interval
    private static let log = Logger(subsystem: "dev.exact.widgets", category: "placements")
    private static var installed = false
    static var activated = Date.distantPast
    static var reloaded: [String: (placed: Int, record: WidgetPlacementRecords.Record?, at: Date, since: Date)] = [:]
    static var unsettled: [String: Date] = [:]
    private static var recheck = 0
    static var due: Date?
    static var now: () -> Date = Date.init
    static var schedule: (TimeInterval, @escaping () -> Void) -> Void = { delay, work in
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }
    static var marks = (Bundle.main.object(forInfoDictionaryKey: "ExactWidgetParameters") as? [String: [String: Any]] ?? [:]).compactMapValues { kind -> WidgetPlacementRecords.Mark? in
        guard let names = kind["names"] as? [String], let digest = kind["digest"] as? String else { return nil }
        let within = (kind["within"] as? [String: [String: String]] ?? [:]).compactMapValues { parent in
            parent["kind"].flatMap { kind in parent["row"].map { (kind: kind, row: $0) } }
        }
        return WidgetPlacementRecords.Mark(names: names, digest: digest, within: within)
    }
    static var countsArtifact = Bundle.main.privateFrameworksURL?.appendingPathComponent("ExactWidgetReload.framework/ExactWidgetReload")

    static func install(root: URL? = WidgetContainer.root, appID: String? = WidgetContainer.appID) {
        guard !installed else { return }
        installed = true
        let center = NotificationCenter.default
        center.addObserver(forName: Notification.Name("exact.widgets.placed"), object: nil, queue: nil) { note in
            guard let body = note.object as? NSMutableDictionary, let kind = body["kind"] as? String,
                  let reply = body["reply"] as? ([String: Any]) -> Void else { return }
            body["taken"] = true
            DispatchQueue.main.async { answer(kind: kind, root: root, reply: reply) }
        }
        for name in ["UIApplicationDidBecomeActiveNotification", "NSApplicationDidBecomeActiveNotification"] {
            center.addObserver(forName: Notification.Name(name), object: nil, queue: .main) { _ in activated = now(); reloaded = [:]; changed() }
        }
        guard let appID else { return }
        CFNotificationCenterAddObserver(CFNotificationCenterGetDarwinNotifyCenter(), nil, { _, _, _, _, _ in
            DispatchQueue.main.async { WidgetPlacements.changed() }
        }, (appID + ".widget-placements") as CFString, nil, .deliverImmediately)
    }

    static func changed() {
        NotificationCenter.default.post(name: Notification.Name("exact.widgets.placementsChanged"), object: nil)
    }

    package static func answer(kind: String, root: URL?, counts: ((@escaping ([String: Int]?) -> Void) -> Void)? = nil, reload: @escaping (String) -> Void = reloadKind, reply: @escaping ([String: Any]) -> Void) {
        let record = WidgetPlacementRecords.read(root: root)[kind]
        let written = WidgetPlacementRecords.written(root: root) ?? .distantPast
        (counts ?? placedCounts) { counts in
            let time = now()
            let unknown = {
                let since = unsettled[kind] ?? time
                unsettled[kind] = since
                checkAgain(after: time.timeIntervalSince(max(written, activated, since)) < settling ? interval : slow, from: time)
                reply(["ready": false, "placements": [Any]()])
            }
            guard let counts else {
                log.notice("placedWidgets \(kind, privacy: .public): WidgetKit gave the app no count")
                return unknown()
            }
            let placed = counts[kind] ?? 0
            let last = reloaded[kind]
            let unanswered = last.flatMap { $0.record == record ? $0.since : nil }
            guard case .placed(let placements) = WidgetPlacementRecords.answer(record, mark: marks[kind], placed: placed, silent: unanswered.map(time.timeIntervalSince) ?? 0, root: root) else {
                log.notice("placedWidgets \(kind, privacy: .public): \(placed) placed, \(record?.count ?? 0) recorded")
                if last?.placed != placed || time.timeIntervalSince(last?.at ?? .distantPast) >= interval {
                    reloaded[kind] = (placed, record, time, unanswered ?? time)
                    reload(kind)
                }
                return unknown()
            }
            if placed == 0 { WidgetPlacementRecords.release(kind: kind, waitingIn: record, root: root) }
            reloaded[kind] = nil
            unsettled[kind] = nil
            if time.timeIntervalSince(max(written, activated)) < settling { checkAgain(after: interval, from: time) }
            log.debug("placedWidgets \(kind, privacy: .public): ready, \(placed) placed, \(placements.count) records")
            reply(["ready": true, "placements": placements.map { $0.mapValues { $0.map { $0 as Any } ?? NSNull() } }])
        }
    }

    private static func checkAgain(after delay: TimeInterval, from time: Date) {
        let at = time.addingTimeInterval(delay)
        if let due, due <= at { return }
        due = at
        recheck += 1
        let mine = recheck
        schedule(delay) { if mine == recheck { due = nil; changed() } }
    }

    private static func reloadKind(_ kind: String) {
        DispatchQueue.main.async { WidgetContainer.reloadAfterStoreChange(kinds: [kind]) }
    }

    private typealias Done = @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void
    private typealias Counts = @convention(c) (UnsafeMutableRawPointer?, Done) -> Void
    private static var countsCall: Counts?
    private final class Pending { let done: ([String: Int]?) -> Void; init(_ done: @escaping ([String: Int]?) -> Void) { self.done = done } }

    static func placedCounts(_ done: @escaping ([String: Int]?) -> Void) {
        if countsCall == nil, let path = countsArtifact?.path, let library = dlopen(path, RTLD_NOW | RTLD_LOCAL),
           let symbol = dlsym(library, "exact_widget_counts") {
            countsCall = unsafeBitCast(symbol, to: Counts.self)
        }
        guard let countsCall else { return done(nil) }
        countsCall(Unmanaged.passRetained(Pending(done)).toOpaque()) { context, bytes, length in
            guard let context else { return }
            let pending = Unmanaged<Pending>.fromOpaque(context).takeRetainedValue()
            let counts = bytes.flatMap { try? JSONSerialization.jsonObject(with: Data(bytes: $0, count: length)) as? [String: Int] }
            DispatchQueue.main.async { pending.done(counts) }
        }
    }
}
