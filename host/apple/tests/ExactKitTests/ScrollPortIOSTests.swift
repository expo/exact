#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit

/// A bordered scroller's scroll view sits at its padding box (expo/exact#1947): its bounds and one layer radius clip
/// the padding edge, with no mask on the scrolling layer, while its children, CSS's scroll metrics and its touches stay
/// as they were with the scroll view at the border box.
///   bun host/apple/build.mjs --test --ios --only ScrollPortIOSTests
final class ScrollPortIOSTests: XCTestCase {
    private var window: UIWindow?
    override func tearDown() {
        window?.isHidden = true
        window = nil
        super.tearDown()
    }

    /// A 120 point scroller at the window's (0, 0), blue, scrolling both axes, holding one red child at its padding
    /// edge, 104 wide and 300 tall.
    private func scroller(_ rows: [String: Any], frame: CGRect = CGRect(x: 0, y: 0, width: 120, height: 120),
                          in window: UIWindow? = nil) -> (Presenter, NodeView, NodeView, ScrollView) {
        let p = Presenter(), w = window ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 200, height: 200))
        self.window = w
        p.viewport.frame = w.bounds; (w.rootViewController?.view ?? w).addSubview(p.viewport); w.makeKeyAndVisible()
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"], ["op": "create", "id": 2, "kind": "view"],
            ["op": "create", "id": 3, "kind": "view", "style": ["background_color": [255, 0, 0, 255]]],
            look(rows),
            ["op": "children", "id": 2, "ids": [3]], ["op": "children", "id": 1, "ids": [2]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0, "y": 0, "w": w.bounds.width, "h": w.bounds.height],
            ["op": "frame", "id": 2, "x": frame.minX, "y": frame.minY, "w": frame.width, "h": frame.height],
        ] + laid(rows)))
        // Its frame, port and clip settle with the batch, before any display
        return (p, p.views[2]!, p.views[3]!, p.views[2]!.scroll!)
    }

    private func look(_ rows: [String: Any]) -> [String: Any] {
        ["op": "style", "id": 2, "style": rows.merging(["overflow_x": "auto", "overflow_y": "auto", "background_color": [0, 0, 255, 255]]) { a, _ in a }]
    }

    /// What the kernel lays out for `rows`: the child at the padding edge, the content to its end and the bottom border.
    private func laid(_ rows: [String: Any], width: CGFloat = 120) -> [[String: Any]] {
        let all = rows["border_width"] as? Double ?? 0
        let top = rows["border_width_top"] as? Double ?? all, bottom = rows["border_width_bottom"] as? Double ?? all
        let left = rows["border_width_left"] as? Double ?? all, right = rows["border_width_right"] as? Double ?? all
        return [["op": "frame", "id": 3, "x": left, "y": top, "w": Double(width) - left - right, "h": 300],
                ["op": "content", "id": 2, "w": Double(width), "h": top + 300 + bottom]]
    }

    /// The scroller's pixels at 1x, 120 points square.
    private func shot(_ node: NodeView, _ child: NodeView) throws -> (Int, Int) -> [UInt8] {
        window?.layoutIfNeeded()
        node.layer.displayIfNeeded(); child.layer.displayIfNeeded()
        let context = try XCTUnwrap(CGContext(data: nil, width: 120, height: 120, bitsPerComponent: 8, bytesPerRow: 480,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        context.translateBy(x: 0, y: 120); context.scaleBy(x: 1, y: -1)
        node.layer.render(in: context)
        let bytes = Array(UnsafeBufferPointer(start: try XCTUnwrap(context.data).assumingMemoryBound(to: UInt8.self), count: 120 * 480))
        return { x, y in Array(bytes[(y * 480 + x * 4)..<(y * 480 + x * 4 + 4)]) }
    }

    /// Half green over the blue ground, with none of the child's red.
    private func borderOverGround(_ ink: [UInt8], _ message: String, line: UInt = #line) {
        XCTAssertEqual(ink[0], 0, message, line: line)
        XCTAssertEqual(Double(ink[1]), 128, accuracy: 2, message, line: line)
        XCTAssertEqual(Double(ink[2]), 127, accuracy: 2, message, line: line)
    }

    /// The scroll view of an 8 point bordered scroller with radius 24 sits at the padding box, (8, 8, 104, 104), and
    /// clips with its bounds and the padding edge's radius, 16, with no mask; its square twin with its bounds alone.
    /// Either way a translucent border shows the box's ground and the child reaches the padding edge, scrolled or not.
    func testABorderedScrollerClipsWithItsOwnBoundsAndRadius() throws {
        let border: [String: Any] = ["border_radius": 24.0, "border_width": 8.0, "border_color_top": [0, 255, 0, 128]]
        let (p, node, child, scroll) = scroller(border)
        let red: [UInt8] = [255, 0, 0, 255], clear: [UInt8] = [0, 0, 0, 0]
        for offset: CGFloat in [0, 40] {
            scroll.contentOffset.y = offset
            let at = try shot(node, child)
            XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 8, width: 104, height: 104), "the scroll view is at the padding box")
            XCTAssertNil(scroll.layer.mask, "no mask moves with the scrolling layer, scrolled by \(offset)")
            XCTAssertEqual(scroll.layer.cornerRadius, 16, "the padding edge's radius")
            XCTAssertEqual(scroll.layer.cornerCurve, .circular)
            XCTAssertTrue(scroll.clipsToBounds)
            XCTAssertEqual(at(60, 60), red)
            XCTAssertEqual(at(14, 14), red, "the child reaches the padding edge's curve, scrolled by \(offset)")
            borderOverGround(at(10, 10), "and stops there, scrolled by \(offset)")
            borderOverGround(at(60, 4), "and along its side, scrolled by \(offset)")
            XCTAssertEqual(at(3, 3), clear)
        }
        scroll.contentOffset.y = 0
        /// The scroll view's layer is the one rounded clip: the node that paints the border clips nothing.
        func oneClip(_ message: String, line: UInt = #line) {
            XCTAssertFalse(node.layer.masksToBounds, message, line: line)
            XCTAssertNil(node.layer.mask, message, line: line)
            XCTAssertNil(node.clipBox, message, line: line)
        }
        oneClip("both axes scroll")
        // One axis hidden, which clips the node's own layer at the border box.
        p.apply(wireBatch([look(border.merging(["overflow_x": "hidden"]) { _, b in b })]))
        _ = try shot(node, child)
        oneClip("one axis hidden")
        XCTAssertEqual(scroll.layer.cornerRadius, 16)
        XCTAssertNil(scroll.layer.mask)
        p.apply(wireBatch([look(border)]))

        p.apply(wireBatch([look(["border_width": 8.0, "border_color_top": [0, 255, 0, 128]])]))
        let at = try shot(node, child)
        XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 8, width: 104, height: 104), "a square twin too")
        XCTAssertNil(scroll.layer.mask, "its bounds are the square padding edge")
        XCTAssertEqual(scroll.layer.cornerRadius, 0)
        borderOverGround(at(4, 60), "the border shows the ground")
        XCTAssertEqual(at(10, 60), red)
    }

    /// At the padding box the scroller's children stay where layout put them and CSS's metrics are the padding box's:
    /// at rest and at both ends, with a fractional border, and as the borders move and come and go at rest.
    func testABorderedScrollersContentKeepsItsPlaceAndMetrics() throws {
        let border: [String: Any] = ["border_width": 8.0]
        let (p, node, child, scroll) = scroller(border)
        let w = try XCTUnwrap(window)
        func check(_ offset: CGFloat, childY: CGFloat, client: CGFloat = 104, _ message: String, line: UInt = #line) {
            w.layoutIfNeeded()
            let metrics = node.scrollMetricsValues()
            XCTAssertEqual(metrics[1], Double(offset), accuracy: 0.01, "scrollTop, \(message)", line: line)
            XCTAssertEqual(metrics[3], Double(client + 196), accuracy: 0.01, "scrollHeight, \(message)", line: line)
            XCTAssertEqual(metrics[5], Double(client), accuracy: 0.01, "clientHeight, \(message)", line: line)
            XCTAssertEqual(child.convert(child.bounds, to: w).minY, childY - offset, accuracy: 0.01, "the child's place, \(message)", line: line)
            XCTAssertEqual(child.convert(child.bounds, to: w).minX, 8, accuracy: 0.01, "the child's left, \(message)", line: line)
        }
        for offset: CGFloat in [0, 9, 33, 40, 196] {
            scroll.contentOffset.y = offset
            check(offset, childY: 8, "at \(offset)")
        }
        XCTAssertEqual(scroll.contentSize.height + scroll.adjustedContentInset.top + scroll.adjustedContentInset.bottom - scroll.bounds.height, 196,
                       accuracy: 0.01, "the range is the content's past the padding box")

        // The top border grows to 16 and the bottom one goes: the range stays. Away from the start the child, which
        // layout moves down by 8, is the scroll anchor and keeps its place on screen, so scrollTop moves by as much
        // (`ScrollAnchoringIOS.swift`), as with the scroll view at the border box.
        let moved: [String: Any] = ["border_width": 8.0, "border_width_top": 16.0, "border_width_bottom": 0.0]
        for offset: CGFloat in [40, 188] {
            p.apply(wireBatch([look(border)] + laid(border)))
            scroll.contentOffset.y = offset
            w.layoutIfNeeded()
            p.apply(wireBatch([look(moved)] + laid(moved)))
            check(offset + 8, childY: 16, "top 16 and bottom 0, from \(offset)")
            XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 16, width: 104, height: 104))
        }
        // The border goes and comes back at rest, the child keeping its place on screen.
        p.apply(wireBatch([look(border)] + laid(border)))
        scroll.contentOffset.y = 40
        let none: [String: Any] = ["border_width": 0.0]
        p.apply(wireBatch([look(none)] + laid(none)))
        w.layoutIfNeeded()
        XCTAssertEqual(node.scrollMetricsValues()[1], 32, accuracy: 0.01, "no border: the anchor keeps the child's place")
        XCTAssertEqual(child.convert(child.bounds, to: w).minY, -32, accuracy: 0.01)
        XCTAssertEqual(scroll.frame, CGRect(x: 0, y: 0, width: 120, height: 120), "and the scroll view is at the border box")
        p.apply(wireBatch([look(border)] + laid(border)))
        check(40, childY: 8, "the border back")

        // A fractional border clips on the device's pixel grid, and the port is what it leaves.
        let thin: [String: Any] = ["border_width": 1.2]
        scroll.contentOffset.y = 0
        p.apply(wireBatch([look(thin), ["op": "frame", "id": 3, "x": 1.2, "y": 1.2, "w": 117.6, "h": 300], ["op": "content", "id": 2, "w": 120, "h": 302.4]]))
        let b = node.devicePixels(1.2)
        w.layoutIfNeeded()
        XCTAssertEqual(scroll.frame, CGRect(x: b, y: b, width: 120 - 2 * b, height: 120 - 2 * b))
        XCTAssertEqual(node.scrollMetricsValues()[4], Double(120 - 2 * b), accuracy: 0.01, "clientWidth is the native port's")
        XCTAssertEqual(child.convert(child.bounds, to: w).minY, 1.2, accuracy: 1 / w.screen.scale + 0.01, "the child stays where layout put it, on the pixel grid")
    }

    /// The border strip outside the scroll view is still the scroll view's, at its place among the node's subviews; a
    /// child takes only touches inside the padding edge, its corners' curves included.
    func testABorderedScrollersBorderTakesItsTouches() throws {
        let (p, node, child, scroll) = scroller(["border_radius": 24.0, "border_width": 8.0])
        // The child as large as the box, under the border, as a row's hit slop may lie
        p.apply(wireBatch([["op": "frame", "id": 3, "x": 0, "y": 0, "w": 120, "h": 300]]))
        window?.layoutIfNeeded()
        for offset: CGFloat in [0, 40] {
            scroll.contentOffset.y = offset
            XCTAssertTrue(node.hitTest(CGPoint(x: 60, y: 4), with: nil) === scroll, "4 points into the border, scrolled by \(offset)")
            XCTAssertTrue(node.hitTest(CGPoint(x: 4, y: 60), with: nil) === scroll, "the left border, scrolled by \(offset)")
            XCTAssertTrue(node.hitTest(CGPoint(x: 10, y: 10), with: nil) === scroll, "between the inner curve and the inner rect, scrolled by \(offset)")
            XCTAssertTrue(node.hitTest(CGPoint(x: 60, y: 60), with: nil) === child, "inside the padding edge, scrolled by \(offset)")
            XCTAssertTrue(node.hitTest(CGPoint(x: 14, y: 14), with: nil) === child, "inside its curve, scrolled by \(offset)")
            XCTAssertNil(node.hitTest(CGPoint(x: 60, y: 121), with: nil), "outside the box")
        }
        scroll.contentOffset.y = 0

        // `pointer-events: none` on the scroller: an `auto` child is a target only inside the padding edge.
        p.apply(wireBatch([look(["border_radius": 24.0, "border_width": 8.0, "pointer_events": "none"]),
                           ["op": "style", "id": 3, "style": ["background_color": [255, 0, 0, 255], "pointer_events": "auto"]]]))
        XCTAssertNil(node.hitTest(CGPoint(x: 60, y: 4), with: nil), "under the border, nothing")
        XCTAssertTrue(node.hitTest(CGPoint(x: 60, y: 60), with: nil) === child)

        // An empty bordered scroller is its owner's under the border, as inside it.
        p.apply(wireBatch([look(["border_radius": 24.0, "border_width": 8.0]), ["op": "children", "id": 2, "ids": []],
                           ["op": "content", "id": 2, "w": 120, "h": 120]]))
        window?.layoutIfNeeded()
        XCTAssertTrue(node.hitTest(CGPoint(x: 60, y: 4), with: nil) === node, "the border of an empty scroller is its node's")
        XCTAssertTrue(node.hitTest(CGPoint(x: 60, y: 60), with: nil) === node, "as its inside is")
    }

    /// A scroller drawn past its box, a default glass surface and a windowed list keep the scroll view at the border
    /// box, with the padding edge as a mask where there is one.
    func testAReachedOrGlassScrollerKeepsItsScrollViewAtTheBorderBox() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "glass draws in a scene's window") }
        let rows: [String: Any] = ["border_radius": 24.0, "border_width": 8.0]
        let (p, node, _, scroll) = scroller(rows)
        XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 8, width: 104, height: 104))
        scroll.contentOffset.y = 40
        node.setReach(UIEdgeInsets(top: 20, left: 0, bottom: 0, right: 0))
        XCTAssertEqual(scroll.frame, node.laidOutBox.inset(by: UIEdgeInsets(top: -20, left: 0, bottom: 0, right: 0)), "reach on one side: the border box outset")
        XCTAssertEqual(scroll.portInset, .zero)
        XCTAssertEqual(node.scrollMetricsValues()[1], 40, accuracy: 0.01, "and scrollTop is kept")
        node.setReach(.zero)
        XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 8, width: 104, height: 104), "and back at the padding box")
        XCTAssertEqual(node.scrollMetricsValues()[1], 40, accuracy: 0.01)

        p.apply(wireBatch([["op": "props", "id": 2, "set": ["defaultSurface": "true", "popover": "auto", "defaultSurfaceRadius": "16"]]]))
        p.apply(wireBatch([look(rows)]))
        node.isHidden = false
        window?.layoutIfNeeded()
        XCTAssertNotNil(node.materialView, "a default glass surface")
        XCTAssertEqual(scroll.frame, CGRect(x: 0, y: 0, width: 120, height: 120), "keeps the border box")
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["defaultSurface": "false"]], look(rows)]))
        XCTAssertNil(node.materialView)
        XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 8, width: 104, height: 104))

        // Uneven corners keep the padding edge's mask, at the padding box.
        p.apply(wireBatch([look(["border_radius_top_left": 28.0, "border_radius_top_right": 8.0, "border_width": 6.0])]))
        XCTAssertEqual(scroll.frame, CGRect(x: 6, y: 6, width: 108, height: 108))
        XCTAssertNotNil(scroll.layer.mask, "corners that differ need a path")
        XCTAssertEqual(scroll.layer.cornerRadius, 0)
    }

    /// A zoomed bordered scroller ends its range with the child's zoomed edge at the padding edge.
    func testAZoomedBorderedScrollerEndsAtItsPaddingEdge() throws {
        let (p, node, child, scroll) = scroller(["border_width": 8.0, "min_zoom": 1, "max_zoom": 4])
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["scrollZoom": "2"]]]))
        let w = try XCTUnwrap(window)
        w.layoutIfNeeded()
        XCTAssertEqual(scroll.zoomScale, 2)
        scroll.contentOffset = CGPoint(x: scroll.contentSize.width - scroll.bounds.width, y: 0)
        w.layoutIfNeeded()
        XCTAssertEqual(child.convert(child.bounds, to: w).maxX, 112, accuracy: 0.5, "the zoomed child's right edge at the padding edge")
        scroll.contentOffset = .zero
        w.layoutIfNeeded()
        XCTAssertEqual(child.convert(child.bounds, to: w).minX, 8, accuracy: 0.5, "and its left one at the start")
        _ = node
    }

    /// UIKit gives the scroll view the safe area its own frame lies in: a band less the border it lies under.
    func testABorderedScrollersSafeAreaLosesItsBorder() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "the screen's band reaches a scene's window") }
        let w = UIWindow(windowScene: scene), root = UIViewController()
        w.frame = scene.coordinateSpace.bounds; w.rootViewController = root
        w.makeKeyAndVisible()
        let band = w.safeAreaInsets.top
        try XCTSkipIf(band < 20, "the screen has a top band")
        for depth: CGFloat in [0, 3, 6, 10] {
            let (p, node, _, scroll) = scroller(["border_width": 6.0], frame: CGRect(x: 20, y: band - depth, width: 120, height: 120), in: w)
            p.viewport.contentInsetAdjustmentBehavior = .never
            w.layoutIfNeeded()
            XCTAssertEqual(node.convert(CGPoint.zero, to: w).y, band - depth, accuracy: 0.01, "the box is \(depth) points into the band")
            XCTAssertEqual(scroll.safeAreaInsets.top, max(0, depth - 6), accuracy: 0.01, "\(depth) points into the band")
            XCTAssertEqual(scroll.frame.minY, 6)
            p.viewport.removeFromSuperview()
        }
    }

    /// A drag that starts on the border pans the scroller, as one on its content does (touch runner).
    func testADragFromTheBorderPansTheScroller() throws {
        guard ProcessInfo.processInfo.environment["EXACT_TOUCH_PORT"] != nil else {
            throw missing("touch", "a real drag must start on a bordered scroller's border")
        }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let w = UIWindow(windowScene: scene), root = UIViewController()
        w.frame = scene.coordinateSpace.bounds; w.rootViewController = root
        w.makeKeyAndVisible()
        let (_, node, _, scroll) = scroller(["border_width": 8.0], frame: CGRect(x: 40, y: 200, width: 120, height: 120), in: w)
        w.layoutIfNeeded()
        let touch = try TouchRunner(self)
        touch.waitForWindow(w)
        let start = node.convert(CGPoint(x: 60, y: 116), to: w), end = node.convert(CGPoint(x: 60, y: 16), to: w)
        XCTAssertTrue(w.hitTest(start, with: nil) === scroll, "4 points into the bottom border is the scroll view's")
        var request = try TouchRunner.aim(start, in: w)
        let to = try TouchRunner.aim(end, in: w)
        request.merge(["op": "drag", "to": to["point"]!, "screenTo": to["screen"]!, "press": 0.0, "hold": 0.1, "velocity": 250]) { _, new in new }
        XCTAssertEqual(try touch.ask(request)["done"] as? Bool, true)
        waitFor("the drag from the border scrolled", cap: 5) { scroll.contentOffset.y > 50 && !scroll.isTracking && !scroll.isDecelerating }
        XCTAssertGreaterThan(scroll.contentOffset.y, 50, "the scroll view tracked the finger from the border")
    }

    /// D14's keyboard and reservation depths count from the box's border edge: against a scroll view at the padding
    /// box they lose the border, so its port ends at the keyboard's top and starts at the reservation's edge, as at the
    /// border box.
    func testD14DepthsLoseTheBorderAtThePaddingBox() throws {
        let (_, node, _, scroll) = scroller(["border_width": 8.0])
        let w = try XCTUnwrap(window)
        var rows = ScrollInsetsIOS.Rows()
        rows.adjustment = .never
        func port() -> CGRect { scroll.convert(scroll.bounds.inset(by: scroll.adjustedContentInset), to: node) }
        XCTAssertTrue(ScrollInsetsIOS.write(scroll, in: w, terms: ScrollTerms(keyboard: [0, 0, 30, 0], bandReaches: [false, false, false, false]), rows: rows))
        XCTAssertEqual(port().maxY, 90, accuracy: 0.1, "the port ends at the keyboard's top, 30 points above the box's bottom")
        XCTAssertTrue(ScrollInsetsIOS.write(scroll, in: w, terms: ScrollTerms(reserved: [40, nil, nil, nil], bandReaches: [false, false, false, false]), rows: rows))
        XCTAssertEqual(port().minY, 40, accuracy: 0.1, "and starts where a 40 point reservation from the box's top ends")
        XCTAssertTrue(ScrollInsetsIOS.write(scroll, in: w, terms: ScrollTerms(keyboard: [0, 0, 5, 0], bandReaches: [false, false, false, false]), rows: rows))
        XCTAssertEqual(scroll.adjustedContentInset.bottom, 0, accuracy: 0.1, "a keyboard over the border alone covers none of the port")
    }

    /// A scroller's bars lie on its scrollport and keep out of its rounded padding edge, as its content does: their
    /// holder clips with its own bounds and radius. A scroller without bars keeps its scroll view as its one clip.
    func testAScrollersBarKeepsOutOfItsRoundedCorners() throws {
        let (p, node, _, scroll) = scroller(["border_width": 8.0, "border_radius": 40.0, "overflow_x": "hidden"])
        XCTAssertNil(node.scrollportHolder)
        XCTAssertFalse(node.layer.masksToBounds, "no bars: the scroll view is the one clip")
        XCTAssertEqual(scroll.layer.cornerRadius, 32)
        p.apply(wireBatch([
            ["op": "create", "id": 4, "kind": "view", "style": ["background_color": [255, 0, 0, 255]]],
            ["op": "children", "id": 2, "ids": [3, 4]],
            ["op": "frame", "id": 4, "x": 8, "y": 8, "w": 104, "h": 40],
        ]))
        ScrollportBars.set([4], in: p)
        let bar = try XCTUnwrap(p.views[4])
        XCTAssertTrue(bar.superview === node.scrollportHolder)
        let at = try shot(node, bar)
        XCTAssertEqual(at(9, 9), [0, 0, 0, 0], "the bar keeps out of the rounded corner")
        XCTAssertEqual(at(60, 16), [255, 0, 0, 255], "and shows inside it")
        XCTAssertFalse(node.layer.masksToBounds, "the node still clips nothing")
        XCTAssertNil(node.layer.mask)
    }

    /// A scroller whose node draws its own content, a button's, keeps its scroll view at the border box, where its
    /// node's clip still applies: the padding box is only for a scroll view that holds all its node clips.
    func testAnOwnPaintScrollerKeepsTheBorderBox() throws {
        let p = Presenter(), w = UIWindow(frame: CGRect(x: 0, y: 0, width: 200, height: 200))
        window = w
        p.viewport.frame = w.bounds; w.addSubview(p.viewport); w.makeKeyAndVisible()
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "button", "style": ["overflow_x": "auto", "overflow_y": "auto", "border_width": 8.0, "border_radius": 24.0]],
            ["op": "children", "id": 1, "ids": [2]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0, "y": 0, "w": 200, "h": 200], ["op": "frame", "id": 2, "x": 0, "y": 0, "w": 120, "h": 120],
            ["op": "content", "id": 2, "w": 120, "h": 316],
        ]))
        let node = try XCTUnwrap(p.views[2]), scroll = try XCTUnwrap(node.scroll)
        XCTAssertEqual(scroll.portInset, .zero)
        XCTAssertEqual(scroll.frame, CGRect(x: 0, y: 0, width: 120, height: 120))
    }

    /// A frame alone that shrinks a heavily rounded scroller settles its port and its clip with the batch: a touch reads
    /// the new radius before anything displays.
    func testAFrameAloneSettlesThePortAndItsRadius() throws {
        let (p, node, child, scroll) = scroller(["border_width": 8.0, "border_radius": 100.0])
        let point = CGPoint(x: 18, y: 18)
        XCTAssertFalse(node.hitTest(point, with: nil) === child, "outside the 52 point inner radius")
        p.apply(wireBatch([["op": "frame", "id": 2, "x": 0, "y": 0, "w": 60, "h": 60]]))
        XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 8, width: 44, height: 44))
        XCTAssertEqual(scroll.layer.cornerRadius, 22, "the reduced padding edge's radius")
        XCTAssertTrue(node.hitTest(point, with: nil) === child, "inside the new 22 point inner radius as the frame lands")
    }

    /// A layout transition's mask stays over the box as a border change moves the scroll view's padding origin.
    func testALayoutTransitionsMaskFollowsAMovedPaddingOrigin() throws {
        let (p, node, _, scroll) = scroller(["border_width": 8.0, "border_radius": 24.0])
        node.layoutResize = CGSize(width: 0, height: 20); node.applyTransform(); node.applySurface()
        let mask = try XCTUnwrap(scroll.layer.mask)
        let moved: [String: Any] = ["border_width": 8.0, "border_width_top": 16.0, "border_radius": 24.0]
        p.apply(wireBatch([look(moved)] + laid(moved)))
        XCTAssertEqual(scroll.frame.minY, 16)
        XCTAssertTrue(scroll.layer.mask === mask)
        XCTAssertEqual(mask.frame.origin, CGPoint(x: scroll.bounds.minX - scroll.frame.minX, y: scroll.bounds.minY - scroll.frame.minY),
                       "the mask is over the box")
        node.layoutResize = .zero; node.applyTransform(); node.applySurface()
    }

    /// A windowed list keeps its scroll view at the border box while it has a snapshot, and goes to the padding box once
    /// the snapshot is withdrawn, with its clip, in the same batch each way.
    func testASnapshotMovesTheScrollViewBothWays() throws {
        let (p, node, _, scroll) = scroller(["border_width": 8.0, "border_radius": 24.0])
        XCTAssertEqual(scroll.frame.minX, 8)
        p.apply(wireBatch([["op": "collections", "items": [["view": 2, "revision": 1, "scrollSequence": 0, "count": 20,
            "totalExtent": 300, "rows": [["view": 3, "root": 3, "epoch": 1]], "correction": NSNull()]]]]))
        XCTAssertTrue(p.collections.owns(2))
        XCTAssertEqual(scroll.frame, CGRect(x: 0, y: 0, width: 120, height: 120), "a snapshot: the border box")
        XCTAssertNotNil(scroll.layer.mask, "with the padding edge's mask")
        XCTAssertEqual(scroll.portInset, .zero)
        p.apply(wireBatch([["op": "collections", "items": [Any]()]]))
        XCTAssertFalse(p.collections.owns(2))
        XCTAssertEqual(scroll.frame, CGRect(x: 8, y: 8, width: 104, height: 104), "withdrawn: the padding box")
        XCTAssertNil(scroll.layer.mask)
        XCTAssertEqual(scroll.layer.cornerRadius, 16)
        XCTAssertEqual(scroll.paddingInset, .zero, "and no indicator floor")
        XCTAssertEqual(node.scrollFrame, scroll.frame)
    }

    /// Removing a border at the end of the range keeps the range valid between the frame's and the content's writes:
    /// no scroll event reports UIKit clamping the offset on the way.
    func testRemovingABorderAtTheEndReportsNoClamp() throws {
        let (p, _, _, scroll) = scroller(["border_width": 8.0])
        scroll.contentOffset.y = 196
        window?.layoutIfNeeded()
        var reported: [Double] = []
        p.onScrolled = { id, _, y in if id == 2 { reported.append(y) } }
        defer { p.onScrolled = nil }
        p.apply(wireBatch([look([:])]))
        XCTAssertEqual(scroll.contentOffset.y, 196, accuracy: 0.1)
        XCTAssertFalse(reported.contains { $0 < 195.9 }, "reported \(reported)")
    }

    /// A border change while the refresh control holds its room keeps the room and the content where they are.
    func testABorderChangeDuringARefreshKeepsItsRoom() throws {
        let (p, node, child, scroll) = scroller(["border_width": 8.0])
        let w = try XCTUnwrap(window)
        node.handlers.insert("refresh"); node.updateRefresh()
        let control = try XCTUnwrap(scroll.refreshControl)
        control.beginRefreshing()
        w.layoutIfNeeded()
        let room = scroll.adjustedContentInset.top, place = child.convert(child.bounds, to: w).minY
        XCTAssertGreaterThan(room, 0)
        p.apply(wireBatch([look([:])] + laid([:])))
        w.layoutIfNeeded()
        XCTAssertTrue(control.isRefreshing)
        XCTAssertEqual(scroll.adjustedContentInset.top, room, accuracy: 0.5, "the room is kept")
        XCTAssertEqual(child.convert(child.bounds, to: w).minY, place, accuracy: 0.5, "the child stays where it showed")
        control.endRefreshing()
    }

    /// A fling goes on through a border change that keeps the range, the content keeping its place on screen across
    /// it and no scroll event reporting a clamp (touch runner).
    func testAFlingGoesOnThroughABorderChange() throws {
        guard ProcessInfo.processInfo.environment["EXACT_TOUCH_PORT"] != nil else {
            throw missing("touch", "a real fling must run while the border changes")
        }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let w = UIWindow(windowScene: scene), root = UIViewController()
        w.frame = scene.coordinateSpace.bounds; w.rootViewController = root
        w.makeKeyAndVisible()
        let (p, node, child, scroll) = scroller(["border_width": 8.0], frame: CGRect(x: 40, y: 200, width: 120, height: 120), in: w)
        // 900 points of content, a range of 796; without its border the child is 16 points taller, and the range the same
        p.apply(wireBatch([["op": "frame", "id": 3, "x": 8, "y": 8, "w": 104, "h": 900], ["op": "content", "id": 2, "w": 120, "h": 916]]))
        w.layoutIfNeeded()
        let touch = try TouchRunner(self)
        touch.waitForWindow(w)
        var request = try TouchRunner.aim(node.convert(CGPoint(x: 60, y: 110), to: w), in: w)
        let to = try TouchRunner.aim(node.convert(CGPoint(x: 60, y: 40), to: w), in: w)
        request.merge(["op": "drag", "to": to["point"]!, "screenTo": to["screen"]!, "press": 0.0, "hold": 0.0, "velocity": 700]) { _, new in new }
        XCTAssertEqual(try touch.ask(request)["done"] as? Bool, true)
        waitFor("the fling decelerates", cap: 3) { scroll.isDecelerating }
        let before = child.convert(child.bounds, to: w).minY, offset = scroll.contentOffset.y
        XCTAssertLessThan(offset, 700, "mid-range")
        var reported: [Double] = []
        p.onScrolled = { id, _, y in if id == 2 { reported.append(y) } }
        defer { p.onScrolled = nil }
        p.apply(wireBatch([look(["border_width": 0.0]), ["op": "frame", "id": 3, "x": 0, "y": 0, "w": 120, "h": 916],
                           ["op": "content", "id": 2, "w": 120, "h": 916]]))
        XCTAssertEqual(child.convert(child.bounds, to: w).minY, before, accuracy: 0.5, "the content keeps its place across the change")
        // The top border gone, keeping the content's place moves scrollTop up by its 8 points, and by nothing else
        XCTAssertFalse(reported.contains { abs($0 - Double(offset - 8)) > 1 }, "no clamp is reported: \(reported) from \(offset)")
        XCTAssertTrue(scroll.isDecelerating, "and the fling goes on")
        waitFor("the fling ends", cap: 5) { !scroll.isDecelerating && !scroll.isDragging }
        XCTAssertGreaterThan(scroll.contentOffset.y, offset)
    }

    /// A scroller with D14's terms, its border box at (0, 60) and 300 by 240, 600 points of content, in a controller's
    /// view whose band is `band` on top.
    private func termsScroller(band: CGFloat = 0, border: Double) -> (Presenter, NodeView, NodeView, ScrollView, UIView) {
        let w = UIWindow(frame: CGRect(x: 0, y: 0, width: 300, height: 400)), host = UIViewController()
        w.rootViewController = host; w.makeKeyAndVisible(); window = w
        if band > 0 { host.view.ordinaryBand = UIEdgeInsets(top: band, left: 0, bottom: 0, right: 0) }
        let p = Presenter()
        host.view.addSubview(p.viewport); p.viewport.frame = host.view.bounds
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view", "style": ["overflow_y": "scroll", "border_width": border]],
            ["op": "create", "id": 2, "kind": "view", "style": ["background_color": [255, 0, 0, 255]]],
            ["op": "children", "id": 1, "ids": [2]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 60.0, "w": 300.0, "h": 240.0],
            ["op": "frame", "id": 2, "x": border, "y": border, "w": 300 - 2 * border, "h": 600.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 600 + 2 * border],
            terms(),
        ]))
        w.layoutIfNeeded()
        return (p, p.views[1]!, p.views[2]!, p.views[1]!.scroll!, host.view)
    }

    private func terms() -> [String: Any] {
        ["op": "scrollTerms", "id": 1, "scrollTerms": ["reach": [0.0, 0.0, 0.0, 0.0], "reserved": [NSNull(), NSNull(), NSNull(), NSNull()],
                                                       "keyboard": [0.0, 0.0, 0.0, 0.0], "bandReaches": [true, true, true, true],
                                                       "container": [true, true, true, true]]]
    }

    /// A scroller moving under an animated scroll loses its border in a batch whose frame and terms come before its
    /// style: the writers place its frame with the port it has, and the port moves with the frame once, so the content
    /// keeps its place on screen. Either order.
    func testAMovingScrollerKeepsItsContentAcrossABorderChange() throws {
        for styleFirst in [false, true] {
            let (p, _, child, scroll, view) = termsScroller(border: 8)
            scroll.contentOffset.y = 100
            view.layoutIfNeeded()
            let place = child.convert(child.bounds, to: view).minY
            scroll.setContentOffset(CGPoint(x: 0, y: 300), animated: true)
            let frame: [String: Any] = ["op": "frame", "id": 1, "x": 0.0, "y": 60.0, "w": 300.0, "h": 240.0]
            let style: [String: Any] = ["op": "style", "id": 1, "style": ["overflow_y": "scroll", "border_width": 0.0]]
            p.apply(wireBatch(styleFirst ? [style, frame, terms()] : [frame, terms(), style]))
            XCTAssertEqual(scroll.frame, CGRect(x: 0, y: 0, width: 300, height: 240), "style first: \(styleFirst)")
            XCTAssertEqual(scroll.contentOffset.y, 100, accuracy: 0.5, "the offset is where it was, style first: \(styleFirst)")
            XCTAssertEqual(child.convert(child.bounds, to: view).minY, place, accuracy: 0.5, "and the child, style first: \(styleFirst)")
            scroll.setContentOffset(scroll.contentOffset, animated: false)
            p.reset()
        }
    }

    /// D14's writer under a 10 point band over a 6 point border: the scroll view's band is the 4 points past the border,
    /// so the child starts at the band's edge, the port is 104 tall, and the range still ends with the child's bottom at
    /// the padding edge.
    func testD14UnderABandTakesWhatTheBorderLeaves() throws {
        let (_, node, child, scroll, view) = termsScroller(band: 70, border: 6)
        XCTAssertEqual(scroll.frame, CGRect(x: 6, y: 6, width: 288, height: 228))
        XCTAssertEqual(scroll.adjustedContentInset.top, 4, accuracy: 0.01, "the band past the border")
        XCTAssertEqual(node.scrollMetricsValues()[1], 0, accuracy: 0.01)
        XCTAssertEqual(node.scrollMetricsValues()[5], 224, accuracy: 0.01, "clientHeight")
        XCTAssertEqual(child.convert(child.bounds, to: view).minY, 70, accuracy: 0.01, "the child at the band's edge")
        let end = scroll.contentSize.height + scroll.adjustedContentInset.bottom - scroll.bounds.height
        scroll.contentOffset.y = end
        view.layoutIfNeeded()
        XCTAssertEqual(node.scrollMetricsValues()[1], 376, accuracy: 0.01, "scrollTop at the end")
        XCTAssertEqual(child.convert(child.bounds, to: view).maxY, 60 + 240 - 6, accuracy: 0.01, "the child's bottom at the padding edge")
    }
}
#endif
