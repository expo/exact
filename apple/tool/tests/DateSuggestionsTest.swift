import XCTest

final class Observe: XCTestCase {
  func testHistory() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "BUNDLE")
    app.launch()
    let field = app.buttons["Day"].firstMatch
    XCTAssertTrue(field.wait(for: \.exists, toEqual: true, timeout: 15), app.debugDescription)
    func march(_ day: Int) -> XCUIElement {
      let label = NSPredicate(
        format: "label CONTAINS %@ OR label CONTAINS %@", "March \(day)", "\(day) March")
      return app.descendants(matching: .any).matching(label).firstMatch
    }
    field.tap()
    let fifteenth = march(15)
    XCTAssertTrue(fifteenth.wait(for: \.exists, toEqual: true, timeout: 5), app.debugDescription)
    fifteenth.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
    XCTAssertTrue(fifteenth.exists, app.debugDescription)
    march(8).tap()
    XCTAssertTrue(
      app.staticTexts["Picked 2026-03-08 (1)"].wait(for: \.exists, toEqual: true, timeout: 5),
      app.debugDescription)
    XCTAssertTrue(fifteenth.wait(for: \.exists, toEqual: false, timeout: 5))
    field.tap()
    XCTAssertTrue(fifteenth.wait(for: \.exists, toEqual: true, timeout: 5), app.debugDescription)
    XCTAssertTrue(
      fifteenth.wait(for: \.isEnabled, toEqual: true, timeout: 10), app.debugDescription)
    fifteenth.tap()
    XCTAssertTrue(
      app.staticTexts["Picked 2026-03-15 (2)"].wait(for: \.exists, toEqual: true, timeout: 5),
      app.debugDescription)
  }
}
