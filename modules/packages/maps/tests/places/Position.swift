import XCTest

final class Observe: XCTestCase {
  func testPosition() {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }
    let dot = app.descendants(matching: .any).matching(
      NSPredicate(format: "label ==[c] 'My location'")
    ).firstMatch
    XCTAssertTrue(dot.waitForExistence(timeout: 15))
    let start = dot.frame.midX
    func waitForX(_ expected: CGFloat) {
      let moved = NSPredicate { _, _ in abs(dot.frame.midX - expected) < 4 }
      expectation(for: moved, evaluatedWith: dot)
      waitForExpectations(timeout: 10)
    }
    app.buttons["Move east"].tap()
    waitForX(start + 512 * 4096 * 0.02 / 360)
    app.buttons["Recenter"].tap()
    waitForX(start)

    // The cone tints the map toward the heading.
    func pixel(_ x: CGFloat, _ y: CGFloat) -> [CGFloat] {
      let image = app.screenshot().image
      let at = CGPoint(x: dot.frame.midX + x, y: dot.frame.midY + y)
      let format = UIGraphicsImageRendererFormat()
      format.scale = 1
      format.preferredRange = .standard
      // The mean of 8 points by 8 hides the labels of the map.
      let small = UIGraphicsImageRenderer(size: CGSize(width: 1, height: 1), format: format).image {
        $0.cgContext.interpolationQuality = .high
        $0.cgContext.scaleBy(x: 1 / 8, y: 1 / 8)
        image.draw(at: CGPoint(x: 4 - at.x, y: 4 - at.y))
      }
      let bytes = small.cgImage!.dataProvider!.data! as Data
      return bytes.prefix(3).map { CGFloat($0) }
    }
    func distance(_ a: [CGFloat], _ b: [CGFloat]) -> CGFloat {
      zip(a, b).map { abs($0 - $1) }.reduce(0, +)
    }
    let east = pixel(24, 0)
    let north = pixel(0, -24)
    app.buttons["Face north"].tap()
    let turned = NSPredicate { _, _ in
      distance(pixel(24, 0), east) > 40 && distance(pixel(0, -24), north) > 40
    }
    expectation(for: turned, evaluatedWith: dot)
    waitForExpectations(timeout: 15)
  }
}
