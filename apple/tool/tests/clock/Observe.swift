import XCTest

final class MutationClock: XCTestCase {
  func testMutationContinuation() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.skeleton.mutation-clock.development")
    app.launchArguments = ["--transport-origin", mutationOrigin]
    app.launch()
    XCTAssertTrue(app.staticTexts["No reply"].waitForExistence(timeout: 5))
    app.buttons["Send mutation"].tap()
    XCTAssertTrue(
      app.staticTexts["Reply settled"].waitForExistence(timeout: 8), "mutation reply did not settle"
    )
    XCTAssertTrue(
      app.staticTexts["Continued"].waitForExistence(timeout: 2),
      "timer-free mutation continuation did not fire after its reply")
  }
}

final class IdleClock: XCTestCase {
  func testDevelopmentTimeAdvances() {
    assertTimeAdvances("development")
  }

  func testReleaseTimeAdvances() {
    assertTimeAdvances("release")
  }

  private func assertTimeAdvances(_ flavor: String) {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.skeleton.idle-clock.\(flavor)")
    app.launch()
    XCTAssertTrue(app.staticTexts["Idle clock"].waitForExistence(timeout: 6))
    let time = app.staticTexts.matching(NSPredicate(format: "label CONTAINS ':'")).firstMatch
    XCTAssertTrue(time.waitForExistence(timeout: 3))
    let initial = time.label
    XCTAssertTrue(initial.contains(":"), "expected a formatted elapsed time, found \(initial)")
    let changed = XCTNSPredicateExpectation(
      predicate: NSPredicate(format: "label != %@", initial), object: time)
    XCTAssertEqual(
      XCTWaiter.wait(for: [changed], timeout: 4), .completed,
      "the idle timer-free \(flavor) product stayed at \(initial)")
    let settled = time.label
    XCTAssertTrue(settled.contains(":"), "expected a formatted elapsed time, found \(settled)")
    print("Idle clock \(flavor): \(initial) -> \(settled)")
  }
}

final class FrameHealth: XCTestCase {
  func testHiddenUpdates() throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.frame-health")
    app.launch()
    XCTAssertTrue(app.windows.firstMatch.waitForExistence(timeout: 6))
    let report = app.alerts["Frame Health"]
    XCTAssertFalse(report.exists)
    for action in ["Clear", "Copy Report"] {
      let content = try XCTUnwrap(app.windows.firstMatch.otherElements.allElementsBoundByIndex.last)
      content.tap(withNumberOfTaps: 1, numberOfTouches: 4)
      XCTAssertTrue(report.waitForExistence(timeout: 5))
      let result = report.staticTexts.matching(
        NSPredicate(format: "label CONTAINS 'UI updates'")
      ).firstMatch.label
      print("Hidden capture: \(result)")
      XCTAssertTrue(result.contains("late"))
      XCTAssertTrue(result.contains("Counting time"))
      XCTAssertFalse(result.contains("of 0 UI updates"))
      report.buttons[action].tap()
      XCTAssertTrue(report.waitForNonExistence(timeout: 5))
    }
  }
}

private final class ReportPresenter: UIViewController {
  var attempts = 0
  var shown: XCTestExpectation?

  override func present(
    _ controller: UIViewController, animated: Bool, completion: (() -> Void)? = nil
  ) {
    attempts += 1
    guard let shown else { return }
    super.present(controller, animated: false) { shown.fulfill() }
  }
}

extension FrameHealth {
  @MainActor func testInterruptedPresentation() async throws {
    let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
    let window = UIWindow(windowScene: scene)
    defer { window.windowScene = nil }
    let root = ReportPresenter()
    window.rootViewController = root
    window.makeKeyAndVisible()
    let tap = FrameHealthTap(window)
    window.addGestureRecognizer(tap)
    tap.showReport()
    tap.showReport()
    XCTAssertEqual(root.attempts, 2, "a refused report must allow another attempt")

    let next = FrameHealthTap(window)
    window.addGestureRecognizer(next)
    let shown = expectation(description: "report appeared")
    root.shown = shown
    next.showReport()
    await fulfillment(of: [shown], timeout: 3)
    let dismissed = expectation(description: "app dismissed report")
    root.dismiss(animated: false) { dismissed.fulfill() }
    await fulfillment(of: [dismissed], timeout: 3)
    XCTAssertNil(root.presentedViewController)
    root.shown = nil
    let before = root.attempts
    next.showReport()
    XCTAssertEqual(root.attempts, before + 1, "external dismissal must allow another report")
  }
}

final class FrameCounts: XCTestCase {
  func testReleaseReader() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.frame-counts")
    app.launch()
    let read = app.buttons["Read"]
    XCTAssertTrue(read.waitForExistence(timeout: 8))
    let label = app.staticTexts.matching(NSPredicate(format: "label CONTAINS ' late of '"))
      .firstMatch
    let idle = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Idle '")).firstMatch
    XCTAssertTrue(idle.waitForExistence(timeout: 8), app.debugDescription)
    print("Frame counts during a read and idle: \(idle.label)")
    XCTAssertEqual(idle.label, "Idle 0")
    let first = label.label
    print("Frame counts after 100 ms: \(first)")
    XCTAssertTrue(app.staticTexts["Added 1 of 1"].exists, app.debugDescription)
    read.tap()
    let changed = NSPredicate(format: "label != %@", first)
    let refresh = XCTNSPredicateExpectation(predicate: changed, object: label)
    XCTAssertEqual(XCTWaiter.wait(for: [refresh], timeout: 4), .completed)
    let refreshed = label.label
    print("Frame counts on refresh: \(refreshed)")
    XCUIDevice.shared.press(.home)
    XCTAssertTrue(
      app.wait(for: .runningBackground, timeout: 5) || app.state == .runningBackgroundSuspended)
    app.activate()
    XCTAssertTrue(read.waitForExistence(timeout: 5))
    XCTAssertNotEqual(label.label, refreshed)
    print("Frame counts on return: \(label.label)")
  }
  func testClearedReport() throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.frame-counts")
    app.launch()
    let label = app.staticTexts.matching(NSPredicate(format: "label CONTAINS ' late of '"))
      .firstMatch
    XCTAssertTrue(app.staticTexts["Idle 0"].waitForExistence(timeout: 8), app.debugDescription)
    let read = app.buttons["Read"]
    // Closing the report draws updates too. Start with more than those.
    for _ in 0..<12 { read.tap() }
    let counts = { label.label.split(separator: " ").compactMap { Int($0) } }
    let before = counts()
    let window = try XCTUnwrap(app.windows.firstMatch.otherElements.allElementsBoundByIndex.last)
    window.tap(withNumberOfTaps: 1, numberOfTouches: 4)
    let report = app.alerts["Frame Health"]
    XCTAssertTrue(report.waitForExistence(timeout: 5))
    report.buttons["Clear"].tap()
    XCTAssertTrue(report.waitForNonExistence(timeout: 5))
    read.tap()
    let changed = NSPredicate(format: "label != %@", "\(before[0]) late of \(before[1])")
    let refresh = XCTNSPredicateExpectation(predicate: changed, object: label)
    XCTAssertEqual(XCTWaiter.wait(for: [refresh], timeout: 4), .completed)
    let after = counts()
    print("Frame counts around a cleared report: \(before) -> \(after)")
    XCTAssertGreaterThanOrEqual(after[0], before[0])
    XCTAssertGreaterThan(after[1], before[1])
  }
}
