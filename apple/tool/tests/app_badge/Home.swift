import XCTest

final class Observe: XCTestCase {
  private let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
  private let home = XCUIApplication(bundleIdentifier: "com.apple.springboard")

  override func setUp() { continueAfterFailure = false }

  @MainActor private func answer(_ button: String) {
    let choice = home.alerts.buttons[button]
    XCTAssertTrue(choice.waitForExistence(timeout: 30), home.debugDescription)
    choice.tap()
  }

  /// Reads the icon on the Home Screen and returns to the app. Its value is "3 new items", or
  /// empty without a number.
  @MainActor private func icon(_ number: String, line: UInt = #line) {
    XCUIDevice.shared.press(.home)
    XCUIDevice.shared.press(.home)
    let icon = home.icons["Badge"]
    XCTAssertTrue(icon.waitForExistence(timeout: 20), home.debugDescription, line: line)
    for _ in 0..<5 where !icon.isHittable { home.swipeLeft() }
    let shown = NSPredicate { _, _ in
      let value = icon.value as? String ?? ""
      return number.isEmpty ? value.isEmpty : value.hasPrefix(number + " ")
    }
    let wait = XCTNSPredicateExpectation(predicate: shown, object: nil)
    let found = XCTWaiter.wait(for: [wait], timeout: 20)
    XCTAssertEqual(found, .completed, "\(icon.debugDescription)", line: line)
    app.activate()
  }

  @MainActor private func shows(_ text: String, line: UInt = #line) {
    let label = NSPredicate(format: "label CONTAINS %@", text)
    let found = app.staticTexts.matching(label).firstMatch.waitForExistence(timeout: 30)
    XCTAssertTrue(found, "\(text) \(app.debugDescription)", line: line)
  }

  @MainActor func granted() {
    app.launch()
    app.buttons["Both"].tap()
    answer("Allow")
    icon("5")
    app.buttons["Twelve"].tap()
    shows("Shown 12")
    icon("12")
    app.buttons["Three"].tap()
    shows("Sent Three")
    icon("3")
    app.terminate()
    icon("3")
    app.buttons["Clear"].tap()
    shows("Sent Clear")
    icon("")
  }

  /// A reminder asked first, so the system answers for the number without a second question.
  @MainActor func afterReminder() {
    app.launch()
    app.buttons["Remind"].tap()
    answer("Allow")
    app.buttons["Three"].tap()
    shows("Sent Three")
    icon("3")
    XCTAssertFalse(home.alerts.firstMatch.exists)
  }

  /// The number asked first, and a reminder shows its banner over the app.
  @MainActor func beforeReminder() {
    app.launch()
    app.buttons["Three"].tap()
    answer("Allow")
    icon("3")
    app.buttons["Remind"].tap()
    let banner = home.descendants(matching: .any)["NotificationShortLookView"]
    XCTAssertTrue(banner.waitForExistence(timeout: 20), home.debugDescription)
  }

  @MainActor func refused() {
    app.launch()
    app.buttons["Clear"].tap()
    XCTAssertFalse(home.alerts.firstMatch.waitForExistence(timeout: 3))
    app.buttons["Twelve"].tap()
    answer("Don’t Allow")
    shows("PermissionDenied")
    icon("")
    app.buttons["Three"].tap()
    shows("Sent Three")
    icon("")
  }
}
