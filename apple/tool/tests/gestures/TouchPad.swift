extension Observe {
  /// An element keeps a finger that its `touch-action` leaves to it. The page scrolls with the rest.
  func testTouchPad() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let log = app.staticTexts["log"]
    let top = app.staticTexts["top"]
    XCTAssertTrue(top.waitForExistence(timeout: 10), app.debugDescription)
    let rest = top.frame.minY
    func drag(_ id: String, _ dx: CGFloat, _ dy: CGFloat) throws {
      let box = app.descendants(matching: .any)[id].frame
      let start = CGPoint(x: box.midX - dx / 2, y: box.midY - dy / 2)
      let end = CGPoint(x: start.x + dx, y: start.y + dy)
      try touches([[(start, 0), (end, 0.5), (end, 0.6)]])
    }
    func expect(_ id: String, _ dx: CGFloat, _ dy: CGFloat, _ result: String) throws {
      try drag(id, dx, dy)
      let match = NSPredicate(format: "label == %@", "\(id) \(result)")
      let heard = XCTNSPredicateExpectation(predicate: match, object: log)
      if XCTWaiter.wait(for: [heard], timeout: 5) != .completed {
        XCTFail("\(id) by \(dx), \(dy): \(log.label), not \(result)")
      }
    }
    for id in ["alone", "none"] {
      try expect(id, 120, 0, "up moved")
      try expect(id, 0, -100, "up moved")
      try expect(id, 90, 90, "up moved")
    }
    try expect("pan-y", 120, 0, "up moved")
    try expect("pan-x", 0, -100, "up moved")
    XCTAssertEqual(top.frame.minY, rest, accuracy: 1, "A drag that a pad keeps scrolled the page")
    try expect("pan-y", 0, -100, "cancel still")
    XCTAssertLessThan(top.frame.minY, rest - 40)
    try drag("pan-y", 0, 100)
    try drag("top", 0, -60)
    XCTAssertLessThan(top.frame.minY, rest - 20, "The page does not scroll beside the pads")
  }
}
