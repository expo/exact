extension Observe {
  func testTilt() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let motion = "MOTION_SETTING"
    XCTAssertTrue(app.staticTexts[motion].waitForExistence(timeout: 10), app.debugDescription)
    let button = app.buttons["Tap"]
    let rest = button.frame
    let start = CGPoint(x: app.frame.midX, y: rest.midY + 40)
    func travel(_ x: CGFloat) -> CGPoint { CGPoint(x: start.x + x, y: start.y) }

    let top = app.staticTexts["Presses 0"].frame.maxY
    let angle: CGFloat = motion == "Full" ? .pi / 3 : 0
    func project(_ y: CGFloat) -> CGFloat {
      top + y * cos(angle) / (1 - y * sin(angle) / 600)
    }

    func edges(_ sign: CGFloat) throws {
      let shot = XCUIScreen.main.screenshot()
      let scale = shot.image.scale
      let image = try XCTUnwrap(shot.image.cgImage)
      let width = image.width
      let height = image.height
      let ctx = try XCTUnwrap(
        CGContext(
          data: nil, width: width, height: height, bitsPerComponent: 8,
          bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
      ctx.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
      let bytes = try XCTUnwrap(ctx.data).assumingMemoryBound(to: UInt8.self)
      func red(_ x: Int, _ y: Int) -> Bool {
        let pixel = bytes + 4 * (width * y + x)
        return pixel[0] > 180 && pixel[1] < 80 && pixel[2] < 80
      }
      if sign == 0 {
        let x = Int((start.x - 90) * scale)
        let ys = (0..<height).filter { y in
          let pixel = bytes + 4 * (width * y + x)
          return pixel[0] < 40 && pixel[1] < 40 && pixel[2] > 210
        }
        XCTAssertEqual(CGFloat(try XCTUnwrap(ys.first)) / scale, project(100), accuracy: 2)
        XCTAssertEqual(CGFloat(try XCTUnwrap(ys.last)) / scale, project(140), accuracy: 2)
      }
      let mid = Int(start.y * scale)
      let xs = (0..<width).filter { red($0, mid) }
      let first = try XCTUnwrap(xs.first)
      let last = try XCTUnwrap(xs.last)
      XCTAssertEqual(CGFloat(last - first + 1) / scale, 307, accuracy: 4)
      XCTAssertEqual(CGFloat(last + first) / (2 * scale), start.x + sign * 20, accuracy: 6)
      func edge(_ x: Int) throws -> (CGFloat, CGFloat) {
        let ys = (0..<height).filter { red(x, $0) }
        return (CGFloat(try XCTUnwrap(ys.first)) / scale, CGFloat(ys.count) / scale)
      }
      let left = try edge(first + Int(8 * scale))
      let right = try edge(last - Int(8 * scale))
      let turn = motion == "Full" ? sign : 0
      print("UIKIT FIELD tilt \(motion) \(sign) left=\(left) right=\(right)")
      XCTAssertEqual(left.1, 160 + turn * 3.2, accuracy: 1)
      XCTAssertEqual(right.1, 160 - turn * 3.2, accuracy: 1)
      XCTAssertEqual(right.0 - left.0, turn * 5, accuracy: 1)
    }

    try edges(0)
    // Keep the first two poses on lift so a new touch can press the tilted child.
    for (sign, taps) in [(CGFloat(1), 1), (-1, 2)] {
      let end = travel(sign * 60)
      try touches([[(start, 0), (travel(32), 0.2), (end, 0.6), (end, 0.8)]])
      try edges(sign)
      let target = button.frame
      XCTAssertEqual(target.midX - rest.midX, sign * 20, accuracy: 4)
      let point = CGPoint(x: target.midX + sign * 20, y: target.midY)
      try touches([[(point, 0), (point, 0.1)]])
      XCTAssertTrue(
        app.staticTexts["Taps \(taps)"].waitForExistence(timeout: 4), app.debugDescription)
    }
    for (dx, result) in [(CGFloat(-60), "Released"), (110, "Cancelled")] {
      try touches([[(start, 0), (travel(dx), 0.4), (travel(dx), 0.7)]])
      XCTAssertTrue(app.staticTexts[result].waitForExistence(timeout: 4), app.debugDescription)
      try edges(0)
    }

    let count = app.buttons["Count"].frame
    let name = app.textFields["Name"].frame
    print("UIKIT FIELD hinge \(motion) top=\(top) count=\(count) name=\(name)")
    for frame in [count, name] {
      XCTAssertEqual(frame.minY, project(100), accuracy: 2)
      XCTAssertEqual(frame.maxY, project(160), accuracy: 2)
    }
    func press(_ x: CGFloat, _ y: CGFloat) throws {
      let point = CGPoint(x: x, y: project(y))
      try touches([[(point, 0), (point, 0.1)]])
    }
    // Touch the clipped part first. Only the visible part can increment the counter.
    try press(start.x - 60, 150)
    try press(start.x - 60, 120)
    XCTAssertTrue(app.staticTexts["Inside"].waitForExistence(timeout: 4), app.debugDescription)
    try press(start.x + 60, 120)
    XCTAssertTrue(app.staticTexts["Editing"].waitForExistence(timeout: 4), app.debugDescription)
    XCTAssertTrue(app.staticTexts["Presses 1"].exists, app.debugDescription)
  }
}
