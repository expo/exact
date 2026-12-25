import XCTest

final class Observe: XCTestCase {
  func testTitleSegments() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }

    let bar = app.navigationBars.firstMatch
    let deck = bar.buttons["Deck"]
    let cards = bar.buttons["Cards"]
    let page = app.staticTexts["Card page"]
    func expect(_ text: String) {
      XCTAssertTrue(app.staticTexts[text].waitForExistence(timeout: 10), text)
    }
    func expectCards(_ step: String) {
      let shown = NSPredicate { _, _ in
        cards.exists && cards.isHittable && cards.isSelected && !deck.isSelected
      }
      wait(for: [expectation(for: shown, evaluatedWith: app)], timeout: 10)
      XCTAssertEqual(app.segmentedControls.count, 1, step)
    }

    expect("Deck panel, 0 edits")
    XCTAssertTrue(deck.isSelected)
    XCTAssertEqual(bar.segmentedControls["Kanji"].buttons.count, 2)
    cards.tap()
    expect("Cards panel, 0 edits")
    expectCards("after a tap")

    // The app keeps its selection when it declines a tap.
    app.buttons["Freeze"].tap()
    deck.tap()
    expectCards("after a declined tap")

    app.buttons["Open card"].tap()
    XCTAssertTrue(page.waitForExistence(timeout: 10))
    XCTAssertTrue(bar.buttons["Kanji"].exists, "Back names the deck")
    let edge = app.coordinate(withNormalizedOffset: CGVector(dx: 0.005, dy: 0.5))
    let short = app.coordinate(withNormalizedOffset: CGVector(dx: 0.13, dy: 0.5))
    edge.press(forDuration: 0.05, thenDragTo: short, withVelocity: .slow, thenHoldForDuration: 0.3)
    XCTAssertTrue(page.waitForExistence(timeout: 10))
    XCTAssertTrue(bar.buttons["Kanji"].isHittable, "Back stays after a cancelled swipe")
    let far = app.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.5))
    edge.press(forDuration: 0.05, thenDragTo: far)
    expectCards("after a swipe")
    XCTAssertFalse(page.exists)

    bar.buttons["More"].tap()
    app.buttons["Edit"].tap()
    expect("Cards panel, 1 edits")
    expectCards("after the menu")
  }
}
