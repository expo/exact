extension Observe {
  func testPhotoPan() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let result = app.staticTexts["result"]
    XCTAssertTrue(result.waitForExistence(timeout: 10), app.debugDescription)
    let photo = app.otherElements["photo"].frame
    try touches(
      [-1.0, 1.0].map { sign in
        let start = CGPoint(x: photo.midX + sign * 40, y: photo.midY)
        let end = CGPoint(x: photo.midX + sign * 90, y: photo.midY)
        return [(start, 0), (end, 0.3), (end, 0.4)]
      })
    XCTAssertTrue(result.wait(for: \.label, toEqual: "Centered", timeout: 5), app.debugDescription)
    app.terminate()
    app.launch()
    XCTAssertTrue(result.waitForExistence(timeout: 10))
    // The second drag must still hit the photo after the first moves it right.
    let start = CGPoint(x: 160, y: 400)
    let end = CGPoint(x: 280, y: 240)
    for (turn, label) in [(CGPoint(x: 280, y: 400), "Still"), (CGPoint(x: 160, y: 240), "Tracked")]
    {
      try touches([[(start, 0), (turn, 0.3), (end, 0.6), (end, 0.8)]])
      XCTAssertTrue(result.wait(for: \.label, toEqual: label, timeout: 5), app.debugDescription)
    }
    let sheet = app.otherElements["sheet"].frame
    XCTAssertEqual(sheet.height, 240, accuracy: 1)
    let top = CGPoint(x: sheet.midX, y: sheet.minY + 20)
    let bottom = CGPoint(x: top.x, y: top.y + 160)
    try touches([[(top, 0), (bottom, 1), (bottom, 1.2)]])
    XCTAssertEqual(app.otherElements["gap"].frame.height, 76, accuracy: 8)
  }

  func testDirections() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let row = app.staticTexts["Row"]
    let feed = app.staticTexts["Feed"]
    XCTAssertTrue(row.waitForExistence(timeout: 5), app.debugDescription)
    let x = row.frame.minX
    let start = CGPoint(x: 160, y: row.frame.midY)
    let left = CGPoint(x: 70, y: start.y)
    let right = CGPoint(x: 250, y: start.y)
    try touches([[(start, 0), (left, 0.2), (right, 0.5)]])
    XCTAssertTrue(app.staticTexts["Swipes 1"].waitForExistence(timeout: 5), app.debugDescription)
    XCTAssertEqual(row.frame.minX, x, accuracy: 1)
    try touches([[(start, 0), (right, 0.2), (right, 0.35)]])
    XCTAssertGreaterThan(row.frame.minX, x + 40)
    XCTAssertTrue(app.staticTexts["Swipes 1"].exists)
    let y = feed.frame.minY
    let low = CGPoint(x: 150, y: y)
    let high = CGPoint(x: 150, y: y - 100)
    try touches([[(low, 0), (high, 0.25), (high, 0.4)]])
    XCTAssertTrue(app.staticTexts["Settled"].waitForExistence(timeout: 5), app.debugDescription)
    let scrolled = feed.frame.minY
    XCTAssertLessThan(scrolled, y - 40)
    XCTAssertTrue(app.staticTexts["Free"].exists)
    try touches([[(high, 0), (low, 0.25)]])
    XCTAssertTrue(app.staticTexts["Kept"].waitForExistence(timeout: 5), app.debugDescription)
    XCTAssertEqual(feed.frame.minY, scrolled, accuracy: 1)

    let open = app.buttons["Open"]
    let button = CGPoint(x: open.frame.midX, y: open.frame.midY)
    let cover = CGPoint(x: button.x, y: button.y + 50)
    func slide(_ p: CGPoint) throws {
      let end = CGPoint(x: p.x + 180, y: p.y)
      try touches([[(p, 0), (end, 0.3), (end, 0.4)]])
    }
    let status = app.staticTexts["status"]
    try slide(button)
    XCTAssertEqual(status.label, "Idle")
    try slide(cover)
    XCTAssertEqual(status.label, "Idle")
    let disabled = CGPoint(x: button.x + 140, y: button.y)
    try slide(disabled)
    XCTAssertEqual(status.label, "Idle", "A drag on a disabled button reached the panel")
    open.tap()
    XCTAssertEqual(status.label, "Tapped")
    try slide(CGPoint(x: disabled.x, y: cover.y))
    XCTAssertEqual(status.label, "Tapped", "A drag on a disabled box reached the panel")
    try touches([[(cover, 0), (cover, 0.1)]])
    XCTAssertEqual(status.label, "Revealed", "The empty box still intercepts taps")
    try slide(button)
    XCTAssertEqual(status.label, "Released")
  }
}
