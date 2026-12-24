import XCTest

final class Observe: XCTestCase {
  @MainActor func testFullscreenKeys() {
    let app = XCUIApplication(bundleIdentifier: "org.exact.shortcuts")
    app.launch()
    let count = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Count '"))
      .firstMatch
    app.buttons["Study"].tap()
    app.typeKey(XCUIKeyboardKey.rightArrow, modifierFlags: [])
    XCTAssertEqual(count.label, "Count 1 Home 0")
    app.typeKey(XCUIKeyboardKey.rightArrow, modifierFlags: [])
    XCTAssertEqual(count.label, "Count 2 Home 0")
    app.buttons["Help"].tap()
    app.typeKey(XCUIKeyboardKey.rightArrow, modifierFlags: [])
    app.alerts.buttons["Done"].tap()
    XCTAssertEqual(count.label, "Count 2 Home 0")
    app.buttons["Edit"].tap()
    let answer = app.textFields["Answer"]
    answer.tap()
    answer.typeKey(XCUIKeyboardKey.rightArrow, modifierFlags: [])
    XCTAssertEqual(count.label, "Count 2 Home 0")
    app.buttons["Close"].tap()
    app.typeKey(XCUIKeyboardKey.rightArrow, modifierFlags: [])
    app.buttons["Study"].tap()
    XCTAssertEqual(count.label, "Count 2 Home 1")
    app.buttons["Close"].tap()
  }

  @MainActor func testFocusedShortcuts() {
    let app = XCUIApplication(bundleIdentifier: "org.exact.shortcuts")
    if #available(iOS 27, *) { XCUIDevice.shared.press(.home) }
    app.launch()
    XCTAssertTrue(app.navigationBars.buttons["Share"].exists)
    app.textFields["Editor"].tap()
    let status = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Share '"))
      .firstMatch
    func press(_ expected: String, _ message: String) {
      app.typeKey("s", modifierFlags: [.command, .shift])
      XCTAssertEqual(status.label, expected, message)
    }
    func checkMenu(_ expected: [String], activate: Bool = false) {
      guard #available(iOS 27, *) else { return }
      let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
      system.statusBars.staticTexts["Shortcuts"].tap()
      system.statusBars.buttons["Shortcuts"].tap()
      let rows = system.collectionViews.buttons
      XCTAssertTrue(rows.firstMatch.exists)
      let commands = rows.matching(
        NSPredicate(format: "label MATCHES %@", "(Share|Body|Popup)(,.*)?"))
      // SpringBoard appends the key to the label only when the menu shows the shortcut.
      let matches = commands.allElementsBoundByIndex
      XCTAssertEqual(matches.map(\.label), expected)
      if activate, let row = matches.first {
        row.tap()
        return
      }
      let outside = app.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.65))
      outside.tap()
      if system.statusBars.buttons["Shortcuts"].exists { outside.tap() }
    }
    press("Share 1 Body 0 Field 1", "missing header key command")
    if #available(iOS 27, *) {
      checkMenu(["Share, , s"], activate: true)
      XCTAssertEqual(status.label, "Share 2 Body 0 Field 1")
    }
    app.buttons["Use body"].tap()
    checkMenu(["Body, , s"])
    press("Share 0 Body 1 Field 2", "missing body key command")
    checkMenu([])
    press("Share 0 Body 1 Field 3", "disabled command fired")
    if #available(iOS 27, *) {
      app.buttons["Open sheet"].tap()
      XCTAssertTrue(app.buttons["Popup"].exists)
      // Find Next owns Command-G. It must leave the other menu shortcuts available.
      checkMenu(["Popup, , p"], activate: true)
      app.buttons["Dismiss"].tap()
      XCTAssertEqual(status.label, "Share 1 Body 1 Field 3")
      checkMenu([])
    }
  }

  @MainActor private func menu(_ title: String) -> [XCUIElement] {
    let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
    system.statusBars.staticTexts["Shortcuts"].tap()
    let titles = system.statusBars.buttons.allElementsBoundByIndex.map(\.label)
    XCTAssertEqual(titles.filter { $0.hasPrefix("Study") }, ["Study", "Study Tools"])
    system.statusBars.buttons[title].tap()
    return system.collectionViews.buttons.allElementsBoundByIndex
  }

  @MainActor func testPlacedCommands() {
    guard #available(iOS 27, *) else { return }
    let app = XCUIApplication(bundleIdentifier: "org.exact.shortcuts")
    XCUIDevice.shared.press(.home)
    app.launch()
    func choose(_ title: String, _ command: String, enabled: Bool = false) {
      let rows = menu(title)
      if title == "Study" {
        XCTAssertEqual(rows.map(\.label), ["Reveal", "Grade, , k", "Undo"])
        if rows.count == 3 {
          XCTAssertEqual(rows[1].isEnabled, enabled)
          XCTAssertGreaterThan(rows[2].frame.minY, rows[1].frame.maxY, "missing separator")
        }
      }
      let row = rows.first { $0.label == command }
      XCTAssertNotNil(row, "\(rows.map(\.label))")
      row?.tap()
    }
    choose("Study", "Reveal")
    XCTAssertTrue(app.staticTexts["Reveals 1"].exists)
    choose("File", "Another deck")
    XCTAssertTrue(app.staticTexts["Reveals 0"].waitForExistence(timeout: 10))
    // SpringBoard shows the app menu in the status bar on activation.
    XCUIDevice.shared.press(.home)
    app.activate()
    choose("Study", "Reveal")
    choose("Study", "Reveal", enabled: true)
    XCTAssertTrue(app.staticTexts["Reveals 2"].exists)
    app.typeKey("k", modifierFlags: [.command, .shift])
    XCTAssertTrue(app.staticTexts["Grades 1"].exists)
    app.typeKey("w", modifierFlags: .command)
    XCUIDevice.shared.press(.home)
    app.activate()
    XCTAssertTrue(app.staticTexts["Reveals 1"].waitForExistence(timeout: 10))
    XCTAssertTrue(app.staticTexts["Grades 0"].exists)
    choose("Study Tools", "Reset cards")
    XCTAssertTrue(app.staticTexts["Reveals 0"].exists)
  }

  @MainActor func testGradeByKey() { checkGrade(keyboard: true) }
  @MainActor func testGradeByMenu() { checkGrade(keyboard: false) }

  @MainActor private func checkGrade(keyboard: Bool) {
    guard #available(iOS 27, *) else { return }
    let app = XCUIApplication(bundleIdentifier: "org.exact.shortcuts")
    XCUIDevice.shared.press(.home)
    app.launch()
    let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
    func dismiss() {
      let outside = app.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.7))
      outside.tap()
      if system.statusBars.buttons["Shortcuts"].exists { outside.tap() }
    }
    func grade(_ enabled: Bool, count: Int) {
      let rows = menu("Study")
      XCTAssertEqual(rows.map(\.label), ["Reveal", "Grade, , k", "Undo"])
      guard rows.count == 3 else { return }
      XCTAssertEqual(rows[1].isEnabled, enabled)
      if keyboard {
        dismiss()
        app.typeKey("k", modifierFlags: [.command, .shift])
      } else {
        rows[1].tap()
        if !enabled && system.statusBars.buttons["Shortcuts"].exists { dismiss() }
      }
      XCTAssertTrue(app.staticTexts["Grades \(count)"].exists)
    }
    grade(false, count: 0)
    app.buttons["Reveal"].tap()
    let answer = menu("Study Tools").last
    XCTAssertEqual(answer?.label, "Hide answer")
    XCTAssertEqual(answer?.isSelected, true)
    dismiss()
    let commands = menu("Shortcuts")
    XCTAssertFalse(commands.contains { $0.label.hasPrefix("Grade") })
    dismiss()
    grade(true, count: 1)
    grade(false, count: 1)
    guard keyboard else { return }
    // Replace the owner with a button that requests Find Next's key.
    app.buttons["Use body"].tap()
    app.buttons["Reveal"].tap()
    app.typeKey("k", modifierFlags: [.command, .shift])
    menu("Edit").first { $0.label == "Find" }?.tap()
    XCTAssertTrue(system.collectionViews.buttons["Find Next, , g"].exists)
    dismiss()
    app.typeKey("g", modifierFlags: .command)
    XCTAssertTrue(app.staticTexts["Grades 1"].exists)
    let reserved = menu("Study")
    XCTAssertEqual(reserved.map(\.label), ["Reveal", "Grade"])
    reserved.last?.tap()
    XCTAssertTrue(app.staticTexts["Grades 2"].exists)
  }
}
