import XCTest

final class Observe: XCTestCase {
  /// The size UIKit gives the same button here, in the test's own process.
  @MainActor private func natural(_ title: String, _ size: String, width: CGFloat = 4096)
    -> CGSize
  {
    var config = UIButton.Configuration.plain()
    config.title = title
    let button = UIButton(configuration: config)
    button.traitOverrides.preferredContentSizeCategory = .init(
      rawValue: "UICTContentSizeCategory\(size)")
    button.updateTraitsIfNeeded()
    button.updateConfiguration()
    return button.sizeThatFits(CGSize(width: width, height: 4096))
  }

  @MainActor func testWrappedTitle() throws {
    let title = "Continue without an account"
    for size in ["L", "XXXL", "AccessibilityXL"] {
      let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
      app.launchArguments = [
        "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategory\(size)",
      ]
      app.launch()
      defer { app.terminate() }
      XCTAssertTrue(app.buttons["ltr"].waitForExistence(timeout: 10), app.debugDescription)
      /// Whether the whole title is inside the button.
      func holdsTitle(_ id: String) -> Bool {
        let (button, words) = (app.buttons[id], app.buttons[id].staticTexts.firstMatch)
        XCTAssertTrue(words.exists, "\(id) \(size)")
        print("WrappedTitle \(size) \(id) \(button.frame) \(words.frame)")
        return button.frame.insetBy(dx: 0, dy: -0.34).contains(words.frame)
      }
      for id in ["ltr", "rtl", "normal"] {
        let (button, narrow) = (app.buttons[id], natural(app.buttons[id].label, size, width: 160))
        XCTAssertTrue(holdsTitle(id), "\(id) \(size) cuts its title")
        XCTAssertEqual(button.frame.width, 160, accuracy: 0.34, "\(id) \(size)")
        XCTAssertGreaterThan(narrow.height, natural("Go on", size).height + 10)
        XCTAssertEqual(button.frame.height, narrow.height, accuracy: 2.5, "\(id) \(size)")
      }
      for id in ["prominent", "symbol"] {
        XCTAssertTrue(holdsTitle(id), "\(id) \(size) cuts its title")
        XCTAssertGreaterThan(app.buttons[id].frame.height, 50, "\(id) \(size)")
      }
      let line = app.buttons["short"].frame.height
      XCTAssertEqual(line, natural("Go on", size).height, accuracy: 2.5)
      for id in ["nowrap", "clamp"] {
        XCTAssertEqual(app.buttons[id].frame.height, line, accuracy: 0.34, "\(id) \(size)")
      }
      XCTAssertEqual(app.buttons["height"].frame.height, 34, accuracy: 0.34)
      XCTAssertFalse(holdsTitle("height"), "a title that is cut passes")
      if size == "L" {
        let wide = app.buttons["natural"].frame
        XCTAssertEqual(wide.height, line, accuracy: 0.34)
        XCTAssertGreaterThanOrEqual(wide.width, natural(title, size).width - 0.34)
      }
      let shot = XCTAttachment(screenshot: app.screenshot())
      shot.name = size
      shot.lifetime = .keepAlways
      add(shot)
      let first = app.buttons["ltr"]
      first.tap()
      XCTAssertTrue(first.wait(for: \.label, toEqual: "Go on", timeout: 5))
      XCTAssertEqual(first.frame.height, line, accuracy: 0.34, "\(size) kept the lines")
    }
  }
}
