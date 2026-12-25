import XCTest

final class Observe: XCTestCase {
  let app = XCUIApplication(bundleIdentifier: "org.exact.canvas-keys")

  @MainActor func starting(_ prefix: String) -> XCUIElement {
    app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", prefix)).firstMatch
  }

  @MainActor func expect(_ label: String, line: UInt = #line) {
    let prefix = String(label.prefix { $0 != " " })
    let shown = app.staticTexts[label].waitForExistence(timeout: 5)
    XCTAssertTrue(shown, "wanted \(label), read \(starting(prefix).label)", line: line)
  }

  @MainActor func point(_ id: String) -> XCUICoordinate {
    app.descendants(matching: .any)[id].firstMatch
      .coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5))
  }

  @MainActor override func setUp() async throws {
    continueAfterFailure = false
    app.launch()
    XCTAssertTrue(app.buttons["Clear"].waitForExistence(timeout: 10), app.debugDescription)
  }

  @MainActor func press(_ keys: String...) {
    for key in keys { app.typeKey(key, modifierFlags: []) }
  }

  @MainActor func testHardwareKeys() {
    press("z")
    point("terminal").tap()
    XCTAssertFalse(app.keyboards.firstMatch.isHittable)
    press("l", "s")
    app.typeKey("c", modifierFlags: .control)
    press("\n")
    for key in [XCUIKeyboardKey.tab, .upArrow] { app.typeKey(key, modifierFlags: []) }
    expect("Log l|s|Control|c|Enter|Tab|ArrowUp|")
    app.buttons["Clear"].tap()
    app.typeText("fast typing 12345")
    expect("Log f|a|s|t| |t|y|p|i|n|g| |1|2|3|4|5|")
    app.buttons["Clear"].tap()
    point("box").tap()
    press("x", "y")
    expect("Box x|y|")
    expect("Log")
  }

  @MainActor func testSoftwareKeys() {
    app.buttons["Enter"].tap()
    // Until a key arrives, a simulator can hold its software keyboard below the screen.
    press("s")
    app.typeText("\u{8}")
    expect("Log s|Backspace|")
    app.buttons["Clear"].tap()
    app.buttons["Keyboard"].tap()
    let keyboard = app.keyboards.firstMatch
    XCTAssertTrue(keyboard.waitForExistence(timeout: 5))
    keyboard.keys["delete"].tap()
    for key in ["t", "e", "h", "space"] { keyboard.keys[key].tap() }
    keyboard.buttons["Return"].tap()
    expect("Log Backspace|t|e|h| |Enter|")
    app.buttons["Clear"].tap()
    keyboard.keys["delete"].press(forDuration: 3)
    let held = starting("Log").label.dropFirst(4).split(separator: "|")
    XCTAssertGreaterThan(held.count, 5)
    XCTAssertEqual(Set(held), ["Backspace"])
    app.buttons["Keyboard"].tap()
    XCTAssertTrue(keyboard.waitForNonExistence(timeout: 5))
    app.buttons["Clear"].tap()
    press("k")
    expect("Log k|")
    app.buttons["Leave"].tap()
    press("n")
    expect("Log k|")
  }

  @MainActor func testFieldBesideCanvas() {
    point("terminal").tap()
    press("a")
    let field = app.textFields["Field"]
    field.tap()
    field.typeText("hello")
    field.typeText("\u{8}")
    expect("Draft hell")
    expect("Log a|")
    app.buttons["Enter"].tap()
    press("b")
    expect("Log a|b|")
    expect("Draft hell")
  }
}
