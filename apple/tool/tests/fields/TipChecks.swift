import UIKit

private final class TipPress: UIEvent {
  override var type: UIEvent.EventType { .touches }
}

/// Supply the pointer positions at the recognizer boundary. UIKit still hits
/// the mounted views, runs the delay, scrolls and delivers the button action.
@MainActor final class TipChecks {
  private weak var host: SessionView?
  private var failures: [String] = []

  init(_ host: SessionView) {
    self.host = host
    Task { await start() }
  }

  private func view(_ name: String) -> UIView? {
    host?.views.values.first { $0.accessibilityIdentifier == name }
  }

  private func wait(_ ready: () -> Bool) async -> Bool {
    let deadline = CACurrentMediaTime() + 5
    while !ready() {
      if CACurrentMediaTime() >= deadline { return false }
      try? await Task.sleep(nanoseconds: 50_000_000)
    }
    return true
  }

  private func finish(_ error: String? = nil) {
    if let error { failures.append(error) }
    let path = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("pointer-tips.json")
    try! JSONSerialization.data(withJSONObject: ["failures": failures]).write(
      to: path, options: .atomic)
  }

  private func start() async {
    guard await wait({ view("active")?.window != nil }) else {
      return finish("calendar did not open")
    }
    guard let window = host?.window, let day = view("active") as? UIControl,
      let empty = view("empty"), let next = view("next"),
      let fourteen = view("fourteen"), let fifteen = view("fifteen"),
      let week = view("week"), let row = view("row"), let round = view("round"),
      let hovered = view("hover"), let child = view("child"), let disabled = view("disabled"),
      let scroll = sequence(first: empty, next: \.superview).compactMap({ $0 as? UIScrollView })
        .first,
      let gestures = window.gestureRecognizers,
      let hover = gestures.first(where: {
        $0 is UIHoverGestureRecognizer && $0.delegate is PointerTips
      }),
      let reader = hover.delegate as? PointerTips,
      let press = gestures.first(where: { $0 is UIPanGestureRecognizer && $0.delegate === reader })
    else { return finish("missing days, scroller or pointer listener") }
    func check(_ ok: Bool, _ issue: String) {
      if !ok { failures.append(issue) }
    }
    func center(_ view: UIView) -> CGPoint {
      view.convert(CGPoint(x: view.bounds.midX, y: view.bounds.midY), to: window)
    }
    func tip() -> UILabel? {
      window.subviews.compactMap { $0.subviews.first as? UILabel }.first
    }
    let first = center(day)
    guard let parent = fifteen.superview else { return finish("missing parent") }
    check(view("plain") == nil && fourteen.superview === next, "wrong initial parents")
    check(
      hover.allowedTouchTypes == [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)],
      "touch shows a tip")
    check(
      day.accessibilityHint == "Opens details" && empty.accessibilityHint == nil, "spoken title")
    check(day.accessibilityUserInputLabels == ["May 12"], "lost spoken names")
    check(window.hitTest(center(empty), with: nil) !== empty, "empty day takes taps")
    let start = CACurrentMediaTime()
    reader.move(.began, to: first)
    check(tip() == nil, "no delay")
    weak var observation = reader.observations.first
    reader.move(.changed, to: CGPoint(x: first.x + 1, y: first.y))
    check(
      observation != nil && reader.observations.first === observation, "replaced scroll observer")
    guard await wait({ tip() != nil }) else { return finish("tip did not appear") }
    check(CACurrentMediaTime() - start >= 0.6, "tip too early")
    check(tip()?.text == "Tuesday, 12 May · 18 minutes", "wrong day")
    check(
      tip()?.superview?.accessibilityElementsHidden == true
        && tip()?.isAccessibilityElement == false, "second stop")
    check(tip()?.superview?.isUserInteractionEnabled == false, "tip blocks press")
    let original = tip()
    reader.move(.changed, to: CGPoint(x: first.x + 2, y: first.y))
    check(tip() === original, "replaced tip inside day")
    reader.move(.changed, to: center(empty))
    check(tip()?.text == "Wednesday, 13 May · No activity", "empty day")
    reader.move(.changed, to: center(next))
    check(tip()?.text == "Thursday", "passive box")
    reader.move(.changed, to: center(row))
    check(tip()?.text == "Saturday", "section hid titled row")
    week.isUserInteractionEnabled = false
    reader.move(.changed, to: center(row))
    check(tip()?.text == "Saturday", "passive section hid titled row")
    week.isUserInteractionEnabled = true
    for label in [round, hovered] {
      let corner = label.convert(CGPoint(x: 1, y: 1), to: window)
      check(reader.target(at: center(label)) != nil, "missed rounded label")
      check(
        reader.target(at: corner) == nil,
        "hit clipped corner of \(label.accessibilityIdentifier!)")
    }
    check(
      window.hitTest(center(child), with: nil)?.isDescendant(of: child) == true, "missing child hit"
    )
    check(reader.target(at: center(child)) == nil, "hit pointer-events none ancestor")
    check(reader.target(at: center(disabled)) == nil, "hit disabled label")
    reader.move(.ended, to: first)
    check(tip() == nil, "tip after leave")
    reader.move(.began, to: first)
    guard await wait({ tip() != nil }) else { return finish("tip did not appear") }
    scroll.contentOffset.y += 8
    check(tip() == nil, "tip after scroll")
    reader.move(.changed, to: center(day))
    guard await wait({ tip() != nil }) else { return finish("tip did not appear") }
    check(!reader.gestureRecognizer(press, shouldReceive: TipPress()), "stole press")
    check(tip() == nil, "tip after press")
    let position = center(fifteen)
    day.sendActions(for: .touchUpInside)
    guard await wait({ view("details") != nil }) else { return finish("details did not open") }
    let plain = view("plain")
    check(
      plain?.superview === parent && plain?.bounds.size == CGSize(width: 48, height: 48),
      "new title did not mount and frame the plain box")
    check(
      fifteen.superview === plain && center(fifteen) == position, "lost child on promotion")
    check(
      fourteen.superview === parent && view("next") == nil,
      "lost child when Thursday cleared")
    check(reader.target(at: position)?.0 == "Friday", "new title unreachable")
    check(reader.target(at: center(fourteen)) == nil, "cleared title")
    reader.move(.began, to: center(day))
    guard await wait({ tip() != nil }) else { return finish("tip did not appear") }
    reader.move(.changed, to: position)
    check(tip()?.text == "Friday", "new tip did not show")
    day.sendActions(for: .touchUpInside)
    guard await wait({ view("details") == nil }) else { return finish("details did not close") }
    check(
      view("plain") == nil && fifteen.superview === parent
        && center(fifteen) == position, "lost child on demotion")
    check(
      tip() == nil && reader.target(at: position) == nil, "retained tip after removal")
    check(
      reader.target(at: center(fourteen))?.0 == "Thursday", "lost Thursday on return")
    reader.close()
    check(hover.view == nil && press.view == nil, "listeners after close")
    // Reattach only the recognizer to exercise the retained reader after close.
    window.addGestureRecognizer(hover)
    reader.move(.began, to: center(day))
    check(!reader.observations.isEmpty, "no pending observer")
    NotificationCenter.default.post(
      name: UIScene.willDeactivateNotification, object: window.windowScene)
    check(!reader.observations.isEmpty, "closed listener received deactivation")
    NotificationCenter.default.post(
      name: UIScene.didActivateNotification, object: window.windowScene)
    reader.close()
    finish()
  }
}
