import XCTest

final class Observe: XCTestCase {
  // typeKey(.escape) inserts a character without sending the hardware press.
  @MainActor private func escape() throws {
    let device = XCUIDevice.shared
    let cls: AnyClass = try XCTUnwrap(NSClassFromString("XCDeviceEvent"))
    let create = NSSelectorFromString("deviceEventWithPage:usage:duration:")
    let send = NSSelectorFromString("performDeviceEvent:error:")
    typealias Make = @convention(c) (AnyClass, Selector, UInt32, UInt32, Double) -> AnyObject
    typealias Send =
      @convention(c) (XCUIDevice, Selector, AnyObject, UnsafeMutablePointer<NSError?>) -> Bool
    let make = try XCTUnwrap(class_getClassMethod(cls, create))
    let perform = try XCTUnwrap(class_getInstanceMethod(XCUIDevice.self, send))
    let event = unsafeBitCast(method_getImplementation(make), to: Make.self)(
      cls, create, 7, UInt32(UIKeyboardHIDUsage.keyboardEscape.rawValue), 0.09)
    var error: NSError?
    let sent = unsafeBitCast(method_getImplementation(perform), to: Send.self)(
      device, send, event, &error)
    XCTAssertTrue(sent, error?.localizedDescription ?? "Could not send Escape")
  }

  private func label(_ name: String, _ count: Int? = nil) -> String {
    var label = name + ", suggestions"
    if #unavailable(iOS 18) { label += count == nil ? ", collapsed" : ", expanded" }
    if let count { label += count == 1 ? ", 1 result" : ", \(count) results" }
    return label
  }

  @MainActor private func checkTapOnly() {
    let app = XCUIApplication(bundleIdentifier: "TAP_ID")
    app.launchArguments = ["--observe-status", "LOG_TOKEN"]
    app.launch()
    defer { app.terminate() }
    let field = app.textFields[label("Fruit", 1)]
    XCTAssertTrue(field.waitForExistence(timeout: 8), app.debugDescription)
    field.tap()
    XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5))
    app.textFields["Other"].tap()
    field.tap()
  }

  @MainActor func testCombobox() throws {
    checkTapOnly()
    let app = XCUIApplication(bundleIdentifier: "PALETTE_ID")
    app.launchArguments = ["--observe-status", "LOG_TOKEN"]
    app.launch()
    defer { app.terminate() }
    let field = app.textFields["query"]
    let keyboard = app.keyboards.firstMatch
    XCTAssertTrue(field.waitForExistence(timeout: 8), app.debugDescription)
    func check(_ results: Int, _ active: String?, _ text: String = "", line: UInt = #line) {
      XCTAssertEqual(field.label, label("Fruit", results == 0 ? nil : results), line: line)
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
    XCTAssertEqual(field.label, label("Fruit"))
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
    let palette = app.textFields[label("Command", 2)]
    XCTAssertTrue(palette.waitForExistence(timeout: 5), app.debugDescription)
    palette.tap()
    app.buttons["Remove"].tap()
    XCTAssertTrue(app.textFields[label("Command", 1)].exists, app.debugDescription)
    XCTAssertTrue(keyboard.keys.firstMatch.waitForExistence(timeout: 5))
    try escape()
    XCTAssertTrue(
      app.textFields[label("Command")].waitForExistence(timeout: 5), app.debugDescription)
    XCTAssertTrue(keyboard.keys.firstMatch.waitForExistence(timeout: 5))
    try escape()
    XCTAssertTrue(app.textFields[label("Fruit", 1)].waitForExistence(timeout: 5))
    XCTAssertTrue(keyboard.keys.firstMatch.waitForExistence(timeout: 5))
    XCTAssertEqual(field.value as? String, "Plum")
  }
}
