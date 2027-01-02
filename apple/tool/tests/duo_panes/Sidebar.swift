import XCTest

final class Sidebar: XCTestCase {
  @MainActor func testSidebar() throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    let device = XCUIDevice.shared
    let hinge = try XCTUnwrap(device.hinge)
    device.orientation = .portrait
    hinge.angle = 0
    app.launch()
    let account = app.buttons["Account"]
    let name = app.textFields["Name"]
    let add = app.buttons["Add deck"]
    let shortcut = app.descendants(matching: .any)["shortcut-42"]
    let placement = app.staticTexts["placement"]
    func accountShortcut() {
      app.typeKey("y", modifierFlags: .command)
      app.typeKey("j", modifierFlags: .command)
    }
    XCTAssertTrue(shortcut.waitForExistence(timeout: 10), app.debugDescription)
    XCTAssertFalse(account.exists)
    XCTAssertTrue(add.isHittable)
    let coverFrame = app.frame
    let coverWidth = placement.frame.width
    hinge.angle = .pi
    XCTAssertTrue(account.wait(for: \.isHittable, toEqual: true, timeout: 10), app.debugDescription)
    XCTAssertTrue(app.staticTexts["Profile"].isHittable)
    XCTAssertTrue(placement.wait(for: \.label, toEqual: "sidebar", timeout: 5))
    XCTAssertFalse(shortcut.exists)
    XCTAssertGreaterThan(placement.frame.width, coverWidth)
    XCTAssertEqual(placement.frame.width - coverWidth, placement.frame.minX, accuracy: 1)
    add.tap()
    XCTAssertTrue(app.staticTexts["2 decks"].waitForExistence(timeout: 5))
    accountShortcut()
    XCTAssertTrue(app.staticTexts["Opened 1"].waitForExistence(timeout: 5))
    name.tap()
    XCTAssertTrue(app.staticTexts["Editing"].waitForExistence(timeout: 5))
    hinge.angle = 0
    XCTAssertTrue(
      shortcut.wait(for: \.isHittable, toEqual: true, timeout: 10), app.debugDescription)
    XCTAssertTrue(app.staticTexts["Idle"].waitForExistence(timeout: 5))
    XCTAssertFalse(account.exists || name.exists || app.staticTexts["Profile"].exists)
    XCTAssertNotEqual(placement.label, "sidebar")
    XCTAssertEqual(placement.frame.width, coverWidth, accuracy: 1)
    accountShortcut()
    app.buttons["Refresh"].tap()
    XCTAssertTrue(app.staticTexts["Opened 1"].exists)
    shortcut.tap()
    let compose = app.buttons["Compose"]
    XCTAssertTrue(compose.waitForExistence(timeout: 5))
    hinge.angle = .pi
    XCTAssertTrue(account.wait(for: \.isHittable, toEqual: true, timeout: 10))
    XCTAssertTrue(app.staticTexts["/deck/42"].exists)
    compose.tap()
    let cancel = app.buttons["cancel"]
    XCTAssertTrue(cancel.waitForExistence(timeout: 5))
    hinge.angle = 0
    XCTAssertTrue(app.wait(for: \.frame.width, toEqual: coverFrame.width, timeout: 10))
    XCTAssertTrue(cancel.isHittable)
    accountShortcut()
    cancel.tap()
    XCTAssertTrue(compose.waitForExistence(timeout: 5))
    XCTAssertTrue(app.staticTexts["Opened 1"].exists)
    hinge.angle = .pi
    XCTAssertTrue(account.wait(for: \.isHittable, toEqual: true, timeout: 10))
    account.tap()
    XCTAssertTrue(app.staticTexts["Opened 2"].waitForExistence(timeout: 5))
    app.cells["Review"].tap()
    XCTAssertTrue(app.staticTexts["/review"].waitForExistence(timeout: 5))
    hinge.angle = 0
    XCTAssertTrue(app.buttons["Review"].wait(for: \.isSelected, toEqual: true, timeout: 10))
    XCTAssertTrue(app.staticTexts["/review"].exists && add.isHittable)
  }
}
