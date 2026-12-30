import XCTest

@MainActor final class Observe: XCTestCase {
  func testReadingForm() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let expression = app.textViews.firstMatch
    let meaning = app.textFields["Meaning"]
    func waitForLayout(tallerThan height: CGFloat) {
      let fitted = NSPredicate { _, _ in
        MainActor.assumeIsolated {
          guard expression.exists, meaning.exists else { return false }
          let frame = expression.frame
          return frame.height > height && meaning.frame.minY >= frame.maxY
        }
      }
      wait(for: [expectation(for: fitted, evaluatedWith: app)], timeout: 10)
    }
    waitForLayout(tallerThan: 0)
    let height = expression.frame.height
    expression.tap()
    let next = app.keyboards.buttons["Next:"]
    XCTAssertTrue(next.waitForExistence(timeout: 5), app.debugDescription)
    expression.typeText(String(repeating: "12345", count: 8))
    waitForLayout(tallerThan: height)
    next.tap()
    app.typeText("42")
    XCTAssertEqual(meaning.value as? String, "42")
  }
}
