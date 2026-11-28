import XCTest
import ExactCore
@testable import ExactIndexMirror
@testable import ExactWidgetPublication

/// The record of a kind's placed widgets, from the extension's write to the app's answer (LLP 1126.005 D4).
final class WidgetPlacementsTests: XCTestCase {
    private var root: URL!
    private var clock = Date()
    private var scheduled: [(delay: TimeInterval, work: () -> Void)] = []
    private var reloads: [String] = []
    private let rows = ["shelf", "book"]
    private let piranesi = ["shelf": "reading", "book": "b1"], finished = ["shelf": "done"]
    private let mark = WidgetPlacementRecords.Mark(names: ["shelf", "book"], digest: "rows", within: ["book": (kind: "book", row: "shelf")])

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("placements-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        WidgetPlacements.marks = ["progress": mark, "cover": mark]
        WidgetPlacements.now = { [unowned self] in clock }
        WidgetPlacements.schedule = { [unowned self] delay, work in scheduled.append((delay, work)) }
        WidgetPlacements.reloaded = [:]
        WidgetPlacements.unsettled = [:]
        WidgetPlacements.due = nil
        WidgetPlacements.activated = .distantPast
    }
    override func tearDown() {
        try? FileManager.default.removeItem(at: root)
        WidgetPlacements.marks = [:]
        WidgetPlacements.now = Date.init
        WidgetPlacements.schedule = { delay, work in DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work) }
    }

    private func extensionRecords(_ listed: [[String: String]?]?, asked: [String: String]?, kind: String = "progress") {
        WidgetPlacementRecords.record(kind: kind, parameters: rows, digest: mark.digest, listed: listed, asked: asked, root: root, appID: nil, now: clock)
    }
    private func ask(_ counts: [String: Int]?, kind: String = "progress") -> (ready: Bool, books: [String?]) {
        var answer: [String: Any] = [:]
        WidgetPlacements.answer(kind: kind, root: root, counts: { $0(counts) }, reload: { [unowned self] in reloads.append($0) }) { answer = $0 }
        let placements = answer["placements"] as? [[String: Any]] ?? []
        return (answer["ready"] as? Bool ?? false, placements.map { $0["book"] as? String })
    }

    func testTheAnswerIsThisBuildsRecordOfAsManyPlacementsAsWidgetKitCounts() {
        extensionRecords([piranesi, finished], asked: piranesi)
        let matched = ask(["progress": 2, "library": 1])
        XCTAssertTrue(matched.ready)
        XCTAssertEqual(matched.books, [nil, "b1"], "an unchosen row is null")
        XCTAssertEqual(reloads, [])

        WidgetPlacements.marks["progress"]?.digest = "other values under the same names"
        XCTAssertFalse(ask(["progress": 2]).ready, "a record written for other rows, values or defaults is another build's")
        XCTAssertEqual(reloads, ["progress"], "the extension is asked to record it again")
        WidgetPlacements.marks["progress"] = mark
        XCTAssertTrue(ask(["progress": 2]).ready)

        XCTAssertFalse(ask(["progress": 1]).ready, "a removal runs no timeline: the record is stale")
        XCTAssertEqual(reloads, ["progress", "progress"])
        _ = ask(["progress": 1])
        XCTAssertEqual(reloads.count, 2, "one reload for one mismatch")
        _ = ask(["progress": 3])
        XCTAssertEqual(reloads.count, 3, "another count is another mismatch")
        clock += WidgetPlacements.interval
        _ = ask(["progress": 3])
        XCTAssertEqual(reloads.count, 4, "a mismatch that stays is asked for again at the next check")

        let none = ask(["library": 1])
        XCTAssertTrue(none.ready)
        XCTAssertEqual(none.books, [], "no placement of the kind needs no record")
        XCTAssertFalse(ask(["cover": 1], kind: "cover").ready, "placed but never recorded")

        extensionRecords([piranesi, nil], asked: piranesi)
        XCTAssertFalse(ask(["progress": 2]).ready, "a placement the extension could not read is not left out")
        extensionRecords(nil, asked: piranesi)
        XCTAssertFalse(ask(["progress": 2]).ready, "WidgetKit did not answer the extension")
    }

    func testAnUnknownAnswerIsCheckedAgainUntilItResolves() {
        extensionRecords([piranesi, finished], asked: piranesi)
        XCTAssertFalse(ask(["progress": 1]).ready)
        XCTAssertEqual(reloads, ["progress"])
        XCTAssertEqual(scheduled.map(\.delay), [WidgetPlacements.interval], "a mismatch keeps a check pending")

        let asksAgain = expectation(forNotification: Notification.Name("exact.widgets.placementsChanged"), object: nil)
        scheduled.removeFirst().work()
        wait(for: [asksAgain], timeout: 5)
        clock += WidgetPlacements.interval
        let gone = ask(["progress": 0])
        XCTAssertTrue(gone.ready, "the last widget went: no timeline, activation or ping is needed")
        XCTAssertEqual(gone.books, [])

        XCTAssertFalse(ask(nil).ready, "unknown while WidgetKit does not answer the app")
        XCTAssertEqual(scheduled.map(\.delay), [WidgetPlacements.interval], "one check stays pending")
        XCTAssertEqual(reloads, ["progress"], "the record is not at fault")

        scheduled.removeFirst().work()
        clock += WidgetPlacementRecords.lag * 2
        XCTAssertFalse(ask(nil).ready)
        XCTAssertEqual(scheduled.map(\.delay), [WidgetPlacements.slow], "past the first checks an unknown answer is checked at a slower pace")
        let recovers = expectation(forNotification: Notification.Name("exact.widgets.placementsChanged"), object: nil)
        scheduled.first?.work()
        wait(for: [recovers], timeout: 5)
        XCTAssertTrue(ask(["library": 1]).ready, "WidgetKit answers again with no activation and no widget to ping")
    }

    func testAnEditTheExtensionReadFromWidgetKitsOldListIsNotAnswered() {
        let dune = ["shelf": "reading", "book": "b2"]
        extensionRecords([piranesi], asked: piranesi)
        XCTAssertEqual(ask(["progress": 1]).books, ["b1"])

        extensionRecords([piranesi], asked: dune)
        XCTAssertFalse(ask(["progress": 1]).ready, "the timeline was for a configuration WidgetKit did not list yet")
        XCTAssertEqual(reloads, ["progress"], "so the extension is asked to read again")
        XCTAssertFalse(ask(["progress": 0]).ready, "no count answers while a placement waits to be listed")

        clock += WidgetPlacementRecords.lag * 4
        XCTAssertFalse(ask(["progress": 1]).ready, "however long the app was suspended, only a read settles it")
        extensionRecords([piranesi], asked: dune)
        XCTAssertFalse(ask(["progress": 1]).ready, "the reloaded timeline read the old list again")
        extensionRecords([piranesi, finished], asked: finished)
        XCTAssertFalse(ask(["progress": 2]).ready, "another widget's timeline does not settle it")

        extensionRecords([dune], asked: dune)
        let settled = ask(["progress": 1])
        XCTAssertTrue(settled.ready)
        XCTAssertEqual(settled.books, ["b2"])

        extensionRecords([dune], asked: piranesi)
        XCTAssertFalse(ask(["progress": 1]).ready, "a timeline for a configuration that is not placed")
        clock += WidgetPlacementRecords.lag - 1
        extensionRecords([dune], asked: dune)
        XCTAssertFalse(ask(["progress": 1]).ready, "a read too soon after that timeline keeps it")
        clock += 1
        extensionRecords([dune, nil], asked: dune)
        XCTAssertFalse(ask(["progress": 2]).ready, "as does a read that could not decode a placement")
        extensionRecords([dune], asked: dune)
        XCTAssertEqual(ask(["progress": 1]).books, ["b2"], "a whole read without it, later than the lag, lets it go")
    }

    func testAReadThatFailedStillHoldsTheConfigurationOfItsTimeline() {
        extensionRecords(nil, asked: piranesi)
        clock += WidgetPlacementRecords.lag * 4
        XCTAssertFalse(ask(["library": 1]).ready, "a timeline was made for a widget WidgetKit does not count yet")
        XCTAssertEqual(reloads, ["progress"])

        extensionRecords([], asked: piranesi)
        clock += WidgetPlacementRecords.lag
        XCTAssertFalse(ask(["library": 1]).ready, "the extension answered the reload, so the widget is there")
        clock += WidgetPlacementRecords.lag - 1
        XCTAssertFalse(ask(["library": 1]).ready)
        clock += 1
        let gone = ask(["library": 1])
        XCTAssertTrue(gone.ready, "no timeline followed a reload for the whole lag: no widget of the kind is left")
        XCTAssertEqual(gone.books, [])
        XCTAssertTrue(ask(["library": 1]).ready, "and the answer stays")
        WidgetPlacements.reloaded = [:]
        XCTAssertTrue(ask(["library": 1]).ready, "after the next activation too")
        XCTAssertEqual(reloads.count, 3, "with no further reload")
    }

    func testIdsThatDifferOnlyInTheirUnicodeFormAreDifferentPlacements() {
        let composed = ["shelf": "reading", "book": "\u{e9}"], decomposed = ["shelf": "reading", "book": "e\u{301}"]
        extensionRecords([composed], asked: composed)
        XCTAssertTrue(WidgetPlacementRecords.record(kind: "progress", parameters: rows, digest: mark.digest, listed: [decomposed], asked: decomposed, root: root, appID: nil, now: clock),
                      "an edit to the other form is written")
        XCTAssertEqual(ask(["progress": 1]).books.map { $0.map { Array($0.unicodeScalars) } }, [Array("e\u{301}".unicodeScalars)])
        extensionRecords([composed, decomposed], asked: composed)
        XCTAssertEqual(ask(["progress": 2]).books.count, 2, "and the two are kept apart")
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
        extensionRecords([piranesi, dune], asked: piranesi)
        XCTAssertEqual(ask(["progress": 2]).books, ["b1", "b2"])

        let asksAgain = expectation(forNotification: Notification.Name("exact.widgets.placementsChanged"), object: nil)
        publish(["b1": "done", "b2": "reading"])
        wait(for: [asksAgain], timeout: 5)
        XCTAssertEqual(ask(["progress": 2]).books, ["b2", nil], "an entry published under another parent is none, with no timeline between")
        publish(["b1": "done", "b2": "done"])
        let moved = ask(["progress": 2])
        XCTAssertTrue(moved.ready, "two placements that now give the same values still count as two")
        XCTAssertEqual(moved.books, [nil], "and are one configuration")
        publish(["b1": "reading", "b2": "done"])
        XCTAssertEqual(ask(["progress": 2]).books, ["b1", nil], "the saved choice is answered again when its entry is back")
    }

    func testActivationAsksAgainOnceHoweverOftenInstalled() {
        WidgetPlacements.install(root: root, appID: nil)
        WidgetPlacements.install(root: root, appID: nil)
        extensionRecords([piranesi, finished], asked: piranesi)
        _ = ask(["progress": 1])
        _ = ask(["progress": 1])
        XCTAssertEqual(reloads, ["progress"])
        var changes = 0
        let observer = NotificationCenter.default.addObserver(forName: Notification.Name("exact.widgets.placementsChanged"), object: nil, queue: nil) { _ in changes += 1 }
        defer { NotificationCenter.default.removeObserver(observer) }
        #if os(macOS)
        NotificationCenter.default.post(name: Notification.Name("NSApplicationDidBecomeActiveNotification"), object: nil)
        #else
        NotificationCenter.default.post(name: Notification.Name("UIApplicationDidBecomeActiveNotification"), object: nil)
        #endif
        XCTAssertEqual(changes, 1, "one activation asks the readers once")
        _ = ask(["progress": 1])
        XCTAssertEqual(reloads, ["progress", "progress"], "a mismatch still there after activation asks WidgetKit again")
        XCTAssertTrue(ask(["progress": 2]).ready)
    }
}
