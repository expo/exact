import XCTest

final class Observe: XCTestCase {
  let app = XCUIApplication(bundleIdentifier: "BUNDLE")
  var day: XCUIElement { app.buttons["Day"].firstMatch }
  var clock: XCUIElement { app.buttons["Clock"].firstMatch }
  var wheel: XCUIElement { app.pickerWheels.firstMatch }
  var twelfth: XCUIElement {
    app.descendants(matching: .any).matching(
      NSPredicate(format: "label CONTAINS 'March 12' OR label CONTAINS '12 March'")
    ).firstMatch
  }

  func holds(_ values: String) {
    XCTAssertTrue(
      app.staticTexts["Values \(values)"].waitForExistence(timeout: 5), app.debugDescription)
  }
  func waitUntilClock(enabled: Bool) {
    let state = NSPredicate(format: "enabled == %@", NSNumber(value: enabled))
    wait(for: [expectation(for: state, evaluatedWith: clock)], timeout: 15)
  }
  func refuseTaps() {
    XCTAssertFalse(day.isEnabled || clock.isEnabled)
    day.tap()
    clock.tap()
    // A query waits for the app to settle after the taps.
    XCTAssertFalse(twelfth.exists || wheel.exists, app.debugDescription)
  }

  func testReadonly() {
    continueAfterFailure = false
    app.launch()
    XCTAssertTrue(day.waitForExistence(timeout: 15), app.debugDescription)
    refuseTaps()
    holds("2026-03-04 10:00")

    app.buttons["Unlock"].tap()
    waitUntilClock(enabled: true)
    let keyboard = app.keyboards.firstMatch
    app.textFields["Note"].tap()
    XCTAssertTrue(keyboard.waitForExistence(timeout: 5), app.debugDescription)
    day.tap()
    XCTAssertTrue(twelfth.waitForExistence(timeout: 5), app.debugDescription)
    XCTAssertTrue(keyboard.waitForNonExistence(timeout: 5), app.debugDescription)
    // VoiceOver leaves the calendar through this element.
    XCTAssertTrue(app.otherElements["PopoverDismissRegion"].exists, app.debugDescription)
    app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.97)).tap()
    XCTAssertTrue(twelfth.waitForNonExistence(timeout: 5), app.debugDescription)
    holds("2026-03-04 10:00")

    day.tap()
    XCTAssertTrue(twelfth.waitForExistence(timeout: 5), app.debugDescription)
    twelfth.tap()
    holds("2026-03-12 10:00")

    // The time editor cannot open while the calendar is closing.
    XCTAssertTrue(twelfth.waitForNonExistence(timeout: 5), app.debugDescription)
    clock.tap()
    XCTAssertTrue(wheel.waitForExistence(timeout: 5), app.debugDescription)
    wheel.adjust(toPickerWheelValue: "11")
    app.navigationBars["Clock"].buttons["Done"].tap()
    holds("2026-03-12 11:00")

    // The app locks both inputs one second after the time becomes 11:00.
    waitUntilClock(enabled: false)
    refuseTaps()
    holds("2026-03-12 11:00")
  }

  func testReminder() {
    continueAfterFailure = false
    let reminder = app.buttons["Reminder"].firstMatch
    func shows(_ value: String) {
      XCTAssertTrue(
        app.staticTexts["Reminder at \(value)"].waitForExistence(timeout: 5), app.debugDescription)
    }
    func finish(_ button: String) {
      let bar = app.navigationBars["Reminder"]
      bar.buttons[button].tap()
      XCTAssertTrue(bar.waitForNonExistence(timeout: 5), app.debugDescription)
    }
    for zone in ["Asia/Tokyo", "America/New_York"] {
      app.launchEnvironment["TZ"] = zone
      app.launch()
      XCTAssertTrue(reminder.waitForExistence(timeout: 15), app.debugDescription)
      reminder.tap()
      finish("Done")
      shows("2027-01-08T23:30")
      reminder.tap()
      let ninth = NSPredicate(format: "label CONTAINS 'January 9' OR label CONTAINS '9 January'")
      let day = app.descendants(matching: .any).matching(ninth).firstMatch
      XCTAssertTrue(day.waitForExistence(timeout: 5), app.debugDescription)
      day.tap()
      // The row shows the time that Done delivers.
      let row = NSPredicate(format: "label BEGINSWITH '1:00'")
      XCTAssertTrue(
        app.datePickers.buttons.matching(row).firstMatch.waitForExistence(timeout: 5),
        app.debugDescription)
      finish("Done")
      shows("2027-01-09T01:00")
      reminder.tap()
      finish("Cancel")
      shows("2027-01-09T01:00")
    }
  }
}
