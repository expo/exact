import XCTest

final class Observe: XCTestCase {
  @MainActor func testCombobox() throws {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launchArguments = ["--observe-status", "LOG_TOKEN"]
    app.launch()
    defer { app.terminate() }
    let field = app.textFields["query"]
    let keyboard = app.keyboards.firstMatch
    XCTAssertTrue(field.waitForExistence(timeout: 8), app.debugDescription)
    func check(_ results: Int, _ active: String?, _ text: String = "", line: UInt = #line) {
      let label = results == 0 ? "Fruit, suggestions" : "Fruit, suggestions, \(results) results"
      XCTAssertEqual(field.label, label, line: line)
      if !text.isEmpty { XCTAssertEqual(field.value as? String, text, line: line) }
      // The simulator hides the software keyboard while it delivers a hardware key.
      XCTAssertTrue(keyboard.keys.firstMatch.waitForExistence(timeout: 5), line: line)
      if let active {
        XCTAssertTrue(app.buttons["option-" + active].isSelected, app.debugDescription, line: line)
      } else {
        XCTAssertFalse(app.buttons["option-Plum"].exists, line: line)
      }
      print("Combo \(field.label) \(text) \(active ?? "closed")")
    }
    XCTAssertEqual(field.label, "Fruit, suggestions")
    field.tap()
    check(4, "Apricot")
    field.typeKey(XCUIKeyboardKey.downArrow, modifierFlags: [])
    check(4, "Apple")
    field.typeKey(XCUIKeyboardKey.upArrow, modifierFlags: [])
    check(4, "Apricot")
    app.typeText("pl")
    check(2, "Apple", "pl")
    field.typeKey(XCUIKeyboardKey.upArrow, modifierFlags: [])
    check(2, "Apple", "pl")
    field.typeKey(XCUIKeyboardKey.downArrow, modifierFlags: [])
    check(2, "Plum", "pl")
    app.buttons["option-Plum"].tap()
    check(0, nil, "Plum")
    XCTAssertTrue(app.staticTexts["Plum"].exists)
    app.buttons["Commands"].tap()
    let palette = app.textFields["Command, suggestions, 2 results"]
    XCTAssertTrue(palette.waitForExistence(timeout: 5), app.debugDescription)
    palette.tap()
    app.buttons["Remove"].tap()
    XCTAssertTrue(app.textFields["Command, suggestions, 1 result"].exists, app.debugDescription)
    XCTAssertTrue(keyboard.keys.firstMatch.waitForExistence(timeout: 5))
    app.buttons["Close"].tap()
    XCTAssertTrue(app.textFields["Fruit, suggestions, 1 result"].waitForExistence(timeout: 5))
  }
}
