import XCTest

final class Observe: XCTestCase {
  func testReturnKeepsEditing() {
    let app = XCUIApplication(bundleIdentifier: "org.exact.skeleton.apple-alerts-core.release")
    app.launch()
    let open = app.buttons["discard"]
    let keep = app.alerts.buttons["Weiter bearbeiten"].firstMatch
    // Connect the simulated hardware keyboard before presenting the alert.
    app.typeKey("j", modifierFlags: [])
    open.tap()
    XCTAssertTrue(keep.isEnabled)
    // On the simulator, a newline sends hardware Return (HID 40). The
    // carriage return in XCUIKeyboardKey.return sends no press to UIKit.
    app.typeKey("\n", modifierFlags: [])
    guard keep.waitForNonExistence(timeout: 4) else {
      keep.tap()
      return XCTFail("Return left the enabled default open")
    }
    XCTAssertEqual(app.staticTexts["state"].label, "none|1")
    app.buttons["Disable action"].tap()
    open.tap()
    XCTAssertFalse(keep.isEnabled)
    app.typeKey("\n", modifierFlags: [])
    XCTAssertTrue(keep.exists)
    let delete = app.alerts.buttons["Delete"].firstMatch
    XCTAssertTrue(delete.isEnabled)
    delete.tap()
    XCTAssertTrue(delete.waitForNonExistence(timeout: 4))
    XCTAssertEqual(app.staticTexts["state"].label, "remove|2")
  }
}
