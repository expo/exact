import XCTest

@MainActor final class Observe: XCTestCase {
  func testSlotCard() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    let one = app.buttons["One"]
    let two = app.buttons["Two"]
    func wait(_ condition: @escaping () -> Bool) {
      let predicate = NSPredicate { _, _ in MainActor.assumeIsolated { condition() } }
      let ready = XCTNSPredicateExpectation(predicate: predicate, object: app)
      self.wait(for: [ready], timeout: 10)
    }
    XCTAssertTrue(one.waitForExistence(timeout: 10), app.debugDescription)
    wait { one.frame.size == CGSize(width: 260, height: 104) && two.frame.minY > one.frame.maxY }
    one.tap()
    XCTAssertTrue(app.staticTexts["Total 1"].waitForExistence(timeout: 5))
    app.buttons["Resize"].tap()
    wait { one.frame.size == CGSize(width: 160, height: 64) && two.frame.width == 160 }
    app.buttons["Swap"].tap()
    wait { two.frame.maxY < one.frame.minY }
    two.tap()
    XCTAssertTrue(app.staticTexts["Total 2"].waitForExistence(timeout: 5))
    app.buttons["Remove"].tap()
    wait { !one.exists && !two.exists }
  }
}
