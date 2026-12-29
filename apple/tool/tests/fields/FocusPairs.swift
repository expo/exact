import XCTest

final class Observe: XCTestCase {
  @MainActor func testFocusPairs() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    continueAfterFailure = false
    app.launch()
    defer { app.terminate() }
    func tap(_ label: String) {
      app.descendants(matching: .any)[label].firstMatch
        .coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
    }
    let page = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Log:'")).firstMatch
    XCTAssertTrue(page.waitForExistence(timeout: 10), app.debugDescription)
    var log = "Log:"
    func hear(_ events: String, _ label: String, line: UInt = #line) {
      log += events
      let shown = app.staticTexts[log].waitForExistence(timeout: 5)
      XCTAssertTrue(shown, "\(label): wanted \(log), read \(page.label)", line: line)
    }
    tap("First")
    hear(" +first<none", "the first focus")
    tap("Second")
    hear(" -first>second+ +second<first+", "a move inside")
    tap("Outside")
    hear(" -second>outside", "a move out")
    tap("First")
    hear(" +first<outside", "a move in")
    tap("Pad")
    hear(" -first>pad", "a move to a box")
    app.typeKey("k", modifierFlags: [])
    hear(" k", "a key in the box")
    tap("First")
    hear(" +first<pad", "a move from a box")
    // The field keeps the focus while the app is in the background.
    XCUIDevice.shared.press(.home)
    XCTAssertTrue(app.wait(for: .runningBackground, timeout: 10))
    app.activate()
    XCTAssertTrue(app.wait(for: .runningForeground, timeout: 10))
    tap("End")
    hear(" -first>none", "blur()")
    tap("Name")
    tap("City")
    app.typeText("Oslo")
    XCTAssertTrue(app.staticTexts["Popup open"].exists, "a move inside closed the popup")
    tap("Outside")
    XCTAssertTrue(app.staticTexts["Popup closed"].waitForExistence(timeout: 5))
    hear("", "the popup")
  }
}
