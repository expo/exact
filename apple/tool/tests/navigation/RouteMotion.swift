import XCTest

final class Observe: XCTestCase {
  @MainActor private func swipe(
    _ app: XCUIApplication, _ fraction: CGFloat, from start: XCUICoordinate? = nil
  ) {
    let edge = app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 2, dy: 500))
    let origin = start ?? edge
    origin.press(
      forDuration: 0.05,
      thenDragTo: origin.withOffset(CGVector(dx: app.frame.width * fraction, dy: 0)),
      withVelocity: .slow, thenHoldForDuration: 1)
  }

  @MainActor func testRouteMotion() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let detail = app.buttons["Detail"]
    let close = app.buttons["Close"]
    XCTAssertTrue(detail.waitForExistence(timeout: 10))
    for button in [detail, app.buttons["Camera"]] {
      try check(0, 255) { button.tap() }
      XCTAssertTrue(close.waitForExistence(timeout: 5))
      if button === detail {
        try check(255, 255, held: true) { swipe(app, 0.45) }
        XCTAssertTrue(close.exists)
      }
      try check(255, 0) { close.tap() }
      XCTAssertTrue(detail.waitForExistence(timeout: 5))
    }
    app.buttons["Camera"].tap()
    app.buttons["Preview"].tap()
    try check(255, 0, cut: true) { app.buttons["Dismiss"].tap() }
    app.buttons["Sheet"].tap()
    try check(0, 255, slide: true) { app.buttons["Inside"].tap() }
    close.tap()
    app.buttons["Done"].tap()
    detail.tap()
    let middle = app.coordinate(withNormalizedOffset: CGVector(dx: 0.4, dy: 0.5))
    try check(255, 255, still: true) { swipe(app, 0.35, from: middle) }
    XCTAssertTrue(close.exists)
    app.buttons["Lock"].tap()
    swipe(app, 0.8)
    XCTAssertTrue(close.exists, "disabled Back allowed an edge swipe")
    close.tap()

    for change in ["Cut", "Remove"] {
      detail.tap()
      app.buttons[change].tap()
      try check(255, 0, cut: change == "Cut", slide: change == "Remove") { close.tap() }
      XCTAssertTrue(detail.waitForExistence(timeout: 5))
    }
    let turn = try record { app.buttons["Turn"].tap() }
    XCTAssertTrue(turn.contains { $0.turned }, "expected a horizontal red strip centred at 70%")
    try check(255, 0, cut: true) { close.tap() }
    for button in [detail, app.buttons["Plain"], app.buttons["Turn"]] {
      button.tap()
      XCTAssertTrue(close.waitForExistence(timeout: 5))
      swipe(app, 0.8)
      XCTAssertTrue(detail.waitForExistence(timeout: 5))
    }
  }

  @MainActor func testReducedRouteMotion() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let camera = app.buttons["Camera"]
    XCTAssertTrue(camera.waitForExistence(timeout: 10))
    try check(0, 255, cut: true) { camera.tap() }
    try check(255, 0, cut: true) { app.buttons["Close"].tap() }
    app.buttons["Detail"].tap()
    XCTAssertTrue(app.buttons["Close"].waitForExistence(timeout: 5))
    try check(255, 0, cut: true) { swipe(app, 0.8) }
    XCTAssertTrue(camera.waitForExistence(timeout: 5))
  }

  private struct Frame {
    let red: Int
    let boundary, turned, sliding, flying: Bool
  }

  private final class Capture {
    var shots: [XCUIScreenshot] = []
  }

  private func record(_ event: () -> Void) throws -> [Frame] {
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
      XCTFail("screen recorder did not stop")
      return []
    }
    return try ([first] + capture.shots).map(sample)
  }

  /// Red covers a green and blue page. The boundary stays under the centre of the screen.
  private func check(
    _ start: Int, _ end: Int, held: Bool = false, still: Bool = false,
    cut: Bool = false, slide: Bool = false, event: () -> Void
  ) throws {
    var frames = try record(event)
    let deadline = Date().addingTimeInterval(5)
    repeat {
      frames.append(try sample(XCUIScreen.main.screenshot()))
    } while frames.last?.red != end && Date() < deadline
    print("UIKIT FIELD red \(frames.map(\.red))")
    XCTAssertEqual(frames.first?.red, start)
    XCTAssertEqual(frames.last?.red, end)
    if still {
      XCTAssertTrue(frames.allSatisfy { $0.red == start })
    } else if slide {
      XCTAssertTrue(frames.contains { $0.sliding }, "expected the platform pop")
    } else if cut {
      XCTAssertFalse(frames.contains { (20...235).contains($0.red) || $0.sliding })
    } else {
      let middle = frames.filter { (90...185).contains($0.red) && $0.boundary }
      XCTAssertGreaterThanOrEqual(middle.count, held ? 3 : 1)
      if held { XCTAssertTrue(middle.contains { $0.flying }, "one opaque shared mark") }
    }
  }

  private func sample(_ shot: XCUIScreenshot) throws -> Frame {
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
    func red(_ x: Int, _ y: Int) -> Bool {
      let i = y * 400 + x * 4
      return p[i] > 240 && p[i + 1] < 15 && p[i + 2] < 15
    }
    // A 30% page rotated 90 degrees spans about 65% by 14% of the portrait screen.
    let turned =
      red(42, 50) && red(91, 50) && !red(31, 50)
      && !red(70, 40) && !red(70, 60)
    // The shared mark crosses the safe-area boundary as UIKit changes the bar.
    var mark = Set<Int>()
    for y in 45...65 {
      for x in 0..<100 {
        let i = y * 400 + x * 4
        if p[i] > 235 && p[i + 1] > 235 && p[i + 2] < 20 { mark.insert(x) }
      }
    }
    return Frame(
      red: Int(p[left]), boundary: p[left + 1] > 40 && p[right + 2] > 40 && p[left] == p[right],
      turned: turned, sliding: !red(15, 75) && red(85, 75),
      flying: (8...12).contains(mark.count) && (30...55).contains(mark.min() ?? 0))
  }
}
