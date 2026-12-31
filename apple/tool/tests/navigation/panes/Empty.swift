import XCTest

final class Observe: XCTestCase {
  @MainActor func testPanes() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.panes")
    XCUIDevice.shared.orientation = .landscapeLeft
    app.launch()
    defer { app.terminate() }
    let bar = app.navigationBars["All Decks"]
    let mark = bar.images["All Decks"]
    let sidebar = app.buttons.matching(NSPredicate(format: "label ENDSWITH 'Sidebar'")).firstMatch
    let open = app.links["open"]
    func checkBar() {
      XCTAssertTrue(mark.waitForExistence(timeout: 5))
      XCTAssertEqual(mark.frame.width, 96, accuracy: 1)
      XCTAssertEqual(mark.frame.height, 24, accuracy: 1)
      XCTAssertTrue(bar.buttons["Settings"].isHittable)
      XCTAssertTrue(bar.buttons["Add"].isHittable)
      XCTAssertFalse(bar.buttons["Back"].exists)
      XCTAssertTrue(sidebar.isHittable)
    }
    XCTAssertTrue(open.waitForExistence(timeout: 10))
    checkBar()
    let center = mark.frame.midX
    sidebar.tap()
    checkBar()
    XCTAssertFalse(open.exists && open.isHittable)
    XCTAssertEqual(mark.frame.midX, app.frame.midX, accuracy: 1)
    sidebar.tap()
    checkBar()
    XCTAssertTrue(open.isHittable)
    XCTAssertEqual(mark.frame.midX, center, accuracy: 1)
    app.buttons["Toggle title"].tap()
    XCTAssertFalse(bar.exists || app.buttons["Add"].exists)
    app.buttons["Toggle title"].tap()
    checkBar()
    bar.buttons["Add"].tap()
    XCTAssertEqual(app.staticTexts["cards"].label, "Cards 1")
    open.tap()
    let deck = app.navigationBars["Deck"]
    XCTAssertTrue(deck.waitForExistence(timeout: 5))
    deck.buttons["Back"].tap()
    checkBar()
  }
}
