import XCTest

final class Observe: XCTestCase {
  @MainActor func testAngle() throws {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    let hinge = try XCTUnwrap(XCUIDevice.shared.hinge)
    let label = app.staticTexts["angle"]
    let layout = app.staticTexts["layout"]
    let page = app.staticTexts["page"]
    func reading(near requested: Int) throws -> (degrees: CGFloat, x: CGFloat, layout: String) {
      // UIKit sets the sensor precision. Compare movement with the reading it delivered.
      let labels = (requested - 5...requested + 5).map { "partiallyOpen \($0)" }
      let match = NSPredicate(format: "label IN %@", labels)
      let ready = XCTNSPredicateExpectation(predicate: match, object: label)
      guard XCTWaiter.wait(for: [ready], timeout: 10) == .completed else {
        return try XCTUnwrap(nil, app.debugDescription)
      }
      let degrees = try XCTUnwrap(Int(label.label.split(separator: " ").last ?? ""))
      let x = page.frame.minX
      print("HINGE requested \(requested) read \(degrees) x \(x) layout \(layout.label)")
      return (CGFloat(degrees), x, layout.label)
    }
    hinge.angle = 100 * .pi / 180
    let first = try reading(near: 100)
    hinge.angle = 120 * .pi / 180
    let second = try reading(near: 120)
    XCTAssertEqual(second.layout, first.layout)
    XCTAssertEqual(second.x - first.x, second.degrees - first.degrees, accuracy: 1)
    app.buttons["Toggle"].tap()
    XCTAssertFalse(label.exists)
    hinge.angle = 140 * .pi / 180
    // The simulator can still be moving the controls after the angle setter returns.
    let toggle = app.buttons["Toggle"]
    var last = CGRect.null
    let still = XCTNSPredicateExpectation(
      predicate: NSPredicate { _, _ in
        MainActor.assumeIsolated {
          let frame = toggle.frame
          defer { last = frame }
          return !frame.isEmpty && frame == last
        }
      }, object: nil)
    wait(for: [still], timeout: 10)
    toggle.tap()
    _ = try reading(near: 140)
  }
}
