import XCTest

final class Observe: XCTestCase {
  func testPageBack() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }

    let open = app.buttons["Open page"]
    let back = app.navigationBars.buttons.firstMatch
    let a = app.links["Open B"]
    let b = app.links["Open C"]
    let c = app.staticTexts["Page C"]

    func expect(_ element: XCUIElement, _ step: String) {
      let ready = NSPredicate { _, _ in element.exists && element.isHittable }
      wait(for: [expectation(for: ready, evaluatedWith: app)], timeout: 10)
      XCTAssertEqual(back.exists, element !== open, step)
    }

    func swipe(from x: Double = 0.005, to end: Double = 0.92) {
      let start = app.coordinate(withNormalizedOffset: CGVector(dx: x, dy: 0.5))
      let finish = app.coordinate(withNormalizedOffset: CGVector(dx: end, dy: 0.5))
      start.press(
        forDuration: 0.05, thenDragTo: finish, withVelocity: .slow, thenHoldForDuration: 0.3)
    }

    func visitB() {
      open.tap()
      expect(a, "push")
      a.tap()
      expect(b, "link")
    }

    func change(_ mode: String) {
      app.buttons[mode].tap()
      XCTAssertTrue(app.buttons["Restore"].isEnabled, mode)
    }

    visitB()
    change("Disable")
    back.tap()
    expect(open, "disabled widget yields Back")

    visitB()
    change("Shrink")
    swipe()
    expect(open, "empty widget yields Back")

    visitB()
    change("Pair")
    expect(app.staticTexts["Second page"], "second widget")
    back.tap()
    expect(open, "two widgets yield Back")

    visitB()
    change("Pair")
    expect(app.staticTexts["Second page"], "competing widget")
    app.buttons["Restore"].tap()
    expect(b, "one widget again")
    swipe(to: 0.13)
    expect(b, "cancel")
    swipe(from: 0.25)
    expect(b, "content pan")
    swipe()
    expect(a, "page swipe")
    swipe()
    expect(open, "route swipe")

    visitB()
    b.tap()
    expect(c, "second link")
    swipe()
    expect(b, "one step")
    let hold = app.buttons["Hold"]
    hold.tap()
    XCTAssertFalse(hold.exists)
    swipe()
    expect(b, "guarded swipe")
    XCTAssertFalse(hold.exists)
    back.tap()
    expect(b, "release guard")
    XCTAssertTrue(hold.isHittable)
    change("Shrink")
    app.buttons["Restore"].tap()
    expect(b, "restored bounds")
    back.tap()
    expect(a, "page tap")
    back.tap()
    expect(open, "route tap")
  }
}
