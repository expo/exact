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
    func check(_ height: CGFloat, line: UInt = #line) {
      let end = app.staticTexts["Harbour"]
      let bar = app.descendants(matching: .any)["bar"]
      let deadline = Date(timeIntervalSinceNow: 20)
      while Date() < deadline {
        if end.exists, bar.exists, abs(bar.frame.height - height) < 1,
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
    check(80)
    app.buttons["Player"].tap()
    check(34)
    device.orientation = .landscapeLeft
    check(34)
    app.buttons["Player"].tap()
    app.webViews.firstMatch.swipeUp()
    check(80)
    app.buttons["Find"].tap()
    let search = app.searchFields.firstMatch
    XCTAssertTrue(search.waitForExistence(timeout: 20))
    search.typeText("Harbour\n")
    app.buttons["find.doneButton"].tap()
    check(80)
  }
}
