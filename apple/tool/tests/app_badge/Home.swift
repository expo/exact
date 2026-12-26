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

  /// The icon's value is "3 new items", or empty without a number.
  @MainActor private func icon(_ number: String, line: UInt = #line) {
    let icon = home.icons["Badge"]
    let shown = NSPredicate { _, _ in
      let value = icon.value as? String ?? ""
      return number.isEmpty ? value.isEmpty : value.hasPrefix(number + " ")
    }
    let wait = XCTNSPredicateExpectation(predicate: shown, object: nil)
    let found = XCTWaiter.wait(for: [wait], timeout: 30)
    XCTAssertEqual(found, .completed, "\(String(describing: icon.value))", line: line)
  }

  @MainActor private func shows(_ text: String, line: UInt = #line) {
    let label = NSPredicate(format: "label CONTAINS %@", text)
    let found = app.staticTexts.matching(label).firstMatch.waitForExistence(timeout: 30)
    XCTAssertTrue(found, "\(text) \(app.debugDescription)", line: line)
  }

  @MainActor func Granted() {
    app.launch()
    app.buttons["Both"].tap()
    answer("Allow")
    icon("5")
    app.buttons["Three"].tap()
    icon("3")
    app.buttons["Twelve"].tap()
    shows("Shown 12")
    icon("12")
    app.terminate()
    icon("12")
    app.launch()
    app.buttons["Clear"].tap()
    icon("")
  }

  /// A reminder asked without badges, so the system answers for the number without a request.
  @MainActor func AfterReminder() {
    app.launch()
    app.buttons["Remind"].tap()
    answer("Allow")
    app.buttons["Three"].tap()
    icon("3")
    XCTAssertFalse(home.alerts.firstMatch.exists)
  }

  @MainActor func Refused() {
    app.launch()
    app.buttons["Clear"].tap()
    XCTAssertFalse(home.alerts.firstMatch.waitForExistence(timeout: 3))
    app.buttons["Twelve"].tap()
    answer("Don’t Allow")
    shows("PermissionDenied")
    icon("")
    app.buttons["Three"].tap()
    icon("")
  }
}
