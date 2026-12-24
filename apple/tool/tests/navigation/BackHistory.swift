import XCTest

final class Observe: XCTestCase {
  func testBackHistory() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }

    let library = app.staticTexts["Library visit 0 depth 1"]
    let open = app.buttons["Open deck"]
    XCTAssertTrue(library.waitForExistence(timeout: 5))
    let initial = open.frame.minY
    let start = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.62))
    let end = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.33))
    start.press(forDuration: 0.1, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.2)
    let scrolled = open.frame.minY
    XCTAssertLessThan(scrolled, initial - 100)
    open.tap()
    XCTAssertTrue(app.staticTexts["/deck/42 depth 2"].exists)
    app.buttons["Open card"].tap()
    XCTAssertTrue(app.staticTexts["Card depth 3"].exists)

    let edge = app.coordinate(withNormalizedOffset: CGVector(dx: 0.005, dy: 0.5))
    let short = edge.withOffset(CGVector(dx: 52, dy: 0))
    edge.press(forDuration: 0.05, thenDragTo: short, withVelocity: .slow, thenHoldForDuration: 0.3)
    XCTAssertTrue(app.staticTexts["Card depth 3"].exists)

    // Releasing over the first row selects Deck. Keep the press down through the second row.
    let back = app.navigationBars.buttons.firstMatch
    let point = back.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
    let second = point.withOffset(CGVector(dx: 45, dy: back.frame.height))
    point.press(forDuration: 0.9, thenDragTo: second, withVelocity: .slow, thenHoldForDuration: 0.2)
    XCTAssertTrue(library.waitForExistence(timeout: 5))
    XCTAssertEqual(open.frame.minY, scrolled, accuracy: 1)
    app.buttons["Other deck"].tap()
    XCTAssertTrue(app.staticTexts["/deck/73 depth 2"].exists)
    back.tap()
    XCTAssertTrue(library.waitForExistence(timeout: 5))
    XCTAssertFalse(back.exists)
  }
}
