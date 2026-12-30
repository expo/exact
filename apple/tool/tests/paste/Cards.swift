import UIKit
import XCTest

@MainActor final class CardTests: XCTestCase {
  func testCards() throws {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    let board = UIPasteboard.general
    let log = app.staticTexts["log"]
    func wait(_ label: String, _ ready: () -> Bool) throws {
      let deadline = Date().addingTimeInterval(15)
      while !ready() {
        if Date() > deadline {
          XCTFail("\(label)\n\(app.debugDescription)")
          throw CocoaError(.userCancelled)
        }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func focus(_ list: String) {
      app.descendants(matching: .any)[list].coordinate(
        withNormalizedOffset: CGVector(dx: 0.5, dy: 0.9)
      ).tap()
    }

    try wait("cards") { log.exists }
    // The list has the focus when its Copy button becomes enabled.
    focus("source")
    app.buttons["unlock"].tap()
    app.typeKey(.rightArrow, modifierFlags: [])
    app.typeKey("c", modifierFlags: .command)
    focus("target")
    app.typeKey("v", modifierFlags: .command)
    try wait("typed cards") { log.label == "x-exact/card One:1 One = 1|x-exact/card Two:2 Two = 2" }
    // One tap on a circle or on the content of a row selects the row and focuses its list.
    for x in [22, 400] {
      func tapRow(_ list: String) {
        app.descendants(matching: .any)[list].coordinate(withNormalizedOffset: .zero)
          .withOffset(CGVector(dx: x, dy: 32)).tap()
      }
      for (chosen, copied) in [
        ("Two", "x-exact/card Two:2 Two = 2"),
        ("One,Two", "x-exact/card One:1 One = 1|x-exact/card Two:2 Two = 2"),
      ] {
        tapRow("source")
        try wait("chosen at \(x)") { app.staticTexts["chosen"].label == chosen }
        app.typeKey("c", modifierFlags: .command)
        tapRow("target")
        app.typeKey("v", modifierFlags: .command)
        try wait("cards from \(x)") { log.label == copied }
      }
    }
    board.string = "Notes"
    app.typeKey("v", modifierFlags: .command)
    try wait("replacement text") { log.label == "Notes" }

    let chosen = app.staticTexts["chosen"].label
    XCTAssertEqual(Set(chosen.split(separator: ",")), ["One", "Two"])
    let editor = app.textFields["editOne"]
    editor.tap()
    app.typeKey("a", modifierFlags: .command)
    app.typeKey("c", modifierFlags: .command)
    app.typeKey(.rightArrow, modifierFlags: [])
    app.typeKey("v", modifierFlags: .command)
    // Smart insert can put a space between the two words.
    try wait("field copy") {
      ["draft draft", "draftdraft"].contains(editor.value as? String ?? "")
    }
    app.typeKey("a", modifierFlags: .command)
    board.string = "Title"
    app.typeKey("v", modifierFlags: .command)
    try wait("field paste") { editor.value as? String == "Title" }
    XCTAssertEqual(log.label, "Notes")
    XCTAssertEqual(app.staticTexts["chosen"].label, chosen)
  }
}
