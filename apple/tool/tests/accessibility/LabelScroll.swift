import XCTest

final class Observe: XCTestCase {
  func testLabelScroll() {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    defer { app.terminate() }
    let toggle = app.switches["Reminders"]
    let menu = app.buttons["Frequency"]
    guard toggle.exists, menu.exists else { return XCTFail(app.debugDescription) }
    func title(_ element: XCUIElement) -> XCUICoordinate {
      app.coordinate(withNormalizedOffset: .zero)
        .withOffset(CGVector(dx: 100, dy: element.frame.midY - app.frame.minY))
    }
    title(toggle).tap()
    XCTAssertEqual(toggle.value as? String, "1")
    XCTAssertTrue(app.staticTexts["Count 1"].exists)
    let start = title(menu)
    let before = menu.frame.midY
    start.press(forDuration: 0.25, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -95)))
    XCTAssertLessThan(menu.frame.midY, before - 40)
    XCTAssertFalse(app.buttons["Weekly"].exists)
    XCTAssertTrue(app.staticTexts["Count 1"].exists)
  }
}
