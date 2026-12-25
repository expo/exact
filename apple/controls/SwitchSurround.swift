import UIKit

extension SceneSwitch {
  func addSurround() {
    let surround = SwitchSurround()
    surround.addGestureRecognizer(
      UITapGestureRecognizer(target: self, action: #selector(tappedBeside)))
    addSubview(surround)
  }

  @objc private func tappedBeside() {
    setOn(!isOn, animated: true)
    sendActions(for: .valueChanged)
    sendActions(for: .touchUpInside)
  }

  /// The distance from the centre to a point in the target, which is at least 44 points each way
  /// (https://developer.apple.com/design/human-interface-guidelines/accessibility#Mobility).
  fileprivate func reach(_ point: CGPoint) -> CGFloat? {
    let target = bounds.insetBy(
      dx: min(0, (bounds.width - 44) / 2), dy: min(0, (bounds.height - 44) / 2))
    guard target.contains(point), isEnabled, cssCanReceive(self) else { return nil }
    return hypot(point.x - bounds.midX, point.y - bounds.midY)
  }
}

/// Takes the taps around a switch, because UIKit's own gesture ignores a touch that starts off
/// the bounds. This is no control, so a scroll view can still take a drag that starts here.
private final class SwitchSurround: UIView {
  /// The switch goes before a row or a label that holds it. Anything else at the point keeps the
  /// tap, and between two switches the nearer one takes it. A walk without an event asks what
  /// lies at a point, so it does not count this view.
  override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
    guard event != nil, let window, let toggle = superview as? SceneSwitch, let host = toggle.host
    else { return false }
    let own = convert(point, to: toggle)
    guard !toggle.bounds.contains(own), let distance = toggle.reach(own) else { return false }
    for case let other as SceneSwitch in host.views.values where other.window === window {
      if let nearer = other.reach(convert(point, to: other)), nearer < distance { return false }
    }
    let hit = window.hitTest(convert(point, to: nil), with: nil)
    return hit.map(isDescendant) ?? true
  }
}
