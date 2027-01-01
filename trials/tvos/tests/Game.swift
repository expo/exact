import XCTest

final class Game: XCTestCase {
  @MainActor
  func testRemote() async throws {
    continueAfterFailure = false
    let app = XCUIApplication()
    app.launchArguments = ["-frames"]
    app.launch()
    defer { app.terminate() }
    let reset = app.buttons["Reset game"]
    XCTAssertTrue(reset.waitForExistence(timeout: 15))
    let world = app.descendants(matching: .any)["frames"]
    func sample() throws -> [UInt64] {
      let value = try XCTUnwrap(world.value as? String)
      let counts = value.split(separator: " ").compactMap { UInt64($0) }
      print("World", value)
      return try XCTUnwrap(counts.count == 6 ? counts : nil)
    }
    XCTAssertTrue(world.waitForExistence(timeout: 12))
    XCTAssertEqual(world.frame, app.frame)
    XCTAssertTrue(reset.hasFocus)
    // ChronoBounce restores the previous run's score.
    XCUIRemote.shared.press(.select)
    XCTAssertTrue(app.staticTexts["Score 0   Shots 5"].waitForExistence(timeout: 5))
    XCUIRemote.shared.press(.right)
    XCTAssertTrue(app.buttons["Rewind game"].hasFocus)
    XCUIRemote.shared.press(.select)
    XCTAssertTrue(app.staticTexts["Score 50   Shots 5"].waitForExistence(timeout: 3))
    let before = try sample()
    XCTAssertEqual(Array(before.prefix(2)), [1920, 1080])
    XCTAssertGreaterThan(before[2], 0)
    XCTAssertEqual(before[5], 0)
    XCUIRemote.shared.press(.menu)
    XCTAssertTrue(app.wait(for: .runningBackground, timeout: 5))
    app.activate()
    XCTAssertTrue(reset.waitForExistence(timeout: 5))
    let after = try sample()
    XCTAssertGreaterThanOrEqual(after[3], before[2])
    XCTAssertEqual(after[3], after[4])
    XCTAssertGreaterThan(after[2], after[4])
  }
}
