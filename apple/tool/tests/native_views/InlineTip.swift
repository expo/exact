import XCTest

final class Observe: XCTestCase {
  func testBrowse() { exercise(browse: true) }
  func testClose() { exercise(browse: false) }

  private func exercise(browse: Bool) {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    let action = app.buttons["Browse decks"]
    let add = app.buttons["Add"]
    let count = app.staticTexts["opened"]
    let header = app.staticTexts["collection"]
    XCTAssertTrue(action.waitForExistence(timeout: 10))
    XCTAssertGreaterThan(add.frame.minY - header.frame.maxY, 44)
    if browse {
      action.tap()
    } else {
      app.buttons["Close"].tap()
    }
    func checkRetired(_ expected: Int) {
      XCTAssertTrue(count.wait(for: \.label, toEqual: "Opened \(expected)", timeout: 5))
      XCTAssertFalse(action.exists)
      XCTAssertLessThan(add.frame.minY - header.frame.maxY, 5)
    }
    checkRetired(browse ? 1 : 0)
    app.terminate()
    app.launch()
    checkRetired(0)
    add.tap()
    checkRetired(1)
  }
}
