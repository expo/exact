import XCTest

final class Observe: XCTestCase {
  func testBackdrop() throws {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    defer { app.terminate() }
    let outside = app.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.8))
    func capture() throws -> CGImage {
      try XCTUnwrap(XCUIScreen.main.screenshot().image.cgImage)
    }
    func sample(_ image: CGImage, _ x: CGFloat, _ y: CGFloat = 0.8) throws -> [UInt8] {
      let point = CGRect(
        x: floor(CGFloat(image.width) * x), y: floor(CGFloat(image.height) * y), width: 1, height: 1
      )
      let pixel = try XCTUnwrap(image.cropping(to: point))
      let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
      var bytes = [UInt8](repeating: 0, count: 4)
      let context = try XCTUnwrap(
        CGContext(
          data: &bytes, width: 1, height: 1, bitsPerComponent: 8,
          bytesPerRow: 4, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
      context.draw(pixel, in: CGRect(x: 0, y: 0, width: 1, height: 1))
      print("Backdrop pixel \(bytes)")
      return bytes
    }
    func contrast(_ image: CGImage) throws -> Int {
      try Int(sample(image, 0.505)[0]) - Int(sample(image, 0.495)[0])
    }
    app.buttons["Open"].firstMatch.tap()
    let change = app.buttons["Change"].firstMatch
    XCTAssertTrue(change.waitForExistence(timeout: 5))
    // Sample inside the panel's padding. A second tint above the card darkens it too.
    let button = change.frame
    let x = (button.minX - 8) / app.frame.width
    let y = button.midY / app.frame.height
    func check(_ image: CGImage, tint: Int, panel: Int) throws {
      for value in try sample(image, 0.9).prefix(3) {
        XCTAssertEqual(Int(value), tint, accuracy: 1)
      }
      for value in try sample(image, x, y).prefix(3) {
        XCTAssertEqual(Int(value), panel, accuracy: 1)
      }
    }
    let light = try capture()
    try check(light, tint: 153, panel: 238)
    let sharp = try contrast(light)
    XCTAssertEqual(sharp, 153, accuracy: 1)
    change.tap()
    try check(capture(), tint: 102, panel: 17)
    change.tap()
    try check(capture(), tint: 153, panel: 238)
    outside.tap()
    XCTAssertTrue(change.waitForNonExistence(timeout: 5))
    app.buttons["Board"].firstMatch.tap()
    let flip = app.buttons["Switch"].firstMatch
    XCTAssertTrue(flip.waitForExistence(timeout: 5))
    for style in [UIUserInterfaceStyle.light, .dark] {
      if style == .dark { flip.tap() }
      let traits = UIScreen.main.traitCollection.modifyingTraits { $0.userInterfaceStyle = style }
      let teal = UIColor.systemTeal.resolvedColor(with: traits).cgColor
      let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
      let expected = try XCTUnwrap(
        teal.converted(to: space, intent: .defaultIntent, options: nil)?.components)
      let actual = try sample(capture(), 0.9)
      for i in 0..<3 {
        XCTAssertEqual(Int(actual[i]), Int((expected[i] * 255).rounded()), accuracy: 1)
      }
    }
    outside.tap()
    XCTAssertTrue(flip.waitForNonExistence(timeout: 5))
    app.buttons["Grid"].firstMatch.tap()
    let grid = app.buttons["Flip"].firstMatch
    XCTAssertTrue(grid.waitForExistence(timeout: 5))
    for expected in [[0xaa, 0x33, 0x77], [0x11, 0x88, 0x44]] {
      let actual = try sample(capture(), 0.9)
      for i in 0..<3 { XCTAssertEqual(Int(actual[i]), expected[i], accuracy: 1) }
      grid.tap()
    }
    outside.tap()
    XCTAssertTrue(grid.waitForNonExistence(timeout: 5))
    app.buttons["Blur"].firstMatch.tap()
    let close = app.buttons["Close"].firstMatch
    XCTAssertTrue(close.waitForExistence(timeout: 5))
    XCTAssertEqual(app.buttons.count, 1, app.debugDescription)
    let blurred = try capture()
    // The dialog inherits the dark scheme of its wrapper. The light tint would leave the page white.
    XCTAssertLessThan(try sample(blurred, 0.9)[0], 160)
    if UIAccessibility.isReduceTransparencyEnabled {
      XCTAssertEqual(try contrast(blurred), sharp, accuracy: 1)
    } else {
      XCTAssertLessThan(try contrast(blurred), sharp / 2)
    }
    outside.tap()
    XCTAssertTrue(close.waitForNonExistence(timeout: 5))
  }
}
