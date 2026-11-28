// @ref LLP 1126.005 D4 — the record of a kind's placed widgets, which the
// widget extension writes to the App Group and the app answers from.
import Foundation

public enum WidgetPlacementRecords {
    public static let lag: TimeInterval = 240

    public struct Record: Codable, Equatable {
        public struct Waiting: Codable {
            public var row: [String?]
            public var asked: Double
        }
        public var parameters: [String]
        public var digest: String
        public var count: Int
        public var complete: Bool
        public var placements: [[String: String?]]
        public var unlisted: [Waiting]

        public init(parameters: [String], digest: String, listed: [[String: String]?]?, asked: [String: String]?, after earlier: Record? = nil, now: Date = Date()) {
            self.parameters = parameters
            self.digest = digest
            let decoded = (listed ?? []).compactMap { $0 }
            count = listed?.count ?? 0
            complete = listed != nil && decoded.count == count
            let row = { (values: [String: String]) in parameters.map { values[$0] } }
            var rows: [Data: [String?]] = [:]
            for values in decoded { rows[Record.key(row(values))] = row(values) }
            placements = Record.ordered(rows).map { Dictionary(uniqueKeysWithValues: zip(parameters, $0)) }
            let stamp = now.timeIntervalSinceReferenceDate
            var waiting: [Data: Waiting] = [:]
            if earlier?.digest == digest {
                for entry in earlier?.unlisted ?? [] { waiting[Record.key(entry.row)] = entry }
            }
            if let asked { waiting[Record.key(row(asked))] = Waiting(row: row(asked), asked: stamp) }
            let whole = complete
            unlisted = Record.ordered(waiting.filter { rows[$0.key] == nil && !(whole && stamp - $0.value.asked >= WidgetPlacementRecords.lag) })
        }

        var waits: Bool { !unlisted.isEmpty }

        public static func == (a: Record, b: Record) -> Bool { a.bytes == b.bytes }

        fileprivate var bytes: Data? {
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys]
            return try? encoder.encode(self)
        }

        fileprivate static func ordered<Value>(_ rows: [Data: Value]) -> [Value] {
            rows.keys.sorted { $0.lexicographicallyPrecedes($1) }.compactMap { rows[$0] }
        }

        fileprivate static func key(_ row: [String?]) -> Data {
            (try? JSONSerialization.data(withJSONObject: row.map { $0.map { $0 as Any } ?? NSNull() })) ?? Data()
        }
    }

    public enum Answer: Equatable {
        case placed([[String: String?]])
        case unknown
    }

    public struct Mark {
        public var names: [String]
        public var digest: String
        public var within: [String: (kind: String, row: String)]
        public init(names: [String], digest: String, within: [String: (kind: String, row: String)] = [:]) {
            self.names = names; self.digest = digest; self.within = within
        }
    }

    public static func answer(_ record: Record?, mark: Mark?, placed: Int, silent: TimeInterval = 0, root: URL?) -> Answer {
        let current = record.flatMap { $0.digest == mark?.digest ? $0 : nil }
        if placed == 0 { return current?.waits == true && silent < lag ? .unknown : .placed([]) }
        guard let current, let mark, current.complete, current.count == placed, !current.waits else { return .unknown }
        var rows: [Data: [String?]] = [:]
        for saved in current.placements {
            var values = saved
            for (row, parent) in mark.within {
                values[row] = ContentIndexEntries.child(kind: parent.kind, id: saved[row] ?? nil, parent: saved[parent.row] ?? nil, root: root)
            }
            let row = mark.names.map { values[$0] ?? nil }
            rows[Record.key(row)] = row
        }
        return .placed(Record.ordered(rows).map { Dictionary(uniqueKeysWithValues: zip(mark.names, $0)) })
    }

    private static let queue = DispatchQueue(label: "exact.widget-placements")
    private static func file(_ root: URL) -> URL { root.appendingPathComponent("widget-placements.json") }

    public static func read(root: URL?) -> [String: Record] {
        guard let root, let data = try? Data(contentsOf: file(root)) else { return [:] }
        return (try? JSONDecoder().decode([String: Record].self, from: data)) ?? [:]
    }

    public static func written(root: URL?) -> Date? {
        guard let root else { return nil }
        return (try? FileManager.default.attributesOfItem(atPath: file(root).path))?[.modificationDate] as? Date
    }

    public static func release(kind: String, waitingIn record: Record?, root: URL?) {
        guard let root, let record, record.waits else { return }
        queue.sync {
            var all = read(root: root)
            guard all[kind] == record else { return }
            all[kind]?.unlisted = []
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys]
            try? encoder.encode(all).write(to: file(root), options: .atomic)
        }
    }

    @discardableResult
    public static func record(kind: String, parameters: [String], digest: String, listed: [[String: String]?]?, asked: [String: String]?, root: URL?, appID: String?, now: Date = Date()) -> Bool {
        guard let root else { return false }
        return queue.sync {
            var all = read(root: root)
            let record = Record(parameters: parameters, digest: digest, listed: listed, asked: asked, after: all[kind], now: now)
            guard record != all[kind] else { return false }
            all[kind] = record
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys]
            guard let data = try? encoder.encode(all), (try? data.write(to: file(root), options: .atomic)) != nil else { return false }
            if let appID {
                CFNotificationCenterPostNotification(CFNotificationCenterGetDarwinNotifyCenter(), CFNotificationName((appID + ".widget-placements") as CFString), nil, nil, true)
            }
            return true
        }
    }
}
