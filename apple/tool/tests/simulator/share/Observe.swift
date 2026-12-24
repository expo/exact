import XCTest

final class Observe: XCTestCase {
  @MainActor func testReceiveText() throws {
    continueAfterFailure = false
    let sender = XCUIApplication(bundleIdentifier: "com.example.sender")
    let league = XCUIApplication(bundleIdentifier: "com.example.league")
    func expect(_ element: XCUIElement, present: Bool = true) {
      let deadline = Date().addingTimeInterval(20)
      while element.exists != present && Date() < deadline {
        RunLoop.main.run(until: Date().addingTimeInterval(0.08))
      }
      XCTAssertEqual(element.exists, present)
    }
    let send = sender.buttons["Share score"].firstMatch
    let target = sender.cells["League"].firstMatch
    let score = league.staticTexts["Puzzle 0:39 + 5% & #place café"].firstMatch
    for (button, title, line) in [
      ("Share invalid", "Can't accept share", "That isn't a puzzle result."),
      ("Share practice", "✓", "Practice time: 39 seconds"),
    ] {
      sender.launch()
      let source = sender.buttons[button].firstMatch
      expect(source)
      source.tap()
      expect(target)
      target.tap()
      expect(sender.staticTexts[title].firstMatch)
      let result = sender.staticTexts[line].firstMatch
      expect(result)
      sender.buttons["OK"].firstMatch.tap()
      expect(result, present: false)
      if button == "Share practice" { expect(target, present: false) }
      XCTAssertEqual(sender.state, .runningForeground)
      XCTAssertEqual(league.state, .notRunning)
    }
    for cold in [true, false] {
      sender.launch()
      expect(send)
      send.tap()
      expect(target)
      target.tap()
      expect(target, present: false)
      XCTAssertEqual(sender.state, .runningForeground)
      if cold {
        XCTAssertEqual(league.state, .notRunning)
        league.launch()
      } else {
        league.activate()
      }
      expect(score)
      league.launch()
      expect(league.staticTexts["Home"].firstMatch)
    }
  }
}
