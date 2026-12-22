import XCTest

final class Observe: XCTestCase {
  func testListKeepsItsDrag() throws { try drive([]) }
  func testSeededListLosesItsDrag() throws { try drive(["--applier-seed", "css-snap"]) }

  private func drive(_ arguments: [String]) throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launchArguments = arguments
    app.launch()
    defer { app.terminate() }
    let up = CGVector(dx: 0, dy: -150)
    let cases = [
      ("paged", up, 360.0), ("snapped", up, 360), ("short", up, 360), ("resized", up, 300),
      ("diagonal", CGVector(dx: -120, dy: -120), 720),
      ("sideways", CGVector(dx: -150, dy: -40), 720),
    ]
    for (name, drag, page) in cases {
      let pager = app.scrollViews[name].firstMatch
      XCTAssertTrue(pager.waitForExistence(timeout: 8), "\(name) is missing")
      try interrupt(pager.frame, with: drag)
      let status = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "\(name):"))
      let settled = NSPredicate { _, _ in
        self.numbers(status.firstMatch.label).suffix(2) == [page, 1]
      }
      let arrival = XCTNSPredicateExpectation(predicate: settled, object: nil)
      let outcome = XCTWaiter.wait(for: [arrival], timeout: 8)
      let label = status.firstMatch.label
      let values = numbers(label)
      if name == "sideways" {
        XCTAssertEqual(values[1], 0, "a horizontal drag moved the list: \(label)")
      } else {
        XCTAssertGreaterThan(values[1], 0, "the list did not move: \(label)")
        XCTAssertTrue(values[0] > 0 && values[0] < 360, "the pager was at rest: \(label)")
      }
      XCTAssertEqual(outcome, .completed, "expected one end at \(page): \(label)")
    }
    // Every pager has been at rest since its own case, so a second end would show by now.
    for (name, _, _) in cases {
      let status = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "\(name):"))
      XCTAssertEqual(numbers(status.firstMatch.label).last, 1, "\(name) ended twice")
    }
  }

  private func numbers(_ label: String) -> [Double] {
    label.split { !"0123456789.-".contains($0) }.compactMap { Double($0) }
  }

  /// Flicks to the next page and starts `drag` 100 ms after the lift. One recorded event holds both
  /// touches because XCTest waits for the app to settle between separate gestures.
  private func interrupt(_ frame: CGRect, with drag: CGVector) throws {
    typealias Begin = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Unmanaged<AnyObject>
    typealias Move = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Void
    typealias Lift = @convention(c) (AnyObject, Selector, Double) -> Void
    typealias Record = @convention(c) (AnyObject, Selector, NSString, Int) -> Unmanaged<AnyObject>
    typealias Synthesize = @convention(c) (AnyObject, Selector, UnsafeMutableRawPointer?) -> Bool
    func method<T>(_ object: AnyObject, _ name: String, _: T.Type) throws -> (Selector, T) {
      let selector = NSSelectorFromString(name)
      return (selector, unsafeBitCast(try XCTUnwrap(object.method(for: selector)), to: T.self))
    }
    func allocate(_ name: String) throws -> AnyObject {
      let type = try XCTUnwrap(NSClassFromString(name)) as AnyObject
      return try XCTUnwrap(type.perform(NSSelectorFromString("alloc"))).takeUnretainedValue()
    }
    let blank = try allocate("XCSynthesizedEventRecord")
    let (named, record) = try method(blank, "initWithName:interfaceOrientation:", Record.self)
    let event = record(blank, named, "settling pager", 1).takeUnretainedValue()
    let start = CGPoint(x: frame.minX + frame.width * 0.8, y: frame.midY)
    var time = 0.0
    for (travel, duration) in [(CGVector(dx: -180, dy: 0), 0.1), (drag, 0.15)] {
      let raw = try allocate("XCPointerEventPath")
      let (touch, begin) = try method(raw, "initForTouchAtPoint:offset:", Begin.self)
      let path = begin(raw, touch, start, time).takeUnretainedValue()
      let (step, move) = try method(path, "moveToPoint:atOffset:", Move.self)
      for index in 1...10 {
        let part = Double(index) / 10
        move(
          path, step, CGPoint(x: start.x + travel.dx * part, y: start.y + travel.dy * part),
          time + duration * part)
      }
      let (end, lift) = try method(path, "liftUpAtOffset:", Lift.self)
      lift(path, end, time + duration)
      _ = event.perform(NSSelectorFromString("addPointerEventPath:"), with: path)
      time += duration + 0.1
    }
    let (send, synthesize) = try method(event, "synthesizeWithError:", Synthesize.self)
    XCTAssertTrue(synthesize(event, send, nil), "XCTest refused the touches")
  }
}
