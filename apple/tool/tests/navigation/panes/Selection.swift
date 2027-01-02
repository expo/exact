import XCTest

final class Observe: XCTestCase {
  @MainActor func testPanes() {
    let app = XCUIApplication(bundleIdentifier: "org.exact.panes")
    app.launchArguments = ["--url", "exact3:///deck/42"]
    app.launch()
    defer { app.terminate() }
    let trees = app.links["Trees"]
    let birds = app.links["Birds"]
    let deep = app.links["Collection 42"]
    XCTAssertTrue(app.buttons["Select Trees"].waitForExistence(timeout: 10))
    // The named source opens a modal. The detail URL must still win.
    let stats = app.links["Usage Stats"]
    XCTAssertFalse(stats.isSelected)
    XCTAssertTrue(deep.isSelected)
    XCTAssertTrue(deep.isHittable, "\(deep.frame)")
    // The fixture insets the list by 42 points at the top and 24 at the bottom.
    let list = app.scrollViews["list"].frame
    XCTAssertLessThanOrEqual(deep.frame.maxY, list.maxY - 24 + 0.5, "\(deep.frame) in \(list)")
    app.buttons["Select Trees"].tap()
    XCTAssertTrue(trees.isHittable)
    XCTAssertGreaterThanOrEqual(
      trees.frame.minY, list.minY + 42 - 0.5, "\(trees.frame) in \(list)")
    XCTAssertTrue(trees.isSelected)
    XCTAssertFalse(stats.isSelected)
    stats.tap()
    let done = app.buttons["Done"]
    XCTAssertTrue(done.waitForExistence(timeout: 5))
    done.tap()
    XCTAssertTrue(trees.waitForExistence(timeout: 5))
    XCTAssertTrue(trees.isSelected, "Trees after dismissing New Deck")
    app.buttons["New Deck"].tap()
    XCTAssertTrue(done.waitForExistence(timeout: 5))
    done.tap()
    XCTAssertTrue(trees.isSelected)
    func checkAnchor(_ title: String, _ choice: String) {
      let row = app.buttons[title]
      XCTAssertFalse(row.isSelected)
      let anchor = row.frame
      row.tap()
      let action = app.buttons[choice]
      XCTAssertTrue(action.waitForExistence(timeout: 5))
      XCTAssertTrue(
        anchor.insetBy(dx: -70, dy: -120).intersects(action.frame),
        "\(title) at \(anchor), \(choice) at \(action.frame)")
      action.tap()
      XCTAssertTrue(trees.isSelected)
    }
    checkAnchor("Help", "Close help")
    checkAnchor("Share", "Mail")
    let before = trees.frame
    app.buttons["Add 1"].tap()
    XCTAssertTrue(app.buttons["Add 2"].waitForExistence(timeout: 5))
    XCTAssertEqual(trees.frame, before)
    XCTAssertTrue(trees.isSelected)
    birds.tap()
    XCTAssertTrue(birds.isSelected)
    XCTAssertFalse(trees.isSelected)
  }
}
