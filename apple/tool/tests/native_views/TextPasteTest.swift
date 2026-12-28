import UIKit
import XCTest

@MainActor final class Observe: XCTestCase {
  private func drain() async {
    await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
  }

  func testPaste() async {
    continueAfterFailure = false
    let target = PasteTarget()
    var values = [String]()
    target.accept = { values.append($0) }
    let first = Delayed()
    let second = Delayed()
    let last = Delayed()
    target.paste(itemProviders: [first])
    target.paste(itemProviders: [second])
    XCTAssertTrue(first.progress.isCancelled)
    first.reply?("late" as NSString, nil)
    second.reply?("current" as NSString, nil)
    second.reply?("duplicate" as NSString, nil)
    await drain()
    target.paste(itemProviders: [last])
    target.cancel()
    XCTAssertTrue(last.progress.isCancelled)
    last.reply?("removed" as NSString, nil)
    await drain()
    XCTAssertEqual(values, ["current"])

    let board = UIPasteboard.general
    let url = "https://example.org/feed"
    board.string = " \(url) "
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer {
      app.terminate()
      board.items = []
    }
    let paste = app.buttons["Paste"]
    XCTAssertTrue(paste.waitForExistence(timeout: 10), app.debugDescription)
    XCTAssertTrue(paste.isEnabled)
    let enabled = paste.screenshot().pngRepresentation
    paste.tap()
    XCTAssertTrue(app.staticTexts["1 \(url)"].waitForExistence(timeout: 10), app.debugDescription)
    XCTAssertFalse(app.keyboards.firstMatch.exists)
    XCUIDevice.shared.press(.home)
    board.image = UIGraphicsImageRenderer(size: CGSize(width: 2, height: 2)).image { _ in }
    app.activate()
    // UIKit dims the control even when the accessibility element stays enabled.
    XCTAssertNotEqual(paste.screenshot().pngRepresentation, enabled)
    if paste.isEnabled { paste.tap() }
    XCTAssertTrue(app.staticTexts["1 \(url)"].exists)
    XCTAssertEqual(app.textFields["Feed URL"].value as? String, url)
  }
}

private final class Delayed: NSItemProvider, @unchecked Sendable {
  let progress = Progress(totalUnitCount: 1)
  var reply: (@Sendable (NSItemProviderReading?, Error?) -> Void)?

  override func canLoadObject(ofClass aClass: NSItemProviderReading.Type) -> Bool { true }

  override func loadObject(
    ofClass aClass: NSItemProviderReading.Type,
    completionHandler: @escaping @Sendable (NSItemProviderReading?, Error?) -> Void
  ) -> Progress {
    reply = completionHandler
    return progress
  }
}
