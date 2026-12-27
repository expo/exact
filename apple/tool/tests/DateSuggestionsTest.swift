import XCTest

final class Observe: XCTestCase {
  func testHistory() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "BUNDLE")
    app.launch()
    func until(_ condition: @autoclosure () -> Bool, line: UInt = #line) {
      let end = Date(timeIntervalSinceNow: 15)
      while !condition() {
        guard Date() < end else { return XCTFail(app.debugDescription, line: line) }
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
      }
    }
    func march(_ day: Int) -> XCUIElement {
      let label = NSPredicate(
        format: "label CONTAINS %@ OR label CONTAINS %@", "March \(day)", "\(day) March")
      return app.descendants(matching: .any).matching(label).firstMatch
    }

    let field = app.buttons["Day"].firstMatch
    let fifteenth = march(15)
    until(field.exists)
    field.tap()
    until(fifteenth.exists)
    fifteenth.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
    XCTAssertTrue(fifteenth.exists, app.debugDescription)
    march(8).tap()
    until(app.staticTexts["Picked 2026-03-08 (1)"].exists && !fifteenth.exists)
    field.tap()
    until(fifteenth.exists && fifteenth.isEnabled)
    fifteenth.tap()
    until(app.staticTexts["Picked 2026-03-15 (2)"].exists)
  }
}
