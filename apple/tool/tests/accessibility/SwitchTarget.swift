import XCTest

final class Observe: XCTestCase {
  func testSwitchTarget() {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    defer { app.terminate() }
    let switches = ["Wi-Fi", "Above", "Below", "Close", "Passive"]
    guard app.switches["Wi-Fi"].waitForExistence(timeout: 5) else {
      return XCTFail(app.debugDescription)
    }
    func point(_ name: String, _ dy: CGFloat) -> XCUICoordinate {
      // VoiceOver reads a row that presses as one button, so its switch has no element.
      let frame = (switches.contains(name) ? app.switches[name] : app.buttons[name]).frame
      return app.coordinate(withNormalizedOffset: .zero)
        .withOffset(
          CGVector(dx: frame.midX - app.frame.minX, dy: frame.midY - app.frame.minY + dy))
    }
    var on = Set<String>()
    var count = 0
    func tap(_ name: String, _ dy: CGFloat, toggles: Bool, presses: Int = 0) {
      let label = "\(name) at \(dy)"
      point(name, dy).tap()
      if toggles { on.formSymmetricDifference([name]) }
      count += presses
      let state = "Count \(count), row \(on.contains("Row") ? "on" : "off")"
      XCTAssertTrue(app.staticTexts[state].waitForExistence(timeout: 5), label)
      for item in switches {
        XCTAssertEqual(
          app.switches[item].value as? String, on.contains(item) ? "1" : "0", "\(label): \(item)")
      }
    }
    // The switch presses once for a tap on its bounds and for one around them.
    for dy: CGFloat in [0, -20, 20] { tap("Wi-Fi", dy, toggles: true, presses: 1) }
    for dy: CGFloat in [-24, 24] { tap("Wi-Fi", dy, toggles: false) }
    // A long press that ends on the switch is no tap.
    let beside = point("Wi-Fi", -20)
    beside.press(forDuration: 2, thenDragTo: point("Wi-Fi", 0))
    tap("Wi-Fi", 0, toggles: true, presses: 1)
    // The knob still follows a finger.
    let knob = point("Above", 0)
    knob.press(forDuration: 0.1, thenDragTo: knob.withOffset(CGVector(dx: 40, dy: 0)))
    on.insert("Above")
    // Between two switches the nearer one answers.
    tap("Above", 16, toggles: true)
    tap("Below", -16, toggles: true)
    // A button that touches the switch keeps its own points. The free side still answers.
    tap("Close", -20, toggles: false, presses: 1)
    tap("Close", 20, toggles: true)
    // A switch without pointer events has no target.
    tap("Passive", -20, toggles: false)
    // A switch goes before the row that holds it, unless it is disabled.
    tap("Row", -20, toggles: true)
    tap("Locked row", -20, toggles: false, presses: 1)

    // A drag that starts beside the switch scrolls and leaves it alone.
    let before = app.switches["Wi-Fi"].frame.midY
    let start = point("Above", -20)
    start.press(forDuration: 0.25, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -95)))
    XCTAssertLessThan(app.switches["Wi-Fi"].frame.midY, before - 40)
    XCTAssertEqual(app.switches["Above"].value as? String, "0")
  }
}
