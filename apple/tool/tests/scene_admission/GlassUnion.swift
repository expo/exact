import UIKit

/// Presses through the modes of `glass-union.contract`. Each step waits until the scene shows its
/// state, then checks which glass surrounds which buttons.
final class GlassUnionProbe {
  private(set) var step = 0
  private(set) var failure: String?
  private weak var pages: UIVisualEffectView?
  private weak var row: UIVisualEffectView?

  private static func surfaces(_ view: UIView) -> [UIVisualEffectView] {
    let own = (view as? UIVisualEffectView).flatMap { surface -> UIVisualEffectView? in
      if #available(iOS 26, *) { return surface.effect is UIGlassEffect ? surface : nil }
      return surface.effect is UIBlurEffect ? surface : nil
    }
    return (own.map { [$0] } ?? []) + view.subviews.flatMap(surfaces)
  }

  /// Whether the probe has ended.
  func advance(_ session: SessionView, _ window: UIWindow, _ control: (String) -> UIControl?)
    -> Bool
  {
    let names = ["Previous", "Next", "More", "First", "Last"]
    let found = names.map(control)
    guard let prev = found[0], let more = found[2], let last = found[4] else { return false }
    let (next, first) = (found[1], found[3])
    // What each step shows: whether Previous is enabled, whether Next is there, the direction and
    // whether the pair has a name. Then the button that it presses.
    let steps: [(Bool, Bool, Bool, Bool, UIControl?)] = [
      (false, true, false, true, next), (true, true, false, true, prev),
      (false, true, false, true, more), (false, false, false, true, more),
      (false, true, true, true, more), (false, true, true, false, more),
      (false, true, true, true, more), (false, true, false, true, nil),
    ]
    let (enabled, both, vertical, named, target) = steps[step]
    func frame(_ view: UIView) -> CGRect {
      view.convert(view.bounds, to: window)
    }
    guard prev.isEnabled == enabled, (next != nil) == both, (first == nil) == (step == 6),
      (abs(frame(prev).midY - frame(more).midY) > 1) == vertical
    else { return false }
    window.layoutIfNeeded()
    let all = GlassUnionProbe.surfaces(session)
    func around(_ button: UIControl) -> [UIVisualEffectView] {
      all.filter { button.isDescendant(of: $0) }
    }
    func fail(_ why: String) -> Bool {
      failure = "step \(step): \(why)"
      return true
    }
    let members = [prev, next].compactMap { $0 }
    let shared = around(prev).first
    // The scene can show a mode before the pair has joined or left.
    if (shared != nil) != named {
      waits += 1
      return waits < 120 ? false : fail("Previous has \(around(prev).count) shared glass views")
    }
    waits = 0
    if !named {
      guard let next, let middle = control("Middle"), let parent = more.superview else {
        return fail("missing sibling")
      }
      let expected: [UIView] = [prev, middle, next, more]
      guard parent.subviews.filter({ expected.contains($0) }) == expected else {
        return fail("buttons left their union out of paint order")
      }
    }
    if let shared {
      guard members.allSatisfy({ around($0) == [shared] }),
        members.allSatisfy({ GlassUnionProbe.surfaces($0).isEmpty })
      else { return fail("the pair does not have exactly one glass") }
      if #available(iOS 26, *) {
        guard
          members.allSatisfy({ ($0 as? UIButton)?.configuration?.baseForegroundColor == .label })
        else { return fail("a title is not in the ink of a glass button") }
        let active = members.contains { $0.isEnabled }
        guard (shared.effect as? UIGlassEffect)?.isInteractive == active
        else { return fail("wrong interaction of the glass") }
      } else if !shared.clipsToBounds
        || abs(shared.layer.cornerRadius - min(shared.bounds.width, shared.bounds.height) / 2) > 0.5
      {
        return fail("the blur does not form a capsule")
      }
      let union = members.map(frame).reduce(CGRect.null) { $0.union($1) }
      let shape = frame(shared)
      guard abs(shape.minX - union.minX) < 1, abs(shape.maxX - union.maxX) < 1,
        abs(shape.minY - union.minY) < 1, abs(shape.maxY - union.maxY) < 1
      else { return fail("the glass covers \(shape) and the buttons \(union)") }
      guard pages == nil || pages === shared else { return fail("the pair got a new glass") }
      pages = shared
      // Only a button that came or went moves the shape. The last step just turns the column.
      let moves = !(shared.layer.animationKeys() ?? []).isEmpty
      if [3, 4, 7].contains(step), moves != (step != 7) {
        return fail(moves ? "layout animated the glass" : "the glass jumped to its new size")
      }
    }
    guard around(more).isEmpty, let other = around(last).first, other !== shared,
      first.map({ around($0) == [other] }) ?? true, row == nil || row === other
    else { return fail("a button outside the pair joined it") }
    row = other
    let radius: CGFloat
    if #available(iOS 26, *) {
      radius = other.effectiveRadius(corner: .topLeft)
    } else {
      radius = other.layer.cornerRadius
    }
    guard abs(radius - (first == nil ? 22 : step == 4 ? 8 : 12)) < 0.5 else {
      return fail("the first button does not give the corners: \(radius)")
    }
    for button in members + [more] {
      let rect = frame(button)
      guard button.isAccessibilityElement, button.accessibilityTraits.contains(.button),
        button.accessibilityTraits.contains(.notEnabled) == !button.isEnabled
      else { return fail("VoiceOver lost a button") }
      let hit = window.hitTest(CGPoint(x: rect.midX, y: rect.midY), with: nil)
      guard button.isEnabled ? hit === button : !(hit is UIControl) || hit === button else {
        return fail("a touch reached \(String(describing: hit))")
      }
    }
    guard let target else {
      step += 1
      session.dispose()
      if !GlassUnionProbe.surfaces(session).isEmpty {
        return fail("a closed session kept its glass")
      }
      return true
    }
    target.isHighlighted = true
    guard (members + [more]).filter(\.isHighlighted) == [target] else {
      return fail("a press highlighted another button")
    }
    target.isHighlighted = false
    step += 1
    if !named { pages = nil }
    target.sendActions(for: .touchUpInside)
    return false
  }
  private var waits = 0
}
