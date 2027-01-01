import XCTest

final class Observe: XCTestCase {
  @MainActor func testBoundVisibility() throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    defer { app.terminate() }
    let tip = app.staticTexts["Tooltip"]
    XCTAssertTrue(tip.waitForExistence(timeout: 5), app.debugDescription)
    let revealed = app.staticTexts["Revealed"]
    XCTAssertFalse(revealed.exists)
    let restored = app.staticTexts["Restored"]
    XCTAssertFalse(restored.exists)
    let front = app.buttons["Settings"]
    let stays = app.buttons["Stays"]
    let count = app.staticTexts["Count 0"]
    XCTAssertTrue(front.waitForExistence(timeout: 10), app.debugDescription)
    let frame = front.frame
    let neighbour = count.frame
    func pixel(_ frame: CGRect) throws -> [UInt8] {
      let image = XCUIScreen.main.screenshot().image
      let scale = image.scale
      let pixel = CGRect(x: (frame.minX + 8) * scale, y: frame.midY * scale, width: 1, height: 1)
      let dot = try XCTUnwrap(image.cgImage?.cropping(to: pixel))
      let context = try XCTUnwrap(
        CGContext(
          data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
          space: CGColorSpaceCreateDeviceRGB(),
          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
      context.draw(dot, in: CGRect(x: 0, y: 0, width: 1, height: 1))
      return withExtendedLifetime(context) {
        let rgb = context.data!.assumingMemoryBound(to: UInt8.self)
        return [rgb[0], rgb[1], rgb[2]]
      }
    }
    func panelIsRed() throws -> Bool {
      let rgb = try pixel(frame)
      return rgb[0] > 200 && rgb[1] < 80 && rgb[2] < 80
    }
    XCTAssertTrue(try panelIsRed())
    let point = app.coordinate(withNormalizedOffset: .zero)
      .withOffset(CGVector(dx: frame.midX, dy: frame.midY))
    point.tap()
    XCTAssertTrue(front.waitForNonExistence(timeout: 5), app.debugDescription)
    XCTAssertEqual(count.frame, neighbour)
    XCTAssertFalse(try panelIsRed())
    XCTAssertTrue(stays.isHittable)
    point.tap()
    XCTAssertTrue(app.staticTexts["Count 1"].waitForExistence(timeout: 5), app.debugDescription)
    XCTAssertFalse(front.exists)
    stays.tap()
    XCTAssertTrue(front.waitForExistence(timeout: 5))
    XCTAssertEqual(front.frame, frame)
    XCTAssertTrue(try panelIsRed())
    XCTAssertTrue(tip.waitForNonExistence(timeout: 10))
    XCTAssertTrue(revealed.waitForExistence(timeout: 5))
    XCTAssertTrue(restored.waitForExistence(timeout: 5))
    // The label is at least half red by the time Restored appears. A fade
    // that restarted when its layer appeared would still be transparent.
    let rgb = try pixel(revealed.frame)
    XCTAssertGreaterThan(Int(rgb[0]) - Int(rgb[1]), 70, "Revealed \(rgb)")
    app.buttons["Toggle"].tap()
    XCTAssertTrue(restored.waitForNonExistence(timeout: 5))
    print("BoundVisibility Settings \(frame), neighbour \(neighbour), Revealed \(rgb)")
  }
}
