import XCTest

final class Observe: XCTestCase {
  @MainActor func testPanes() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.panes")
    let device = XCUIDevice.shared
    device.orientation = .landscapeLeft
    defer { device.orientation = .portrait }
    app.launch()
    defer { app.terminate() }
    let bar = app.navigationBars["All Decks"]
    let sidebar = app.buttons.matching(NSPredicate(format: "label ENDSWITH 'Sidebar'")).firstMatch
    let open = app.links["Open deck"]
    func checkBar() {
      XCTAssertTrue(bar.waitForExistence(timeout: 5))
      XCTAssertTrue(bar.buttons["Settings"].isHittable)
      XCTAssertTrue(bar.buttons["Add"].isHittable)
      XCTAssertFalse(bar.buttons["Back"].exists)
      XCTAssertTrue(sidebar.isHittable)
      XCTAssertTrue(bar.searchFields.firstMatch.exists)
      XCTAssertTrue(app.buttons["Reset"].isHittable)
    }
    XCTAssertTrue(app.staticTexts["Added 0"].waitForExistence(timeout: 10))
    checkBar()
    let width = open.frame.maxX
    let divider = app.coordinate(withNormalizedOffset: .zero)
      .withOffset(CGVector(dx: width, dy: app.frame.midY))
    divider.press(forDuration: 0.1, thenDragTo: divider.withOffset(CGVector(dx: 100, dy: 0)))
    XCTAssertGreaterThan(open.frame.maxX, width)
    XCTAssertGreaterThanOrEqual(bar.buttons["Settings"].frame.minX, open.frame.maxX)
    checkBar()
    bar.buttons["Add"].tap()
    XCTAssertTrue(app.staticTexts["Added 1"].exists)
    sidebar.tap()
    XCTAssertFalse(open.exists && open.isHittable)
    checkBar()
    sidebar.tap()
    XCTAssertTrue(open.isHittable)
    app.staticTexts["Deck 10"].swipeUp(velocity: .slow)
    let row = app.staticTexts["Deck 20"]
    XCTAssertTrue(row.isHittable)
    let y = row.frame.minY
    bar.buttons["Settings"].tap()
    XCTAssertTrue(app.staticTexts["Deck settings"].waitForExistence(timeout: 5))
    app.buttons["Done"].tap()
    checkBar()
    XCTAssertTrue(app.staticTexts["Added 1"].exists)
    XCTAssertEqual(row.frame.minY, y, accuracy: 1)
    app.toolbars.buttons["Reset"].tap()
    XCTAssertTrue(app.staticTexts["Added 0"].exists)
    open.tap()
    XCTAssertTrue(app.navigationBars["Deck"].waitForExistence(timeout: 5))
    device.orientation = .portrait
    XCTAssertTrue(app.staticTexts["First card"].isHittable)
    device.orientation = .landscapeLeft
    XCTAssertTrue(open.isHittable && app.staticTexts["First card"].isHittable)
    app.navigationBars["Deck"].buttons["Back"].tap()
    checkBar()
    device.orientation = .portrait
    XCTAssertTrue(app.navigationBars["Library"].isHittable)
    XCTAssertFalse(bar.exists || sidebar.exists)
    device.orientation = .landscapeLeft
    checkBar()
    let field = bar.searchFields.firstMatch
    field.tap()
    field.typeText("123")
    XCTAssertTrue(app.staticTexts["Matches for 123"].waitForExistence(timeout: 5))
    XCTAssertTrue(app.staticTexts["Matches for 123"].isHittable)

    app.terminate()
    device.orientation = .portrait
    app.launchArguments = ["--url", "exact3:///deck"]
    app.launch()
    XCTAssertTrue(app.staticTexts["First card"].waitForExistence(timeout: 10))
    device.orientation = .landscapeLeft
    XCTAssertTrue(open.isHittable && app.staticTexts["First card"].isHittable)
    XCTAssertFalse(bar.exists)
  }
}
