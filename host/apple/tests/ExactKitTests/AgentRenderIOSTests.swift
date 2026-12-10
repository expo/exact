#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactTraces

/// The agent's `perf render` (LLP 1144 D10) over a screen of known counts
/// (`tests/fixtures/render-inventory.contract`): a rounded clip around padded
/// content counts as `corner` with the card's pixels, a masked box as `mask`, a
/// fixed bar's filter as `fixed`, each in its node's row; a mask below the port
/// is mounted and not shown; the rows stay whole and add up to `features`; and
/// the read takes model values where a trace's takes an animation's.
final class AgentRenderIOSTests: XCTestCase {
    private var session: ExactSession?
    override func tearDown() { session?.destroy(); session = nil; super.tearDown() }

    func testTheInventoryOfAScreenOfKnownCounts() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "the inventory reads a window's layers") }
        let (agent, window) = try mounted(in: scene)
        let p = agent.session.presenter
        func node(_ testId: String) throws -> NodeView { try XCTUnwrap(p.views.values.first { $0.props["testId"] == testId }, testId) }
        // Exact gives no iOS box a Core Animation filter, so the fixture's bar takes one as UIKit's own layers do
        try node("bar").layer.compositingFilter = "multiplyBlendMode"
        let scale = Double(window.traitCollection.displayScale)
        func px(_ w: Double, _ h: Double) -> Double { (w * h * scale * scale).rounded() }
        let feed = try XCTUnwrap(try node("feed").scrollView)

        let followed = try reply(agent.render(["scroller": Int(try node("feed").id)]))
        XCTAssertEqual(followed.reply["scroller"] as? String, "feed")
        XCTAssertEqual(followed.reply["offset"] as? Double, 0)
        XCTAssertNotNil(followed.reply["ms"])
        XCTAssertNil(followed.reply["loading"] ?? followed.reply["moving"] ?? followed.reply["rastering"], "the screen settled")
        XCTAssertEqual(followed.row("corner", "card"), ["corner", "content", "card", 16, 120, 1, 1, px(358, 120)] as NSArray, "the card's whole box, padding included")
        XCTAssertEqual(followed.row("mask", "faded"), ["mask", "content", "faded", 168, 100, 1, 1, px(358, 100)] as NSArray)
        XCTAssertEqual(followed.row("mask", "faded-below"), ["mask", "content", "faded-below", 2426, 100, 1, 0, 0] as NSArray, "mounted below the port, not shown")
        let bar = try XCTUnwrap(followed.row("filter", "bar"))
        XCTAssertEqual([bar[1], bar[5], bar[6], bar[7]] as NSArray, ["fixed", 1, 1, px(390, 60)] as NSArray)
        for i in 0..<45 {
            XCTAssertEqual(followed.row("mask", "dot-\(i)"), ["mask", "content", "dot-\(i)", 300 + Double(i / 12 * 30), 20, 1, 1, px(20, 20)] as NSArray, "every node keeps its row")
        }
        // Each kind's rows add up to its features: the shown layers and their pixels
        let features = try XCTUnwrap(followed.reply["features"] as? [String: [Double]])
        for kind in FrameSampler.renderFeatures {
            let rows = followed.rows.filter { $0[0] as? String == kind }
            XCTAssertEqual(features[kind], [rows.reduce(0) { $0 + Double($1[6] as? Int ?? 0) }, rows.reduce(0) { $0 + ($1[7] as? Double ?? 0) }], kind)
        }

        // A trace merges the 47 masks in the feed into one row of their sums, where the agent keeps each
        let traced = FrameSampler.renderInventory(in: window, scroller: feed)
        let merged = try XCTUnwrap((traced["rows"] as? [[Any]])?.first { $0[0] as? String == "mask" && $0[1] as? String == "content" })
        XCTAssertEqual(merged as NSArray, ["mask", "content", "47 nodes", 168, 2358, 47, 46, px(358, 100) + 45 * px(20, 20)] as NSArray)

        // Held by an animation, the card is drawn 50 points down and the bar below the window: a trace reads where
        // they are drawn, the card in the feed's content coordinates, and the agent their model values
        for (view, by) in [(try node("card"), 50.0), (try node("bar"), 1000)] {
            let held = CABasicAnimation(keyPath: "position.y")
            held.fromValue = view.layer.position.y + by; held.toValue = held.fromValue; held.duration = 1000
            view.layer.add(held, forKey: "held")
        }
        let card = try node("card").layer
        let end = Date(timeIntervalSinceNow: 5)
        while card.presentation()?.position.y != card.position.y + 50, Date() < end { RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05)) }
        let drawnRows = try XCTUnwrap(FrameSampler.renderInventory(in: window, scroller: feed, collapse: false)["rows"] as? [[Any]])
        func drawn(_ kind: String, _ node: String) -> [Any]? { drawnRows.first { $0[0] as? String == kind && $0[2] as? String == node } }
        XCTAssertEqual(drawn("corner", "card")?[3] as? Double, 66)
        XCTAssertNil(drawn("filter", "bar"), "the bar is drawn outside the window")
        let model = try reply(agent.render(["scroller": Int(try node("feed").id)]))
        XCTAssertEqual(model.row("corner", "card")?[3] as? Double, 16)
        XCTAssertEqual(model.row("filter", "bar")?[7] as? Double, px(390, 60))
        for name in ["card", "bar"] { try node(name).layer.removeAnimation(forKey: "held") }

        // What UIKit adds to a scroller beside its content view (an edge effect, its indicators) stays fixed
        let chrome = UIView(frame: CGRect(x: 0, y: 0, width: 390, height: 40))
        chrome.layer.mask = CALayer()
        chrome.layer.mask?.frame = chrome.bounds
        feed.addSubview(chrome)
        XCTAssertEqual(try reply(agent.render(["scroller": Int(try node("feed").id)])).row("mask", "feed")?[1] as? String, "fixed")
        chrome.removeFromSuperview()

        // With no scroller followed every row is the window's, and what lies outside it has none
        let unfollowed = try reply(agent.render([:]))
        XCTAssertNil(unfollowed.reply["scroller"])
        XCTAssertEqual(unfollowed.row("corner", "card")?[1] as? String, "fixed")
        XCTAssertEqual(unfollowed.row("corner", "card")?[7] as? Double, px(358, 120))
        XCTAssertNil(unfollowed.row("mask", "faded-below"))
        // The document's own scroller holds the bar too
        let page = try reply(agent.render(["scroller": "page"]))
        XCTAssertEqual(page.reply["scroller"] as? String, "page")
        XCTAssertEqual(page.row("filter", "bar")?[1] as? String, "content")

        XCTAssertEqual(agent.render(["scroller": Int(try node("bar").id)])["error"] as? String,
                       "perf render: view \(try node("bar").id) does not scroll; name the node whose overflow scrolls, or page for the document's own scroller")
        XCTAssertEqual(agent.render(["scroller": 999_999])["error"] as? String, "perf render: no view 999999 is mounted")
        XCTAssertEqual(agent.render(["scroller": "feed"])["malformed"] as? Bool, true)
        let installed = TraceLink.renderInventory
        TraceLink.renderInventory = nil
        defer { TraceLink.renderInventory = installed }
        XCTAssertTrue((agent.render([:])["error"] as? String)?.contains("ExactTraces.install()") == true)
    }

    /// A row's pixels are whole and a kind's rows add up to its rounded total: each rounded down, then a pixel each
    /// to the rows that lost the most, the first of equals first.
    func testRowsApportionTheirPixelsToTheTotal() {
        let rows = [100.6, 100.6, 50.2].enumerated().map {
            FrameSampler.RenderRow(kind: "mask", place: "content", node: "n\($0)", top: 0, bottom: 1, count: 1, shown: 1, pixels: $1)
        }
        XCTAssertEqual(FrameSampler.apportioned(rows, totals: ["mask": 251.4]).map(\.pixels), [101, 100, 50])
        let metal = FrameSampler.RenderRow(kind: "metal", place: "fixed", node: "", top: 0, bottom: 1, count: 1, shown: 1, pixels: 10.5)
        XCTAssertEqual(FrameSampler.apportioned([metal], totals: [:]).map(\.pixels), [11], "a kind with no total rounds its own")
    }

    private struct Reply {
        let reply: [String: Any], rows: [[Any]]
        func row(_ kind: String, _ node: String) -> NSArray? { rows.first { $0[0] as? String == kind && $0[2] as? String == node }.map { $0 as NSArray } }
    }

    private func reply(_ r: [String: Any]) throws -> Reply {
        XCTAssertNil(r["error"], "\(r["error"] ?? "")")
        XCTAssertEqual(r["columns"] as? [String], ["kind", "place", "node", "top", "height", "count", "shown", "pixels"])
        return Reply(reply: r, rows: try XCTUnwrap(r["rows"] as? [[Any]]))
    }

    private func mounted(in scene: UIWindowScene) throws -> (Agent, UIWindow) {
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 390, height: 844)
        window.rootViewController = UIViewController()
        window.makeKeyAndVisible()
        let session = ExactApp.shared.makeSession(label: "render-inventory")
        self.session = session
        XCTAssertNil(session.boot(plan: try fixturePlan("RENDER_INVENTORY"), size: window.bounds.size).error)
        session.presenter.viewport.frame = window.bounds
        window.rootViewController?.view.addSubview(session.presenter.viewport)
        session.presenter.viewport.layoutIfNeeded()
        return (Agent(session: session), window)
    }
}
#endif
