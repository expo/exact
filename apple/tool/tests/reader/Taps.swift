import XCTest

final class Observe: XCTestCase {
  func testLinks() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let turn = app.buttons["Turn"]
    XCTAssertTrue(turn.waitForExistence(timeout: 20), app.debugDescription)
    let result = app.descendants(matching: .any)["result"]
    XCTAssertEqual(result.label, "0 none")
    turn.tap()
    XCTAssertTrue(app.buttons["Turned"].waitForExistence(timeout: 20), app.debugDescription)
    XCTAssertEqual(result.label, "0 none")
    app.buttons["Send"].tap()
    XCTAssertTrue(
      result.wait(for: \.label, toEqual: "1 form https://example.com/send", timeout: 20),
      app.debugDescription)
    let notes = app.links["Notes"]
    notes.tap()
    XCTAssertTrue(
      result.wait(for: \.label, toEqual: "2 push https://example.com/notes", timeout: 20),
      app.debugDescription)
    XCTAssertTrue(app.buttons["Turned"].exists)
  }
}
