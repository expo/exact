import XCTest

/// The insets are those of a `UITableView` 1,032 points wide with
/// `cellLayoutMarginsFollowReadableWidth`. The readable width grows with the text, and a narrow pane
/// has the ordinary row inset.
final class Observe: XCTestCase {
  @MainActor func testReadable() {
    continueAfterFailure = false
    XCUIDevice.shared.orientation = .landscapeLeft
    defer { XCUIDevice.shared.orientation = .portrait }
    for (size, wide) in [("S", 116.0), ("L", 68), ("XXXL", 20)] {
      let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
      app.launchArguments = [
        "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategory\(size)",
      ]
      app.launch()
      let origin = app.coordinate(withNormalizedOffset: .zero)
      func settle(_ message: String, _ done: @escaping () -> Bool) {
        let ready = XCTNSPredicateExpectation(
          predicate: NSPredicate { _, _ in done() }, object: nil)
        let result = XCTWaiter.wait(for: [ready], timeout: 10)
        XCTAssertEqual(result, .completed, "\(size): \(message)\n\(app.debugDescription)")
      }
      func label(_ text: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", text))
          .firstMatch
      }
      func check(_ pane: CGFloat, _ inset: CGFloat) {
        settle("the heading and footer start at \(inset)") {
          ["Heading", "Footer"].allSatisfy { abs(label($0).frame.minX - inset) < 1 }
        }
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.lifetime = .keepAlways
        add(shot)
        // A press in the margins reaches the row.
        for (row, x) in [("Swiped", 8), ("Symbol", pane - 8), ("Swiped", pane - 8)] {
          let y = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", row))
            .firstMatch.frame.midY
          origin.withOffset(CGVector(dx: x, dy: y)).tap()
          settle("\(row) hears a press at \(x)") { app.staticTexts["Picked \(row)"].exists }
        }
        // So does a swipe that starts there.
        let y = app.buttons["Swiped"].firstMatch.frame.midY
        let from = origin.withOffset(CGVector(dx: pane - 8, dy: y))
        from.press(
          forDuration: 0, thenDragTo: from.withOffset(CGVector(dx: -120, dy: 0)),
          withVelocity: 400, thenHoldForDuration: 0.1)
        let delete = app.buttons["Delete"].firstMatch
        settle("a swipe from the margin shows Delete") {
          delete.exists && delete.isHittable && delete.frame.maxX <= pane + 1
        }
        delete.tap()
        settle("Delete is pressed") { app.staticTexts["Picked Deleted"].exists }
      }
      XCTAssertTrue(app.buttons["Resize"].waitForExistence(timeout: 15))
      check(1032, wide)
      app.buttons["Resize"].tap()
      check(375, 20)
      app.buttons["Resize"].tap()
      check(1032, wide)
      app.terminate()
    }
  }
}
