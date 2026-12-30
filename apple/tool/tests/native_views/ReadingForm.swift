import XCTest

@MainActor final class Observe: XCTestCase {
  func testReadingForm() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let expression = app.textViews.firstMatch
    let meaning = app.textFields["Meaning"]
    XCTAssertTrue(expression.waitForExistence(timeout: 5), app.debugDescription)
    XCTAssertTrue(meaning.waitForExistence(timeout: 5), app.debugDescription)
    let height = expression.frame.height
    XCTAssertGreaterThan(height, 0)
    expression.tap()
    let next = app.keyboards.buttons["Next:"]
    XCTAssertTrue(next.waitForExistence(timeout: 5), app.debugDescription)
    expression.typeText(String(repeating: "12345", count: 8))
    XCTAssertGreaterThan(expression.frame.height, height)
    XCTAssertGreaterThanOrEqual(meaning.frame.minY, expression.frame.maxY)
    next.tap()
    app.typeText("42")
    XCTAssertEqual(meaning.value as? String, "42")
  }
}
