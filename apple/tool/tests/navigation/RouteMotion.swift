import XCTest

final class Observe: XCTestCase {
  @MainActor func testRouteMotion() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let detail = app.buttons["Detail"]
    let close = app.buttons["Close"]
    XCTAssertTrue(detail.waitForExistence(timeout: 10))
    let edge = app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 2, dy: 500))
    func swipe(_ fraction: CGFloat) {
      edge.press(
        forDuration: 0.05,
        thenDragTo: edge.withOffset(CGVector(dx: app.frame.width * fraction, dy: 0)),
        withVelocity: .slow, thenHoldForDuration: 1)
    }
    for button in [detail, app.buttons["Camera"]] {
      try check(0, 255) { button.tap() }
      XCTAssertTrue(close.waitForExistence(timeout: 5))
      if button === detail {
        try check(255, 255, held: true) { swipe(0.45) }
        XCTAssertTrue(close.exists)
      }
      try check(255, 0) { close.tap() }
      XCTAssertTrue(detail.waitForExistence(timeout: 5))
    }
    for button in [detail, app.buttons["Plain"]] {
      button.tap()
      XCTAssertTrue(close.waitForExistence(timeout: 5))
      swipe(0.8)
      XCTAssertTrue(detail.waitForExistence(timeout: 5))
    }
  }

  private final class Capture {
    var shots: [XCUIScreenshot] = []
  }

  /// Red covers a green and blue page. The boundary stays under the centre of the screen.
  private func check(_ start: Int, _ end: Int, held: Bool = false, event: () -> Void) throws {
    let capture = Capture()
    let done = DispatchSemaphore(value: 0)
    let stopped = DispatchSemaphore(value: 0)
    DispatchQueue.global().async {
      repeat {
        capture.shots.append(XCUIScreen.main.screenshot())
      } while done.wait(timeout: .now()) == .timedOut && capture.shots.count < 100
      stopped.signal()
    }
    let first = XCUIScreen.main.screenshot()
    event()
    done.signal()
    guard stopped.wait(timeout: .now() + 20) == .success else {
      return XCTFail("screen recorder did not stop")
    }
    var frames = try ([first] + capture.shots).map(sample)
    // A press can return while the final frame is still being composited.
    let deadline = Date().addingTimeInterval(5)
    repeat {
      frames.append(try sample(XCUIScreen.main.screenshot()))
    } while frames.last?.0 != end && Date() < deadline
    print("UIKIT FIELD red and boundary \(frames)")
    XCTAssertEqual(frames.first?.0, start)
    XCTAssertEqual(frames.last?.0, end)
    XCTAssertGreaterThanOrEqual(
      frames.filter { (90...185).contains($0.0) && $0.1 }.count, held ? 3 : 1)
  }

  private func sample(_ shot: XCUIScreenshot) throws -> (Int, Bool) {
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: 100, height: 100, bitsPerComponent: 8,
        bytesPerRow: 400, space: XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB)),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    context.draw(try XCTUnwrap(shot.image.cgImage), in: CGRect(x: 0, y: 0, width: 100, height: 100))
    defer { withExtendedLifetime(context) {} }
    let p = try XCTUnwrap(context.data).assumingMemoryBound(to: UInt8.self)
    let left = 75 * 400 + 47 * 4
    let right = 75 * 400 + 53 * 4
    return (Int(p[left]), p[left + 1] > 40 && p[right + 2] > 40 && p[left] == p[right])
  }
}
