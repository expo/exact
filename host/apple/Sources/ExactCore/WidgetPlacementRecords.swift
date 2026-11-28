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
        public var count: Int
        public var complete: Bool
        public var placements: [[String: String?]]
        public var unlisted: [Waiting]

        public init(parameters: [String], listed: [[String: String]?]?, asked: [String: String]?, after earlier: Record? = nil, now: Date = Date()) {
            self.parameters = parameters
            let decoded = (listed ?? []).compactMap { $0 }
            count = listed?.count ?? 0
            complete = listed != nil && decoded.count == count
            let row = { (values: [String: String]) in parameters.map { values[$0] } }
            var rows: [Data: [String?]] = [:]
            for values in decoded { rows[Record.key(row(values))] = row(values) }
            placements = Record.ordered(rows).map { Dictionary(uniqueKeysWithValues: zip(parameters, $0)) }
            let stamp = now.timeIntervalSinceReferenceDate
            var waiting: [Data: Waiting] = [:]
            if earlier?.parameters == parameters {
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

        private static func ordered<Value>(_ rows: [Data: Value]) -> [Value] {
            rows.keys.sorted { $0.lexicographicallyPrecedes($1) }.compactMap { rows[$0] }
        }

        private static func key(_ row: [String?]) -> Data {
            (try? JSONSerialization.data(withJSONObject: row.map { $0.map { $0 as Any } ?? NSNull() })) ?? Data()
        }
    }

    public enum Answer: Equatable {
        case placed([[String: String?]])
        case unknown
    }

    public static func answer(_ record: Record?, parameters: [String]?, placed: Int, silent: TimeInterval = 0) -> Answer {
        let current = record.flatMap { $0.parameters == parameters ? $0 : nil }
        if placed == 0 { return current?.waits == true && silent < lag ? .unknown : .placed([]) }
        guard let current, current.complete, current.count == placed, !current.waits else { return .unknown }
        return .placed(current.placements)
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

    @discardableResult
    public static func record(kind: String, parameters: [String], listed: [[String: String]?]?, asked: [String: String]?, root: URL?, appID: String?, now: Date = Date()) -> Bool {
        guard let root else { return false }
        return queue.sync {
            var all = read(root: root)
            let record = Record(parameters: parameters, listed: listed, asked: asked, after: all[kind], now: now)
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
