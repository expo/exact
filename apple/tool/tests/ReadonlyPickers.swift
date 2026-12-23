import XCTest

final class Observe: XCTestCase {
  let app = XCUIApplication(bundleIdentifier: "BUNDLE")
  var day: XCUIElement { app.buttons["Day"].firstMatch }
  var clock: XCUIElement { app.datePickers.firstMatch }
  var wheel: XCUIElement { app.pickerWheels.firstMatch }

  func holds(_ values: String) {
    XCTAssertTrue(
      app.staticTexts["Values \(values)"].waitForExistence(timeout: 5), app.debugDescription)
  }
  // The compact label covers only part of the control.
  let edges = [0.25, 0.1, 0.75, 0.9]
  func tapClock(_ dx: Double) {
    clock.coordinate(withNormalizedOffset: CGVector(dx: dx, dy: 0.5)).tap()
  }
  func openWheel() -> Bool {
    edges.contains { dx in
      tapClock(dx)
      return wheel.waitForExistence(timeout: 1)
    }
  }

  func testReadonly() {
    continueAfterFailure = false
    app.launch()
    XCTAssertTrue(day.waitForExistence(timeout: 15), app.debugDescription)
    XCTAssertFalse(day.isEnabled || clock.isEnabled)
    day.tap()
    for dx in edges { tapClock(dx) }
    // A query waits for the app to settle after the taps.
    XCTAssertFalse(app.navigationBars["Day"].exists || wheel.exists, app.debugDescription)
    holds("2026-03-04 10:00")

    app.buttons["Unlock"].tap()
    day.tap()
    XCTAssertTrue(app.navigationBars["Day"].waitForExistence(timeout: 5), app.debugDescription)
    app.descendants(matching: .any).matching(
      NSPredicate(format: "label CONTAINS 'March 12' OR label CONTAINS '12 March'")
    ).firstMatch.tap()
    holds("2026-03-12 10:00")

    // The app locks both inputs one second after the time becomes 11:00.
    XCTAssertTrue(openWheel())
    wheel.adjust(toPickerWheelValue: "11")
    holds("2026-03-12 11:00")
    let locked = expectation(for: NSPredicate(format: "enabled == false"), evaluatedWith: clock)
    wait(for: [locked], timeout: 15)
    wheel.swipeUp()
    let returned = expectation(
      for: NSPredicate(format: "value BEGINSWITH '11'"), evaluatedWith: wheel)
    wait(for: [returned], timeout: 5)
    XCTAssertEqual(clock.value as? String, "11:00")
    holds("2026-03-12 11:00")
  }
}
