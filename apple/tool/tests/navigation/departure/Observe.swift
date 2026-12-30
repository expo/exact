import XCTest

final class Observe: XCTestCase {
  @MainActor func testDeparture() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.departure")
    XCUIDevice.shared.orientation = .portrait
    app.launch()
    defer { app.terminate() }
    let rows = app.descendants(matching: .any)
    let a = rows["A"].firstMatch
    let b = rows["B"].firstMatch
    let title = app.textFields.firstMatch
    let alert = app.alerts.firstMatch
    func edit() {
      title.tap()
      title.typeText("Draft")
      XCTAssertTrue(app.staticTexts["Note 1: Draft"].exists, app.debugDescription)
    }
    func answer(_ label: String) {
      XCTAssertTrue(alert.waitForExistence(timeout: 4), app.debugDescription)
      XCTAssertEqual(app.alerts.count, 1)
      alert.buttons[label].tap()
      XCTAssertTrue(alert.waitForNonExistence(timeout: 4))
    }
    XCTAssertTrue(a.waitForExistence(timeout: 10), app.debugDescription)
    let split = app.frame.width >= 600
    a.tap()
    edit()
    if split {
      XCTAssertTrue(a.isSelected && !b.isSelected)
      b.tap()
      answer("Keep Editing")
      XCTAssertTrue(app.staticTexts["Note 1: Draft"].exists)
      XCTAssertTrue(a.isSelected && !b.isSelected)
      let third = rows["C"].firstMatch.frame
      let tap = app.coordinate(withNormalizedOffset: .zero)
        .withOffset(CGVector(dx: third.midX, dy: third.midY))
      b.tap()
      XCTAssertTrue(alert.waitForExistence(timeout: 4))
      tap.tap()
      answer("Discard")
      XCTAssertTrue(b.isSelected && !a.isSelected)
      XCTAssertTrue(app.staticTexts["/notes/2"].exists)
      a.tap()
      XCTAssertFalse(alert.exists)
      XCTAssertTrue(a.isSelected && !b.isSelected)
    } else {
      for orientation in [UIDeviceOrientation.landscapeLeft, .portrait] {
        XCUIDevice.shared.orientation = orientation
        XCTAssertTrue(app.staticTexts["Note 1: Draft"].waitForExistence(timeout: 5))
        XCTAssertFalse(alert.exists)
      }
      let back = app.navigationBars.buttons["BackButton"]
      XCTAssertTrue(back.wait(for: \.isHittable, toEqual: true, timeout: 5), app.debugDescription)
      back.tap()
      answer("Keep Editing")
      XCTAssertTrue(app.staticTexts["Note 1: Draft"].exists)
      back.tap()
      answer("Discard")
      XCTAssertTrue(a.exists && !title.exists)
      b.tap()
      back.tap()
      XCTAssertTrue(a.exists && !alert.exists)
    }
  }
}
