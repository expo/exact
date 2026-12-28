import XCTest

final class Axis: XCTestCase {
  @MainActor func testAxis() throws {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    let device = XCUIDevice.shared
    let hinge = try XCTUnwrap(device.hinge)
    device.orientation = .portrait
    hinge.angle = 0
    app.launch()
    let play = app.buttons["Play"]
    let count = app.buttons["12 of 40"]
    func report(_ name: String) {
      print(
        "AXIS \(name) \(app.frame) count \(count.exists ? count.frame : .null) play \(play.exists ? play.frame : .null)"
      )
    }
    XCTAssertTrue(play.waitForExistence(timeout: 10))
    report("outer")
    XCTAssertTrue(count.exists)
    hinge.angle = .pi
    report("inner")
    print("AXIS \(app.debugDescription)")
    app.buttons["Reset"].tap()
    report("automatic")
    device.orientation = .landscapeLeft
    report("tall")
    app.buttons["Restore"].tap()
    report("preferred")
  }
}
