import XCTest

final class Observe: XCTestCase {
  @MainActor func testFind() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    defer { app.terminate() }
    let editor = app.textViews["Note"]
    XCTAssertTrue(editor.waitForExistence(timeout: 10), app.debugDescription)
    let note = "needle\n" + String(repeating: "row\n", count: 40) + "needle"
    func expect(_ value: String, searches: Int = 0, line: UInt = #line) {
      let count = app.staticTexts["Searches \(searches), length \(value.count)"]
      XCTAssertTrue(
        count.exists || count.waitForExistence(timeout: 5), app.debugDescription, line: line)
      XCTAssertEqual(editor.value as? String, value, line: line)
    }
    // On relaunch the simulator can drop the first chord.
    app.typeKey("j", modifierFlags: .command)
    editor.coordinate(withNormalizedOffset: CGVector(dx: 0.05, dy: 0.08)).tap()
    app.typeKey(.upArrow, modifierFlags: .command)
    app.typeKey("7", modifierFlags: [])
    let edited = "7" + note
    expect(edited)
    app.typeKey(.upArrow, modifierFlags: .command)
    app.typeKey("f", modifierFlags: .command)
    let query = app.searchFields.firstMatch
    XCTAssertTrue(query.waitForExistence(timeout: 5), app.debugDescription)
    app.typeText("needle")
    func match(_ position: Int, line: UInt = #line) {
      let label = app.staticTexts["\(position) of 2"]
      XCTAssertTrue(
        label.exists || label.waitForExistence(timeout: 5), app.debugDescription, line: line)
    }
    match(1)
    app.typeKey("g", modifierFlags: .command)
    match(2)
    app.typeKey("g", modifierFlags: [.command, .shift])
    match(1)
    app.typeKey("g", modifierFlags: .command)
    match(2)
    expect(edited)
    let scroll = editor.otherElements.matching(
      NSPredicate(format: "label BEGINSWITH 'Vertical scroll bar'")
    ).firstMatch
    XCTAssertEqual(scroll.value as? String, "100%")
    app.buttons["find.doneButton"].tap()
    XCTAssertTrue(query.waitForNonExistence(timeout: 5))
    app.typeText("q")
    expect(edited.dropLast(6) + "q")
    app.typeKey("z", modifierFlags: .command)
    expect(edited)
    app.typeKey("z", modifierFlags: .command)
    expect(note)
    app.typeKey("f", modifierFlags: .command)
    XCTAssertTrue(query.waitForExistence(timeout: 5))
    XCTAssertEqual(query.value as? String, "needle")
    app.buttons["find.doneButton"].tap()
    XCTAssertTrue(query.waitForNonExistence(timeout: 5))
    app.textFields["Collection"].tap()
    app.typeKey("f", modifierFlags: .command)
    expect(note, searches: 1)
  }
}
