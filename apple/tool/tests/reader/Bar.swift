import XCTest

final class Observe: XCTestCase {
  func testBar() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    let device = XCUIDevice.shared
    device.orientation = .portrait
    app.launch()
    defer {
      app.terminate()
      device.orientation = .portrait
    }
    let page = app.webViews.firstMatch
    let manual: Bool
    if #available(iOS 26.0, *) {
      manual = false
    } else {
      manual = true
    }
    func check(_ height: CGFloat, swipe: Bool = false, line: UInt = #line) {
      if swipe { page.swipeUp() }
      let end = app.staticTexts["Harbour"]
      let bar = app.descendants(matching: .any)["bar"]
      let deadline = Date(timeIntervalSinceNow: 20)
      while Date() < deadline {
        if end.exists, bar.exists, app.frame.contains(bar.frame), app.frame.contains(end.frame),
          abs(bar.frame.height - height) < 1,
          abs(bar.frame.minY - end.frame.maxY) < 5, app.staticTexts["Loads 1"].exists
        {
          return
        }
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
      }
      XCTFail(
        "Expected the last line above a \(height) point bar\n\(app.debugDescription)", line: line)
    }
    let link = app.links["To the end"]
    XCTAssertTrue(link.waitForExistence(timeout: 20))
    link.tap()
    check(80, swipe: manual)
    app.buttons["Player"].tap()
    check(34)
    let width = page.frame.width
    device.orientation = .landscapeLeft
    let turned = NSPredicate { _, _ in page.frame.width > width }
    wait(for: [expectation(for: turned, evaluatedWith: nil)], timeout: 20)
    check(34, swipe: true)
    app.buttons["Player"].tap()
    check(80, swipe: true)
    app.buttons["Find"].tap()
    let search = app.searchFields.firstMatch
    XCTAssertTrue(search.waitForExistence(timeout: 20))
    search.typeText("Harbour\n")
    app.buttons["find.doneButton"].tap()
    check(80, swipe: manual)

    app.buttons["Sides"].tap()
    XCTAssertTrue(app.staticTexts["Loads 3"].waitForExistence(timeout: 20), app.debugDescription)
    // Each document is half as tall as its layout viewport is wide.
    for (id, height) in [("left", 120.0), ("right", 130.0)] {
      let frame = app.descendants(matching: .any)[id]
      XCTAssertEqual(frame.frame.height, manual ? 150 : CGFloat(height), accuracy: 1, id)
    }
  }
}
