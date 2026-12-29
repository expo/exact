import XCTest

final class Observe: XCTestCase {
  func testHeaderSelect() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let bar = app.navigationBars.firstMatch
    let choice = bar.buttons["Appearance"]
    func expect(_ text: String) {
      XCTAssertTrue(app.staticTexts["Last: \(text)"].waitForExistence(timeout: 10))
    }
    app.buttons["Open appearance"].tap()
    expect("ready")
    let screen = XCTAttachment(screenshot: app.screenshot())
    screen.lifetime = .keepAlways
    add(screen)
    let tabs = app.tabBars.firstMatch
    XCTAssertTrue(tabs.buttons["Controls"].isHittable)
    let toggle = app.buttons["Toggle toolbar"]
    toggle.tap()
    XCTAssertFalse(app.buttons["Animate"].exists)
    toggle.tap()
    let edge = app.coordinate(withNormalizedOffset: CGVector(dx: 0.005, dy: 0.5))
    let short = app.coordinate(withNormalizedOffset: CGVector(dx: 0.13, dy: 0.5))
    edge.press(forDuration: 0.05, thenDragTo: short, withVelocity: .slow, thenHoldForDuration: 0.3)
    for (title, value) in [("Reshape", "reshape"), ("Animate", "animate"), ("Widget", "widget")] {
      let item = app.buttons[title]
      XCTAssertLessThanOrEqual(item.frame.maxY, tabs.frame.minY, title)
      XCTAssertTrue(item.isHittable, title)
      item.tap()
      expect(value)
    }
    XCTAssertEqual(choice.value as? String, "System")
    // With an image on the checked action UIKit draws a square symbol and hides the title.
    let systemWidth = choice.frame.width
    XCTAssertGreaterThan(systemWidth, choice.frame.height)
    choice.tap()
    XCTAssertFalse(app.buttons["Light"].isEnabled)
    app.buttons["Dark"].tap()
    expect("dark")
    XCTAssertEqual(choice.value as? String, "Dark")
    XCTAssertLessThan(choice.frame.width, systemWidth)
    choice.tap()
    app.buttons["Keep"].tap()
    expect("stay")
    XCTAssertEqual(choice.value as? String, "Dark")
    XCTAssertLessThan(choice.frame.width, systemWidth)
    bar.buttons["Reset"].tap()
    XCTAssertEqual(choice.value as? String, "System")
    XCTAssertTrue(choice.isEnabled)
    app.buttons["Hold"].tap()
    XCTAssertFalse(choice.isEnabled)
    app.buttons["Hold"].tap()
    XCTAssertTrue(choice.isEnabled)
    bar.buttons["Reset"].tap()
    XCTAssertFalse(choice.isEnabled)
    bar.buttons["BackButton"].tap()
    XCTAssertTrue(app.buttons["Open appearance"].waitForExistence(timeout: 10))
    XCTAssertFalse(choice.exists)
    XCTAssertFalse(app.buttons["Widget"].exists)
    XCTAssertTrue(tabs.buttons["Controls"].isHittable)
  }
}
