#if os(iOS)
import CoreGraphics
import Metal
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactSurfaces

private var preDisplayedHandedTextures: [MTLTexture] = []

final class ShadowParagraphResizeIOSTests: XCTestCase {
    override class func setUp() { super.setUp(); ExactSurfaces.install() }
    override func setUp() { preDisplayedHandedTextures = [] }

    /// A backing-store layer (`NodeLayer` drawing a paragraph or a UIKit view
    /// under a composite canvas) that Core Animation displayed before `Shadow`
    /// captures it has `needsDisplay() == false` and keeps its backing-store
    /// identity across redraws and resizes. Sharing that backing store directly
    /// with `CARenderer` leaves captures stale and lets `CATransaction.flush()`
    /// purge the live buffer after a resize. `Shadow` snapshots backing-store
    /// layers into immutable `CGImage`s cached by `NodeLayer.displayGeneration`.
    func testPreDisplayedResizedAndRedrawnBackingStoresKeepInkInShadowCapture() throws {
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "Core Animation displays a layer only in a scene's window")
        }
        let shadow = try XCTUnwrap(Shadow.shared, "no Metal capture here")
        let s = ExactApp.shared.makeSession(label: "shadow-backing-store-snapshot")
        let m = GpuModule(
            create: { _, _, _, _, _ in 7 },
            bind: { _, _, _ in 0 },
            render: { _, _, _, _, _ in 0 },
            dirty: { _ in 0 },
            destroy: { _ in },
            texture: { _, _, _, _, _ in 0 },
            textureMetal: { _, _, _, ptr in
                if let ptr { preDisplayedHandedTextures.append(Unmanaged<MTLTexture>.fromOpaque(ptr).takeUnretainedValue()) }
                return 0
            },
            sync: { 0 },
            childrenMode: { _ in 1 },
            readback: { _, _, _, _, _, _, _ in 0 },
            child: { _, _, _, _, _, _, _, _, _, _, _, _ in 0 },
            childrenCount: { _, _ in 0 },
            placement: { _, _, _, _ in 0 },
            shader: nil, validateShader: nil, clearShaders: nil, errorLen: { 0 }, errorPtr: { nil },
            wantsInput: nil, input: nil, messages: nil, published: nil, agent: nil, outPtr: nil
        )
        let host = s.surfaceHost
        host.modules[""] = m; host.attempted = [""]
        m.canvases.add(host)
        let p = s.presenter
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 440, height: 520)
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        defer { s.destroy() }

        let scale = window.screen.scale

        func readTexture(_ tex: MTLTexture) throws -> [UInt8] {
            let w = tex.width, h = tex.height, len = w * h * 4
            let buf = try XCTUnwrap(shadow.device.makeBuffer(length: len, options: .storageModeShared))
            let cb = try XCTUnwrap(shadow.queue.makeCommandBuffer())
            let blit = try XCTUnwrap(cb.makeBlitCommandEncoder())
            blit.copy(from: tex, sourceSlice: 0, sourceLevel: 0, sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
                      sourceSize: MTLSize(width: w, height: h, depth: 1),
                      to: buf, destinationOffset: 0, destinationBytesPerRow: w * 4, destinationBytesPerImage: len)
            blit.endEncoding()
            cb.commit()
            cb.waitUntilCompleted()
            return Array(UnsafeBufferPointer(start: buf.contents().assumingMemoryBound(to: UInt8.self), count: len))
        }

        func inkCount(bytes: [UInt8], width: Int, height: Int, rect: CGRect) -> Int {
            let x0 = max(0, Int((rect.minX * scale).rounded(.down)))
            let y0 = max(0, Int((rect.minY * scale).rounded(.down)))
            let x1 = min(width, Int((rect.maxX * scale).rounded(.up)))
            let y1 = min(height, Int((rect.maxY * scale).rounded(.up)))
            var count = 0
            for y in y0..<y1 {
                for x in x0..<x1 {
                    if bytes[(y * width + x) * 4 + 3] > 20 { count += 1 }
                }
            }
            return count
        }

        let textStyle: [String: Any] = [
            "font_size": 17.0,
            "line_height": "26px",
            "text_color": [23.0, 23.0, 23.0, 255.0],
        ]
        let runStyle: [String: Any] = [
            "font_size": 17.0,
            "text_color": [23.0, 23.0, 23.0, 255.0],
        ]
        let boldStyle: [String: Any] = [
            "font_size": 17.0,
            "font_weight": 700.0,
            "text_color": [23.0, 23.0, 23.0, 255.0],
        ]

        // 1. Mount a composite canvas containing:
        //    - id 3: inline-run paragraph that will grow vertically (26 -> 52)
        //    - id 4: plain paragraph that will grow across several heights (26 -> 52 -> 78 -> 104)
        //    - id 5: plain paragraph that will redraw at the same size (LEFT -> RIGHT)
        //    - label: a non-NodeLayer UILabel that will redraw at the same size (LEFT -> RIGHT)
        s.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "canvas"],
            ["op": "create", "id": 2, "kind": "view"],
            ["op": "create", "id": 3, "kind": "text", "style": textStyle],
            ["op": "create", "id": 4, "kind": "text", "props": ["text": "Initial plain line"], "style": textStyle],
            ["op": "create", "id": 5, "kind": "text", "props": ["text": "LEFT"], "style": textStyle],
            ["op": "children", "id": 1, "ids": [2]],
            ["op": "children", "id": 2, "ids": [3, 4, 5]],
            ["op": "roots", "ids": [1]],
            ["op": "surface", "id": 1, "name": "glass", "values": []],
            ["op": "paragraph", "id": 3, "runs": [
                ["id": 30, "parent": 3, "paint": true, "props": ["text": "Initial inline line"], "style": runStyle],
            ]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 440.0, "h": 520.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 440.0, "h": 520.0],
            ["op": "frame", "id": 3, "x": 16.0, "y": 20.0, "w": 386.0, "h": 26.0],
            ["op": "frame", "id": 4, "x": 16.0, "y": 100.0, "w": 386.0, "h": 26.0],
            ["op": "frame", "id": 5, "x": 16.0, "y": 240.0, "w": 386.0, "h": 26.0],
        ]))

        let canvas = try XCTUnwrap(p.views[1])
        let overlay = try XCTUnwrap(canvas.overlay)
        let container = try XCTUnwrap(p.views[2])
        let inlineNode = try XCTUnwrap(p.views[3])
        let plainNode = try XCTUnwrap(p.views[4])
        let sameSizeNode = try XCTUnwrap(p.views[5])

        let label = UILabel(frame: CGRect(x: 16, y: 300, width: 386, height: 26))
        label.font = .systemFont(ofSize: 17, weight: .bold)
        label.textColor = .black
        label.textAlignment = .left
        label.text = "LEFT"
        container.addSubview(label)

        window.layoutIfNeeded()
        waitForMainQueue()
        XCTAssertEqual(overlay.alpha, 0, "composite canvas captured initial frame")

        // Warm both the handed-over (`renderTexture`) and readback (`Shadow.render`) passes.
        let initW = Int((overlay.bounds.width * scale).rounded()), initH = Int((overlay.bounds.height * scale).rounded())
        let initHandedTex = try XCTUnwrap(shadow.renderTexture(overlay, scale: scale))
        let initReadback = try XCTUnwrap(Bitmap.blank(width: initW, height: initH))
        XCTAssertTrue(shadow.render(overlay, scale: scale, into: initReadback))

        // Verify backing-store isolation: live NodeLayer uses a backing store,
        // while the shadow layer holds an immutable CGImage snapshot.
        XCTAssertTrue(Shadow.borrowsBackingStore(inlineNode.layer.contents))
        let initialSnapshot = try XCTUnwrap(shadow.handedMirrorContents(for: inlineNode.layer))
        XCTAssertEqual(CFGetTypeID(initialSnapshot as CFTypeRef), CGImage.typeID, "shadow must not share the live backing store")
        XCTAssertTrue((initialSnapshot as AnyObject) !== (inlineNode.layer.contents as AnyObject))

        // An unchanged follow-up capture reuses the cached CGImage snapshot without re-snapshotting.
        _ = try XCTUnwrap(shadow.renderTexture(overlay, scale: scale))
        let cachedSnapshot = try XCTUnwrap(shadow.handedMirrorContents(for: inlineNode.layer))
        XCTAssertTrue((cachedSnapshot as AnyObject) === (initialSnapshot as AnyObject), "unchanged NodeLayer should reuse its cached snapshot")

        let initHandedBytes = try readTexture(initHandedTex)
        XCTAssertGreaterThan(inkCount(bytes: initHandedBytes, width: initW, height: initH, rect: CGRect(x: 16, y: 20, width: 386, height: 26)), 100)
        XCTAssertGreaterThan(inkCount(bytes: initHandedBytes, width: initW, height: initH, rect: CGRect(x: 16, y: 100, width: 386, height: 26)), 100)
        XCTAssertGreaterThan(inkCount(bytes: initHandedBytes, width: initW, height: initH, rect: CGRect(x: 16, y: 240, width: 100, height: 26)), 50)
        XCTAssertEqual(inkCount(bytes: initHandedBytes, width: initW, height: initH, rect: CGRect(x: 280, y: 240, width: 120, height: 26)), 0)
        XCTAssertGreaterThan(inkCount(bytes: initHandedBytes, width: initW, height: initH, rect: CGRect(x: 16, y: 300, width: 100, height: 26)), 50)
        XCTAssertEqual(inkCount(bytes: initHandedBytes, width: initW, height: initH, rect: CGRect(x: 280, y: 300, width: 120, height: 26)), 0)

        // 2. Apply resize + text updates and let Core Animation display the layers
        //    BEFORE `Shadow` captures (so `layer.needsDisplay()` is already `false`).
        s.apply(wireBatch([
            ["op": "paragraph", "id": 3, "runs": [
                ["id": 31, "parent": 3, "paint": true, "props": ["text": "Updated streaming paragraph that wraps cleanly onto line two with "], "style": runStyle],
                ["id": 32, "parent": 3, "paint": true, "props": ["text": "bold"], "style": boldStyle],
                ["id": 33, "parent": 3, "paint": true, "props": ["text": "."], "style": runStyle],
            ]],
            ["op": "props", "id": 4, "set": ["text": "Updated plain paragraph that wraps across two full lines."]],
            ["op": "style", "id": 5, "style": [
                "font_size": 17.0,
                "line_height": "26px",
                "text_align": "right",
                "text_color": [23.0, 23.0, 23.0, 255.0],
            ]],
            ["op": "props", "id": 5, "set": ["text": "RIGHT"]],
            ["op": "frame", "id": 3, "x": 16.0, "y": 20.0, "w": 386.0, "h": 52.0],
            ["op": "frame", "id": 4, "x": 16.0, "y": 100.0, "w": 386.0, "h": 52.0],
        ]))
        label.textAlignment = .right
        label.text = "RIGHT"
        label.setNeedsDisplay()

        inlineNode.layer.displayIfNeeded()
        plainNode.layer.displayIfNeeded()
        sameSizeNode.layer.displayIfNeeded()
        label.layer.displayIfNeeded()
        CATransaction.flush()
        XCTAssertFalse(inlineNode.layer.needsDisplay())
        XCTAssertFalse(plainNode.layer.needsDisplay())
        XCTAssertFalse(sameSizeNode.layer.needsDisplay())
        XCTAssertFalse(label.layer.needsDisplay())

        waitForMainQueue()

        // The redrawn NodeLayer must produce a fresh CGImage snapshot.
        let updatedSnapshot = try XCTUnwrap(shadow.handedMirrorContents(for: inlineNode.layer))
        XCTAssertEqual(CFGetTypeID(updatedSnapshot as CFTypeRef), CGImage.typeID)
        XCTAssertTrue((updatedSnapshot as AnyObject) !== (initialSnapshot as AnyObject), "redrawn NodeLayer must refresh its cached snapshot")

        let handedTex = try XCTUnwrap(preDisplayedHandedTextures.last)
        let handedBytes = try readTexture(handedTex)
        let readbackBmp = try XCTUnwrap(Bitmap.blank(width: initW, height: initH))
        XCTAssertTrue(shadow.render(overlay, scale: scale, into: readbackBmp))
        let readbackBytes = Array(UnsafeBufferPointer(start: try XCTUnwrap(readbackBmp.bytes).assumingMemoryBound(to: UInt8.self), count: initW * initH * 4))

        let cpuBmp = try XCTUnwrap(Bitmap.blank(width: initW, height: initH))
        Capture.draw(overlay, scale: scale, into: cpuBmp)
        let cpuBytes = Array(UnsafeBufferPointer(start: try XCTUnwrap(cpuBmp.bytes).assumingMemoryBound(to: UInt8.self), count: initW * initH * 4))

        let inlineLine1 = CGRect(x: 16, y: 20, width: 386, height: 26)
        let inlineLine2 = CGRect(x: 16, y: 46, width: 386, height: 26)
        let plainLine1 = CGRect(x: 16, y: 100, width: 386, height: 26)
        let plainLine2 = CGRect(x: 16, y: 126, width: 386, height: 26)
        let sameLeft = CGRect(x: 16, y: 240, width: 100, height: 26)
        let sameRight = CGRect(x: 280, y: 240, width: 120, height: 26)
        let labelLeft = CGRect(x: 16, y: 300, width: 100, height: 26)
        let labelRight = CGRect(x: 280, y: 300, width: 120, height: 26)

        // Compare line 1 and line 2 ink counts against CPU capture to verify
        // both completeness and upright orientation (line 1 is full-width, line 2 shorter).
        let cpuInlineL1 = inkCount(bytes: cpuBytes, width: initW, height: initH, rect: inlineLine1)
        let cpuInlineL2 = inkCount(bytes: cpuBytes, width: initW, height: initH, rect: inlineLine2)
        let handedInlineL1 = inkCount(bytes: handedBytes, width: initW, height: initH, rect: inlineLine1)
        let handedInlineL2 = inkCount(bytes: handedBytes, width: initW, height: initH, rect: inlineLine2)
        let readbackInlineL1 = inkCount(bytes: readbackBytes, width: initW, height: initH, rect: inlineLine1)
        let readbackInlineL2 = inkCount(bytes: readbackBytes, width: initW, height: initH, rect: inlineLine2)
        XCTAssertGreaterThan(cpuInlineL1, cpuInlineL2, "line 1 is wider than line 2 so upright orientation is distinguishable")
        XCTAssertGreaterThan(handedInlineL1, handedInlineL2, "renderTexture must paint resized paragraph upright")
        XCTAssertGreaterThan(handedInlineL2, 80, "renderTexture lost line 2 of resized inline paragraph (handed=\(handedInlineL2), cpu=\(cpuInlineL2))")
        XCTAssertGreaterThan(readbackInlineL1, readbackInlineL2, "Shadow.render must paint resized paragraph upright")
        XCTAssertGreaterThan(readbackInlineL2, 80, "Shadow.render lost line 2 of resized inline paragraph (readback=\(readbackInlineL2), cpu=\(cpuInlineL2))")

        let cpuPlainL2 = inkCount(bytes: cpuBytes, width: initW, height: initH, rect: plainLine2)
        let handedPlainL1 = inkCount(bytes: handedBytes, width: initW, height: initH, rect: plainLine1)
        let handedPlainL2 = inkCount(bytes: handedBytes, width: initW, height: initH, rect: plainLine2)
        let readbackPlainL2 = inkCount(bytes: readbackBytes, width: initW, height: initH, rect: plainLine2)
        XCTAssertGreaterThan(handedPlainL1, 100)
        XCTAssertGreaterThan(handedPlainL2, 80, "renderTexture lost line 2 of resized plain paragraph (handed=\(handedPlainL2), cpu=\(cpuPlainL2))")
        XCTAssertGreaterThan(readbackPlainL2, 80, "Shadow.render lost line 2 of resized plain paragraph (readback=\(readbackPlainL2), cpu=\(cpuPlainL2))")

        // Pre-displayed same-size redraws must drop old ink on the left and show new ink on the right.
        XCTAssertEqual(inkCount(bytes: handedBytes, width: initW, height: initH, rect: sameLeft), 0, "renderTexture kept stale NodeLayer pixels on left")
        XCTAssertGreaterThan(inkCount(bytes: handedBytes, width: initW, height: initH, rect: sameRight), 50, "renderTexture missed pre-displayed NodeLayer redraw on right")
        XCTAssertEqual(inkCount(bytes: readbackBytes, width: initW, height: initH, rect: sameLeft), 0, "Shadow.render kept stale NodeLayer pixels on left")
        XCTAssertGreaterThan(inkCount(bytes: readbackBytes, width: initW, height: initH, rect: sameRight), 50, "Shadow.render missed pre-displayed NodeLayer redraw on right")

        XCTAssertEqual(inkCount(bytes: handedBytes, width: initW, height: initH, rect: labelLeft), 0, "renderTexture kept stale UILabel pixels on left")
        XCTAssertGreaterThan(inkCount(bytes: handedBytes, width: initW, height: initH, rect: labelRight), 50, "renderTexture missed pre-displayed UILabel redraw on right")

        // 3. Grow id 4 across several streaming heights, flushing before each
        //    capture, and verify both GPU captures and subsequent idle frames keep ink.
        let stages: [(Double, String)] = [
            (78.0, "Updated plain paragraph that keeps growing across three visible lines during streaming output."),
            (104.0, "Updated plain paragraph that keeps growing across four visible lines during streaming output so Core Animation reallocates its backing store repeatedly."),
            (104.0, "Updated plain paragraph that keeps growing across four visible lines during streaming output so Core Animation reallocates its backing store repeatedly!"),
        ]
        for (i, (h, text)) in stages.enumerated() {
            s.apply(wireBatch([
                ["op": "props", "id": 4, "set": ["text": text]],
                ["op": "frame", "id": 4, "x": 16.0, "y": 100.0, "w": 386.0, "h": h],
            ]))
            plainNode.layer.displayIfNeeded()
            CATransaction.flush()
            waitForMainQueue()
            let tex = try XCTUnwrap(preDisplayedHandedTextures.last)
            let bytes = try readTexture(tex)
            let ink = inkCount(bytes: bytes, width: initW, height: initH, rect: CGRect(x: 16, y: 100, width: 386, height: h))
            XCTAssertGreaterThan(ink, 400, "renderTexture lost streaming ink at stage \(i) h=\(h) (ink=\(ink))")
        }

        // Follow-up idle captures with flushes must keep the resized paragraph's ink intact.
        for step in 1...3 {
            let tex = try XCTUnwrap(shadow.renderTexture(overlay, scale: scale))
            let bytes = try readTexture(tex)
            let ink = inkCount(bytes: bytes, width: initW, height: initH, rect: CGRect(x: 16, y: 100, width: 386, height: 104))
            XCTAssertGreaterThan(ink, 400, "renderTexture lost ink on idle capture \(step) (ink=\(ink))")
        }
    }
}
#endif
