import XCTest

final class Observe: XCTestCase {
  func testPlainSwitch() {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    defer { app.terminate() }
    let toggle = app.switches["Wi-Fi"]
    guard toggle.waitForExistence(timeout: 5) else { return XCTFail(app.debugDescription) }
    let centre = toggle.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
    var on = false
    for dy: CGFloat in [0, -20, 20, -24, 24] {
      centre.withOffset(CGVector(dx: 0, dy: dy)).tap()
      if abs(dy) < 22 { on.toggle() }
      XCTAssertEqual(toggle.value as? String, on ? "1" : "0", "Wi-Fi at \(dy)")
    }
  }
}
