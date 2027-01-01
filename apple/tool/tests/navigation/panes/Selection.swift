import XCTest

final class Observe: XCTestCase {
  @MainActor func testPanes() {
    let app = XCUIApplication(bundleIdentifier: "org.exact.panes")
    app.launch()
    defer { app.terminate() }
    let trees = app.links["Trees"]
    let birds = app.links["Birds"]
    XCTAssertTrue(trees.waitForExistence(timeout: 10))
    trees.tap()
    XCTAssertTrue(trees.isSelected)
    app.buttons["New Deck"].tap()
    let done = app.buttons["Done"]
    XCTAssertTrue(done.waitForExistence(timeout: 5))
    done.tap()
    XCTAssertTrue(trees.waitForExistence(timeout: 5))
    XCTAssertTrue(trees.isSelected, "Trees after dismissing New Deck")
    birds.tap()
    XCTAssertTrue(birds.isSelected)
    XCTAssertFalse(trees.isSelected)
  }
}
