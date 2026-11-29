// @ref LLP 1126.005 D4 — the record of a kind's placed widgets, which the
// widget extension writes to the App Group and the app answers from.
import Foundation

public enum WidgetPlacementRecords {
    /// One read of WidgetKit's placed configurations of a kind.
    public struct Record: Codable, Equatable {
        public var parameters: [String]
        public var digest: String
        /// When the read started, in milliseconds since the Unix epoch.
        public var readAt: Double
        public var placements: [[String: String?]]

        public init(parameters: [String], digest: String, listed: [[String: String]], readAt: Double) {
            self.parameters = parameters
            self.digest = digest
            self.readAt = readAt
            var rows: [Data: [String?]] = [:]
            for values in listed {
                let row = parameters.map { values[$0] }
                rows[Record.key(row)] = row
            }
            placements = Record.ordered(rows).map { Dictionary(uniqueKeysWithValues: zip(parameters, $0)) }
        }

        public static func == (a: Record, b: Record) -> Bool { a.bytes == b.bytes }

        /// The same rows and placements, whenever they were read.
        func holdsTheSame(as other: Record) -> Bool {
            var other = other
            other.readAt = readAt
            return self == other
        }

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

    public struct Answer: Equatable {
        public var placements: [[String: String?]]
        public var readAt: Double?
    }

    public struct Mark {
        public var names: [String]
        public var digest: String
        public var within: [String: (kind: String, row: String)]
        public init(names: [String], digest: String, within: [String: (kind: String, row: String)] = [:]) {
            self.names = names; self.digest = digest; self.within = within
        }
    }

    public static func milliseconds(_ date: Date) -> Double { (date.timeIntervalSince1970 * 1000).rounded(.down) }

    /// The record of this build's rows, after D2's rule on the saved choices. With
    /// no such record, no placements and no `readAt`.
    public static func answer(_ record: Record?, mark: Mark?, root: URL?) -> Answer {
        guard let mark, let record, record.digest == mark.digest else { return Answer(placements: [], readAt: nil) }
        var rows: [Data: [String?]] = [:]
        for saved in record.placements {
            var values = saved
            for (row, parent) in mark.within {
                values[row] = ContentIndexEntries.child(kind: parent.kind, id: saved[row] ?? nil, parent: saved[parent.row] ?? nil, root: root)
            }
            let row = mark.names.map { values[$0] ?? nil }
            rows[Record.key(row)] = row
        }
        return Answer(placements: Record.ordered(rows).map { Dictionary(uniqueKeysWithValues: zip(mark.names, $0)) }, readAt: record.readAt)
    }

    private static let queue = DispatchQueue(label: "exact.widget-placements")
    private static func file(_ root: URL) -> URL { root.appendingPathComponent("widget-placements.json") }

    public static func read(root: URL?) -> [String: Record] {
        guard let root, let data = try? Data(contentsOf: file(root)) else { return [:] }
        return (try? JSONDecoder().decode([String: Record].self, from: data)) ?? [:]
    }

    public enum Write: Equatable {
        /// The stored read started later, or is this one.
        case kept
        /// Only the time of the read changed.
        case readAt
        /// The placements changed; the app is pinged.
        case placements
    }

    /// Keeps `record` as the kind's unless the stored read started later. A stored
    /// read later than `now` means the clock was set back, so it is replaced. The app
    /// is pinged only when the placements change: a ping asks every reader again, and
    /// a reader can cause a reload, which would make another read.
    @discardableResult
    public static func record(kind: String, _ record: Record, root: URL?, appID: String?, now: Date = Date()) -> Write {
        guard let root else { return .kept }
        return queue.sync {
            var all = read(root: root)
            let stored = all[kind]
            if let stored, stored == record || (stored.readAt > record.readAt && stored.readAt <= milliseconds(now)) { return .kept }
            all[kind] = record
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys]
            guard let data = try? encoder.encode(all), (try? data.write(to: file(root), options: .atomic)) != nil else { return .kept }
            if stored?.holdsTheSame(as: record) == true { return .readAt }
            if let appID {
                CFNotificationCenterPostNotification(CFNotificationCenterGetDarwinNotifyCenter(), CFNotificationName((appID + ".widget-placements") as CFString), nil, nil, true)
            }
            return .placements
        }
    }
}
