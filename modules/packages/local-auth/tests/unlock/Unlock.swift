import XCTest
import notify

/// Enrolls and answers Face ID with the Simulator's own notifications.
final class Observe: XCTestCase {
  func testUnlock() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
    func shows(_ text: String) {
      XCTAssertTrue(app.staticTexts[text].waitForExistence(timeout: 15), "missing \(text)")
    }
    enroll(false)
    app.launch()
    defer { app.terminate() }
    app.buttons["Check"].tap()
    shows("none")
    enroll(true)
    app.buttons["Check"].tap()
    shows("strong-class3")
    shows("yes")

    app.buttons["Unlock"].tap()
    let sheet = system.staticTexts["Face ID"]
    XCTAssertTrue(sheet.waitForExistence(timeout: 15), "missing the Face ID sheet")
    XCTAssertFalse(app.staticTexts["correct horse battery staple"].exists)
    face("match")
    shows("authenticated")
    shows("correct horse battery staple")
    // iOS does not say whether a face or the passcode passed.
    shows("unknown")

    app.buttons["Unlock"].tap()
    face("nomatch")
    let cancel = system.buttons["Cancel"].firstMatch
    XCTAssertTrue(cancel.waitForExistence(timeout: 15), "missing the system's Cancel button")
    cancel.tap()
    shows("cancelled")
    XCTAssertFalse(app.staticTexts["correct horse battery staple"].exists)
  }

  private func enroll(_ enrolled: Bool) {
    let name = "com.apple.BiometricKit.enrollmentChanged"
    var token: Int32 = 0
    notify_register_check(name, &token)
    notify_set_state(token, enrolled ? 1 : 0)
    notify_post(name)
    notify_cancel(token)
  }

  private func face(_ answer: String) {
    // The scan starts after the sheet's animation.
    Thread.sleep(forTimeInterval: 2)
    notify_post("com.apple.BiometricKit_Sim.pearl.\(answer)")
  }
}
