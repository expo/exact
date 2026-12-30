import XCTest

final class Observe: XCTestCase {
  @MainActor func testUnfolded() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launchArguments = ["--url", "exact3:///"]
    app.launch()
    defer { app.terminate() }
    let toggle = app.buttons.matching(NSPredicate(format: "label ENDSWITH[c] 'fold'")).firstMatch
    let list = app.scrollViews.firstMatch
    XCTAssertTrue(list.waitForExistence(timeout: 15), app.debugDescription)
    // Each drag moves the list by less than two rows and leaves no speed.
    for _ in 0..<20 where !toggle.exists || toggle.frame.minY > list.frame.minY + 150 {
      let from = list.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.7))
      from.press(
        forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: 0, dy: -100)),
        withVelocity: 200, thenHoldForDuration: 0.3)
    }
    let place = toggle.frame.minY
    for label in ["Fold", "Unfold"] {
      toggle.tap()
      XCTAssertTrue(app.buttons[label].waitForExistence(timeout: 5), "row 12 left the view")
      XCTAssertEqual(app.buttons[label].frame.minY, place, accuracy: 1, label)
    }
  }
}
