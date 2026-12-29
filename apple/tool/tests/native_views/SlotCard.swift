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
      let result = XCTWaiter.wait(for: [ready], timeout: 10)
      XCTAssertEqual(result, .completed, app.debugDescription)
    }
    func fit(_ width: CGFloat, _ height: CGFloat) {
      wait {
        let a = one.frame
        let b = two.frame
        return [a, b].allSatisfy {
          abs($0.width - width) < 0.5 && abs($0.height - height) < 0.5
        } && abs(b.minY - a.maxY - 8) < 0.5
      }
      print("UIKIT FIELD slot frames \(one.frame) \(two.frame)")
    }
    XCTAssertTrue(one.waitForExistence(timeout: 10), app.debugDescription)
    fit(260, 104)
    one.tap()
    XCTAssertTrue(app.staticTexts["Total 1"].waitForExistence(timeout: 5))
    app.buttons["Resize"].tap()
    fit(160, 64)
    app.buttons["Swap"].tap()
    wait { two.frame.maxY < one.frame.minY }
    two.tap()
    XCTAssertTrue(app.staticTexts["Total 2"].waitForExistence(timeout: 5))
    app.buttons["Remove"].tap()
    wait { !one.exists && !two.exists }
  }
}
