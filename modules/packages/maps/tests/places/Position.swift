import XCTest

final class Observe: XCTestCase {
  func testPosition() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let dot = app.descendants(matching: .any).matching(
      NSPredicate(format: "label ==[c] 'My location'")
    ).firstMatch
    XCTAssertTrue(dot.waitForExistence(timeout: 15))
    let start = dot.frame.midX
    func waitForX(_ expected: CGFloat) {
      let moved = NSPredicate { _, _ in abs(dot.frame.midX - expected) < 4 }
      expectation(for: moved, evaluatedWith: dot)
      waitForExpectations(timeout: 10)
    }
    app.buttons["Move east"].tap()
    waitForX(start + 512 * 4096 * 0.02 / 360)
    app.buttons["Recenter"].tap()
    waitForX(start)
  }
}
