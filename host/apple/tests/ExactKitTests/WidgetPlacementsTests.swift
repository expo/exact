import XCTest
import ExactCore
@testable import ExactIndexMirror
@testable import ExactWidgetPublication

/// The record of a kind's placed widgets, from the extension's read to the app's answer (LLP 1126.005 D4).
final class WidgetPlacementsTests: XCTestCase {
    private var root: URL!
    private var reloads: [String] = []
    private let rows = ["shelf", "book"]
    private let piranesi = ["shelf": "reading", "book": "b1"], finished = ["shelf": "done"]
    private let mark = WidgetPlacementRecords.Mark(names: ["shelf", "book"], digest: "rows", within: ["book": (kind: "book", row: "shelf")])
    private let now = Date(timeIntervalSince1970: 1_764_374_400)

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("placements-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        WidgetPlacements.marks = ["progress": mark, "cover": mark]
        WidgetPlacements.activation = 0
        WidgetPlacements.reloadedIn = [:]
    }
    override func tearDown() {
        try? FileManager.default.removeItem(at: root)
        WidgetPlacements.marks = [:]
    }

    /// A read that started `ago` seconds before `now`.
    @discardableResult
    private func extensionReads(_ listed: [[String: String]], ago: TimeInterval = 0, kind: String = "progress", digest: String? = nil) -> Bool {
        let record = WidgetPlacementRecords.Record(parameters: rows, digest: digest ?? mark.digest, listed: listed,
                                                   readAt: WidgetPlacementRecords.milliseconds(now - ago))
        return WidgetPlacementRecords.record(kind: kind, record, root: root, appID: nil, now: now)
    }
    private func ask(kind: String = "progress") -> (readAt: Double?, books: [String?]) {
        var answer: [String: Any] = [:]
        WidgetPlacements.answer(kind: kind, root: root, reload: { [unowned self] in reloads.append($0) }) { answer = $0 }
        let placements = answer["placements"] as? [[String: Any]] ?? []
        return (answer["readAt"] as? Double, placements.map { $0["book"] as? String })
    }

    func testTheAnswerIsTheLastReadOfThisBuildsRowsWithItsTime() {
        XCTAssertNil(ask().readAt, "no read yet")
        XCTAssertEqual(ask().books, [])

        extensionReads([piranesi, finished, piranesi], ago: 5)
        let read = ask()
        XCTAssertEqual(read.readAt, WidgetPlacementRecords.milliseconds(now - 5), "the time the read started")
        XCTAssertEqual(read.books, [nil, "b1"], "an unchosen row is null, and equal placements are one")

        WidgetPlacements.marks["progress"]?.digest = "other values under the same names"
        XCTAssertNil(ask().readAt, "a record written for other rows, values or defaults is another build's")
        XCTAssertEqual(ask().books, [])
        WidgetPlacements.marks["progress"] = mark

        extensionReads([])
        XCTAssertEqual(ask().books, [], "a read that lists none of the kind")
        XCTAssertEqual(ask().readAt, WidgetPlacementRecords.milliseconds(now))
        XCTAssertNil(ask(kind: "cover").readAt, "another kind has its own record")
    }

    func testAnEarlierReadNeverReplacesALaterOne() {
        XCTAssertTrue(extensionReads([piranesi], ago: 10))
        XCTAssertTrue(extensionReads([finished], ago: 4), "a later read replaces it")
        XCTAssertFalse(extensionReads([piranesi], ago: 7), "a slow read that started before it does not")
        XCTAssertEqual(ask().books, [nil])
        XCTAssertFalse(extensionReads([finished], ago: 4), "the same read again writes nothing")

        extensionReads([finished, piranesi], kind: "cover")
        XCTAssertEqual(ask().books, [nil], "a write of another kind keeps this one")
        XCTAssertEqual(ask(kind: "cover").books, [nil, "b1"])

        XCTAssertTrue(extensionReads([piranesi], ago: -60), "a read from a clock that runs ahead")
        XCTAssertTrue(extensionReads([finished], ago: 0), "is replaced once it is later than the present: the clock was set back")
        XCTAssertEqual(ask().books, [nil])
    }

    func testIdsThatDifferOnlyInTheirUnicodeFormAreDifferentPlacements() {
        let composed = ["shelf": "reading", "book": "\u{e9}"], decomposed = ["shelf": "reading", "book": "e\u{301}"]
        extensionReads([composed], ago: 1)
        XCTAssertTrue(extensionReads([decomposed]), "a read of the other form is written")
        XCTAssertEqual(ask().books.map { $0.map { Array($0.unicodeScalars) } }, [Array("e\u{301}".unicodeScalars)])
        extensionReads([composed, decomposed], ago: -1)
        XCTAssertEqual(ask().books.count, 2, "and the two are kept apart")
    }

    func testAPlacementFollowsWhereItsEntryIsPublishedNow() throws {
        let file = ExactContentIndex.file
        ExactContentIndex.file = root.appendingPathComponent("exact-content-index.json")
        ExactContentIndex.widgetKinds = ["book", "shelf"]
        ExactContentIndex.widgetRoot = root
        defer { ExactContentIndex.widgetKinds = []; ExactContentIndex.widgetRoot = nil; ExactContentIndex.file = file }
        func publish(_ shelves: KeyValuePairs<String, String>) {
            let books = shelves.map { JSONValue.fields(["id": $0.key, "title": $0.key, "url": "/book/\($0.key)"]) }
            XCTAssertNil(ExactContentIndex.set(kind: "book", books, within: JSONValue.from(shelves.map { ["id": $0.key, "within": [$0.value]] })))
        }
        let dune = ["shelf": "reading", "book": "b2"]
        publish(["b1": "reading", "b2": "reading"])
        extensionReads([piranesi, dune])
        XCTAssertEqual(ask().books, ["b1", "b2"])

        let asksAgain = expectation(forNotification: Notification.Name("exact.widgets.placementsChanged"), object: nil)
        publish(["b1": "done", "b2": "reading"])
        wait(for: [asksAgain], timeout: 5)
        XCTAssertEqual(ask().books, ["b2", nil], "an entry published under another parent is none, with no read between")
        publish(["b1": "done", "b2": "done"])
        XCTAssertEqual(ask().books, [nil], "two placements that now give the same values are one configuration")
        publish(["b1": "reading", "b2": "done"])
        XCTAssertEqual(ask().books, ["b1", nil], "the saved choice is answered again when its entry is back")
    }

    func testEachActivationReloadsAKindOnceAndAsksTheReadersAgain() {
        WidgetPlacements.install(root: root, appID: nil)
        WidgetPlacements.install(root: root, appID: nil)
        _ = ask()
        XCTAssertEqual(reloads, [], "a launch that has not become active reloads nothing")
        var changes = 0
        let observer = NotificationCenter.default.addObserver(forName: Notification.Name("exact.widgets.placementsChanged"), object: nil, queue: nil) { _ in changes += 1 }
        defer { NotificationCenter.default.removeObserver(observer) }
        func activate() {
            #if os(macOS)
            NotificationCenter.default.post(name: Notification.Name("NSApplicationDidBecomeActiveNotification"), object: nil)
            #else
            NotificationCenter.default.post(name: Notification.Name("UIApplicationDidBecomeActiveNotification"), object: nil)
            #endif
        }
        activate()
        XCTAssertEqual(changes, 1, "one activation asks the readers once, however often installed")
        _ = ask()
        _ = ask()
        _ = ask(kind: "cover")
        XCTAssertEqual(reloads, ["progress", "cover"], "each kind once in an activation")
        activate()
        _ = ask()
        XCTAssertEqual(reloads, ["progress", "cover", "progress"])
    }
}
