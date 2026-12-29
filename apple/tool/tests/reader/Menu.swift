import XCTest

final class Observe: XCTestCase {
  func testReaderSelection() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    let line = app.staticTexts["Chapter selection example"]
    XCTAssertTrue(line.waitForExistence(timeout: 30))
    XCTAssertFalse(app.buttons["Mark Read"].exists)
    line.press(forDuration: 1.1)
    let mark = app.menuItems["Mark Read"]
    XCTAssertTrue(mark.waitForExistence(timeout: 10))
    XCTAssertTrue(app.menuItems["Look Up"].exists)
    XCTAssertLessThan(mark.frame.minX, app.menuItems["Copy"].frame.minX)
    mark.tap()
    XCTAssertTrue(app.staticTexts["8-17: selection"].waitForExistence(timeout: 10))
  }
}
