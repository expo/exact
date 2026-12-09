#if os(macOS)
import AppKit
import XCTest
@testable import ExactKit

/// A list row a data update renews for another item (LLP 1078, RenewMac.swift)
/// is a new view to what the Mac kept for the old item, as a destroyed and
/// rebuilt row would be: work queued for the old item does nothing, and the
/// focus is not given back to it.
final class RenewedRowMacTests: XCTestCase {
    private var window: NSWindow!
    private weak var presenter: Presenter?
    override func setUp() { super.setUp(); keyboardNavigation(true) }
    override func tearDown() { presenter?.dialogs.reset(); window?.close(); window = nil }

    /// A pressable row (2) beside dialog 3, which holds a field (4) and a
    /// button (5) that closes it.
    private func fixture() -> Presenter {
        _ = NSApplication.shared
        let p = Presenter()
        presenter = p
        p.dialogs.painted = true
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 500, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = p.viewport
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "view", "handlers": ["press"], "props": ["tabindex": "0"]],
            ["op": "create", "id": 3, "kind": "view", "props": ["semanticTag": "dialog", "id": "form"]],
            ["op": "create", "id": 4, "kind": "input", "props": ["value": "draft", "autofocus": "true"]],
            ["op": "create", "id": 5, "kind": "button", "props": ["commandfor": "form", "command": "close"]],
            ["op": "children", "id": 1, "ids": [2, 3]],
            ["op": "children", "id": 3, "ids": [4, 5]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0, "y": 0, "w": 500, "h": 400],
            ["op": "frame", "id": 2, "x": 10, "y": 300, "w": 200, "h": 40],
            ["op": "frame", "id": 3, "x": 0, "y": 0, "w": 240, "h": 150],
            ["op": "frame", "id": 4, "x": 10, "y": 10, "w": 200, "h": 30],
            ["op": "frame", "id": 5, "x": 10, "y": 80, "w": 80, "h": 30],
        ]))
        return p
    }
    /// Let every turn queued so far run (the main queue is FIFO).
    private func turn() {
        let turned = expectation(description: "the next turn")
        DispatchQueue.main.async { turned.fulfill() }
        wait(for: [turned], timeout: 5)
    }

    func testAnAssistivePressOfARowRenewedBeforeItRunsPressesNothing() throws {
        let p = fixture(), row = try XCTUnwrap(p.views[2])
        var pressed: [UInt32] = []
        p.onPress = { pressed.append($0) }
        XCTAssertTrue(row.accessibilityPerformPress())
        turn()
        XCTAssertEqual(pressed, [2])
        XCTAssertTrue(row.accessibilityPerformPress())
        p.renew(2)
        turn()
        XCTAssertEqual(pressed, [2], "the new item was not pressed")
    }

    func testADialogClosingGivesNoFocusToARowRenewedWhileItWasOpen() throws {
        let p = fixture(), row = try XCTUnwrap(p.views[2]), dialog = try XCTUnwrap(p.views[3])
        XCTAssertTrue(window.makeFirstResponder(row))
        p.dialogs.show(dialog)
        XCTAssertTrue(p.dialogs.active === dialog)
        XCTAssertFalse(window.firstResponder === row, "the dialog takes the focus")
        p.renew(2)
        p.dialogs.close(dialog)
        XCTAssertNil(p.dialogs.active)
        XCTAssertFalse(window.firstResponder === row, "the focus is not given to the new item")
    }
}
#endif
