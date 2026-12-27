import XCTest

final class Observe: XCTestCase {
  func testBackdrop() throws {
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    defer { app.terminate() }
    let outside = app.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.8))
    func sample(_ x: CGFloat = 0.9) throws -> [UInt8] {
      let image = try XCTUnwrap(XCUIScreen.main.screenshot().image.cgImage)
      let point = CGRect(
        x: floor(CGFloat(image.width) * x), y: CGFloat(image.height * 4 / 5), width: 1, height: 1)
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
    func checkTint(_ expected: Int) throws {
      for value in try sample().prefix(3) { XCTAssertEqual(Int(value), expected, accuracy: 1) }
    }
    func contrast() throws -> Int {
      try Int(sample(0.505)[0]) - Int(sample(0.495)[0])
    }
    app.buttons["Open"].firstMatch.tap()
    let change = app.buttons["Change"].firstMatch
    XCTAssertTrue(change.waitForExistence(timeout: 5))
    try checkTint(153)
    let sharp = try contrast()
    XCTAssertEqual(sharp, 153, accuracy: 1)
    change.tap()
    try checkTint(102)
    change.tap()
    try checkTint(153)
    outside.tap()
    XCTAssertTrue(change.waitForNonExistence(timeout: 5))
    app.buttons["Blur"].firstMatch.tap()
    let close = app.buttons["Close"].firstMatch
    XCTAssertTrue(close.waitForExistence(timeout: 5))
    XCTAssertEqual(app.buttons.count, 1, app.debugDescription)
    if UIAccessibility.isReduceTransparencyEnabled {
      XCTAssertEqual(try contrast(), sharp, accuracy: 1)
    } else {
      XCTAssertLessThan(try contrast(), sharp / 2)
    }
    outside.tap()
    XCTAssertTrue(close.waitForNonExistence(timeout: 5))
  }
}
