/// A screenshot decoded once, read by points of the screen.
private struct Pixels {
  let width: Double
  private let scale: Double
  private let row: Int
  private let bytes: [UInt8]

  init(_ shot: XCUIScreenshot) throws {
    let image = try XCTUnwrap(shot.image.cgImage)
    width = shot.image.size.width
    scale = Double(image.width) / width
    let row = image.width * 4
    var bytes = [UInt8](repeating: 0, count: row * image.height)
    try bytes.withUnsafeMutableBytes { memory in
      let context = try XCTUnwrap(
        CGContext(
          data: memory.baseAddress, width: image.width, height: image.height, bitsPerComponent: 8,
          bytesPerRow: row, space: CGColorSpaceCreateDeviceRGB(),
          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
      context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    }
    self.row = row
    self.bytes = bytes
  }

  subscript(x: Double, y: Double) -> [Int] {
    let at = Int(y * scale) * row + Int(x * scale) * 4
    return bytes[at..<at + 3].map(Int.init)
  }
}

extension Observe {
  /// A 360-point card follows the finger, and what moves with it is measured in pictures of the
  /// held touch. The card turns 4.5 degrees for each quarter of its width.
  func testCardTurns() throws { try turnCard(leans: true) }

  /// The same card with Reduce Motion on.
  func testCardStaysUpright() throws { try turnCard(leans: false) }

  private func turnCard(leans: Bool) throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let listen = app.buttons["Listen"]
    XCTAssertTrue(listen.waitForExistence(timeout: 10), app.debugDescription)
    listen.tap()
    XCTAssertTrue(app.staticTexts["Swipe the card. Listened: 1"].waitForExistence(timeout: 5))
    let button = listen.frame
    let title = app.staticTexts["serendipity"].frame
    let rest = CGRect(x: button.minX - 24, y: title.minY - 24, width: 360, height: 480)
    let start = CGPoint(x: button.midX, y: button.midY)
    for finger in [32.0, -32, 120, -75] {
      var picture: XCUIScreenshot?
      let taken = DispatchSemaphore(value: 0)
      DispatchQueue.global().asyncAfter(deadline: .now() + 3) {
        picture = XCUIScreen.main.screenshot()
        taken.signal()
      }
      // The swipe begins with sideways travel, and then the card goes both ways.
      let begun = CGPoint(x: start.x + finger / 2, y: start.y)
      let held = CGPoint(x: start.x + finger, y: start.y + 120)
      // No swipe commits. Short of the knee the finger lifts on the button that its drag has faded
      // out. Past it, which ends the press for good, the finger goes back first.
      let lift = abs(finger) < 90 ? held : start
      try touches([[(start, 0), (begun, 1), (held, 1.6), (held, 5), (lift, 5.5), (lift, 5.8)]])
      XCTAssertEqual(taken.wait(timeout: .now() + 5), .success)
      let result = app.staticTexts["result"].label
      XCTAssertEqual(result, "Swipe the card. Listened: 1", "after a drag by \(finger)")
      let shot = try XCTUnwrap(picture)
      let added = XCTAttachment(screenshot: shot)
      added.lifetime = .keepAlways
      add(added)
      let pixels = try Pixels(shot)
      let card = try measure(pixels, rest, right: finger > 0)
      print(
        "UIKIT FIELD card finger=\(finger) x=\(card.x) y=\(card.y) turn=\(card.turn) "
          + "lean=\(card.lean)")
      XCTAssertTrue(
        abs(finger) * 0.7 < abs(card.x) && abs(card.x) < abs(finger) + 2, "x \(card.x)")
      XCTAssertEqual(card.y, 120, accuracy: 14)
      XCTAssertEqual(card.turn, leans ? card.x / 20 : 0, accuracy: 0.25)
      // The near edge is the taller one, so the top edge leans away from a right angle.
      let lean = leans ? atan(card.x / 64 * .pi / 180 * 240 / 800) * 180 / .pi : 0
      XCTAssertEqual(card.lean, lean, accuracy: 0.2)

      /// The brightest value of a channel in a part of the card.
      func brightest(_ channel: Int, _ part: CGRect) -> Int {
        let angle = card.turn * .pi / 180
        var most = 0
        for dx in stride(from: part.minX - rest.midX, to: part.maxX - rest.midX, by: 1) {
          for dy in stride(from: part.minY - rest.midY, to: part.maxY - rest.midY, by: 1) {
            let at = CGPoint(
              x: rest.midX + card.x + dx * cos(angle) - dy * sin(angle),
              y: rest.midY + card.y + dx * sin(angle) + dy * cos(angle))
            guard at.x > 1, at.x < pixels.width - 1 else { continue }
            most = max(most, pixels[at.x, at.y][channel])
          }
        }
        return most
      }
      // A knee takes 90 points, and the button is gone after the first 18.
      XCTAssertLessThan(brightest(1, button.insetBy(dx: 2, dy: 2)), 0x3b, "the button shows")
      let part = CGFloat(min(abs(card.x) / 90, 1))
      for (label, wanted, channel, ends) in [
        ("Good", finger > 0 ? part : 0, 1, (0x35, 0xe2)),
        ("Again", finger < 0 ? part : 0, 0, (0x1d, 0xff)),
      ] {
        let place = app.staticTexts[label].frame
        // The labels leave the screen with a card that is far to the left.
        guard place.minX + card.x > 5 else { continue }
        let seen = brightest(channel, place)
        let opacity = CGFloat(seen - ends.0) / CGFloat(ends.1 - ends.0)
        XCTAssertEqual(opacity, wanted, accuracy: 0.08, "\(label) at \(card.x)")
      }
    }
    let home = XCTNSPredicateExpectation(
      predicate: NSPredicate { _, _ in
        abs(listen.frame.minX - button.minX) < 0.5 && abs(listen.frame.minY - button.minY) < 0.5
      }, object: nil)
    XCTAssertEqual(XCTWaiter.wait(for: [home], timeout: 5), .completed, "\(listen.frame)")
    listen.tap()
    XCTAssertTrue(app.staticTexts["Swipe the card. Listened: 2"].waitForExistence(timeout: 5))
    let end = CGPoint(x: start.x + 130, y: start.y)
    try touches([[(start, 0), (end, 0.5), (end, 0.7)]])
    XCTAssertTrue(app.staticTexts["Good. Listened: 2"].waitForExistence(timeout: 5))
  }

  /// Finds the edges of the card. Its travel is where its centre is, its turn that of the upright
  /// edge that is on screen, and its lean how much further the top edge turns.
  private func measure(_ shot: Pixels, _ rest: CGRect, right: Bool) throws -> (
    x: Double, y: Double, turn: Double, lean: Double
  ) {
    func covers(_ x: Double, _ y: Double) -> Bool {
      let dot = shot[x, y]
      return abs(dot[0] - 0x1d) < 40 && abs(dot[1] - 0x35) < 40 && abs(dot[2] - 0x57) < 40
    }
    let step = 1.0 / 3
    let screen = shot.width - 1
    func side(_ y: Double) throws -> Double {
      let places =
        right
        ? Array(stride(from: 1, to: screen, by: step))
        : Array(stride(from: screen, to: 1, by: -step))
      return try XCTUnwrap(places.first { covers($0, y) }, "no edge at \(y)")
    }
    func top(_ x: Double) throws -> Double {
      let places = stride(from: rest.minY + 60, to: rest.midY + 120, by: step)
      return try XCTUnwrap(places.first { covers(x, $0) }, "no top at \(x)")
    }
    let (high, low) = (rest.midY + 20, rest.midY + 220)
    let (a, b) = (try side(high), try side(low))
    let turn = atan((a - b) / (low - high))
    let (near, far) = right ? (a + 50, a + 200) : (a - 200, a - 50)
    let (c, d) = (try top(near), try top(far))
    let slope = atan((d - c) / (far - near))
    // The upright edge and the top edge meet at a corner, half the card from its centre.
    let out = right ? 1.0 : -1.0
    let (t, s) = (tan(turn), tan(slope))
    let cornerX = (a + t * high - t * (c - s * near)) / (1 + t * s)
    let cornerY = c + s * (cornerX - near)
    let x = cornerX + out * 180 * cos(turn) - 240 * sin(turn)
    let y = cornerY + out * 180 * sin(turn) + 240 * cos(turn)
    return (
      x - rest.midX, y - rest.midY, turn * 180 / .pi, (slope - turn) * 180 / .pi
    )
  }
}
