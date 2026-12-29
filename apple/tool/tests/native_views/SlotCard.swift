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
    XCTAssertTrue(app.staticTexts["Waiting"].exists, app.debugDescription)
    let inside = app.buttons["Inside"]
    XCTAssertTrue(inside.isHittable, app.debugDescription)
    XCTAssertEqual(inside.frame.minX, 40, accuracy: 0.5)
    XCTAssertEqual(inside.frame.width, 278, accuracy: 0.5)
    XCTAssertEqual(app.buttons.matching(identifier: "Inside").count, 1)
    let summary = app.descendants(matching: .any)["Slot summary"]
    XCTAssertTrue(summary.exists, app.debugDescription)
    XCTAssertEqual(summary.frame.minY - inside.frame.maxY, 6, accuracy: 0.5)
    one.tap()
    XCTAssertTrue(app.staticTexts["Total 1"].waitForExistence(timeout: 5))
    fit(260, 104)
    app.buttons["Resize"].tap()
    fit(160, 64)
    wait { inside.isHittable && abs(inside.frame.width - 238) < 0.5 }
    XCTAssertEqual(inside.frame.minX, 50, accuracy: 0.5)
    XCTAssertEqual(summary.frame.minY - inside.frame.maxY, 14, accuracy: 0.5)
    app.buttons["Swap"].tap()
    wait { two.frame.maxY < one.frame.minY }
    wait { inside.isHittable && abs(inside.frame.width - 278) < 0.5 }
    XCTAssertEqual(summary.frame.minY - inside.frame.maxY, 6, accuracy: 0.5)
    two.tap()
    XCTAssertTrue(app.staticTexts["Total 2"].waitForExistence(timeout: 5))
    app.buttons["Remove"].tap()
    wait { !one.exists && !two.exists }
  }
}
