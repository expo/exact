import XCTest

final class Overlays: XCTestCase {
  @MainActor func testPresentations() throws {
    try fold("Help", keeping: "Done", modal: true)
    try fold("Notice", keeping: "Dismiss", modal: false)
  }

  @MainActor private func fold(_ name: String, keeping button: String, modal: Bool) throws {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launchArguments = ["--observe-status", "LOG_TOKEN"]
    app.launch()
    XCUIDevice.shared.orientation = .landscapeLeft
    let hinge = try XCTUnwrap(XCUIDevice.shared.hinge)
    hinge.angle = .pi
    let opener = app.buttons[name]
    let close = app.buttons[button]
    let grades = app.staticTexts["Grades"]
    XCTAssertTrue(opener.wait(for: \.isHittable, toEqual: true, timeout: 10))
    opener.tap()
    XCTAssertTrue(close.wait(for: \.isHittable, toEqual: true, timeout: 5))
    func checkPosition() {
      guard !modal else { return }
      let guide = app.buttons["Guide"]
      XCTAssertTrue(guide.waitForExistence(timeout: 5))
      XCTAssertEqual(close.frame.minX, guide.frame.minX, accuracy: 1, "Same document inset")
    }
    checkPosition()
    let window = app.windows.firstMatch
    let width = window.frame.width
    hinge.angle = 0
    var last = CGRect.null
    let folded = XCTNSPredicateExpectation(
      predicate: NSPredicate { _, _ in
        MainActor.assumeIsolated {
          let frame = window.frame
          defer { last = frame }
          return frame.width != width && frame == last && !opener.exists
        }
      }, object: nil)
    wait(for: [folded], timeout: 10)
    XCTAssertEqual(grades.exists, !modal)
    guard close.exists else {
      return XCTFail("Missing \(button) after fold. \(app.debugDescription)")
    }
    XCTAssertTrue(window.frame.contains(close.frame), "\(button) at \(close.frame)")
    checkPosition()
    if !modal {
      app.buttons["Update"].tap()
      XCTAssertTrue(app.staticTexts["Updated."].waitForExistence(timeout: 5))
    }
    close.tap()
    XCTAssertTrue(close.waitForNonExistence(timeout: 5))
    XCTAssertTrue(grades.exists)
    XCTAssertFalse(opener.exists)
  }
}
