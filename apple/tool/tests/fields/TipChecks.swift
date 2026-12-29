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
    wait({ self.view("active")?.window != nil }) { self.start() }
  }

  private func view(_ name: String) -> UIView? {
    host?.views.values.first { $0.accessibilityIdentifier == name }
  }

  private func wait(_ ready: @escaping () -> Bool, _ left: Int = 100, _ next: @escaping () -> Void)
  {
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
      if ready() { return next() }
      if left == 0 { return self.finish("timed out") }
      self.wait(ready, left - 1, next)
    }
  }

  private func finish(_ error: String? = nil) {
    if let error { failures.append(error) }
    let path = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("pointer-tips.json")
    try! JSONSerialization.data(withJSONObject: ["failures": failures]).write(
      to: path, options: .atomic)
  }

  private func start() {
    guard let window = host?.window, let day = view("active") as? UIControl,
      let empty = view("empty"), let next = view("next"),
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
    self.wait({ tip() != nil }) {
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
      reader.move(.ended, to: first)
      check(tip() == nil, "tip after leave")
      reader.move(.began, to: first)
      self.wait({ tip() != nil }) {
        scroll.contentOffset.y += 8
        check(tip() == nil, "tip after scroll")
        reader.move(.changed, to: center(day))
        self.wait({ tip() != nil }) {
          check(!reader.gestureRecognizer(press, shouldReceive: TipPress()), "stole press")
          check(tip() == nil, "tip after press")
          day.sendActions(for: .touchUpInside)
          self.wait({ self.view("details") != nil }) {
            reader.move(.began, to: center(day))
            self.wait({ tip() != nil }) {
              reader.move(.changed, to: center(next))
              check(tip() == nil, "cleared title")
              self.finish()
            }
          }
        }
      }
    }
  }
}
