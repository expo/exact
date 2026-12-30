import UIKit

final class SceneHover: UIHoverGestureRecognizer {
  weak var host: SessionView?
  var entered = false
  var pressed: UInt32 = 0
}

extension SessionView {
  func resetRecycledHover(_ view: UIView) {
    for case let hover as SceneHover in view.gestureRecognizers ?? [] {
      drawHover(self, view, false)
      hover.entered = false
      hover.pressed = 0
      hover.isEnabled = false
      hover.isEnabled = true
    }
  }

  func updateHover(_ view: UIView, _ node: ExactSceneNode) {
    let existing = view.gestureRecognizers?.first { $0 is SceneHover }
    let look = snapshot.map { hasHoverLook($0, node.node) } ?? false
    if node.flags & SceneFlag.nativeHover == 0 && !look {
      if let existing {
        drawHover(self, view, false)
        view.removeGestureRecognizer(existing)
      }
    } else if existing == nil {
      let hover = SceneHover(target: self, action: #selector(hoverChanged(_:)))
      hover.host = self
      hover.cancelsTouchesInView = false
      view.addGestureRecognizer(hover)
    } else if let hover = existing as? SceneHover, hover.entered {
      drawHover(
        self, view,
        look && node.flags & SceneFlag.disabled == 0 && snapshot?.inert(node.node) == false)
    }
  }

  @objc private func hoverChanged(_ sample: SceneHover) {
    switch sample.state {
    case .began where !sample.entered:
      if let view = sample.view {
        let value = hoverEntry(view, view, sample, inlineBox(self, view, sample))
        sample.entered = deliverHover(view, entered: true, value)
      }
    case .ended, .cancelled:
      let entered = sample.entered
      sample.entered = false
      if entered, let view = sample.view {
        let value = hoverPointer(self, view, sample, inlineBox(self, view, sample), "")
        deliverHover(view, entered: false, value)
      }
    default:
      break
    }
  }

  @inline(__always) func hoverEntry(
    _ view: UIView, _ owner: UIView, _ sample: UIHoverGestureRecognizer, _ part: CGRect?
  ) -> String {
    let box = hoverBox(self, owner, sample, part)
    return hoverPointer(self, view, sample, part, box)
  }

  @discardableResult func deliverHover(_ view: UIView, entered: Bool, _ value: String = "") -> Bool
  {
    guard let id = UInt32(exactly: view.tag), views[id] === view,
      let snapshot, let node = snapshot.node(id)
    else { return false }
    let enabled = !snapshot.inert(id) && node.flags & SceneFlag.disabled == 0
    let look = hasHoverLook(snapshot, id)
    if look { drawHover(self, view, entered && enabled) }
    guard enabled else { return false }
    guard node.flags & SceneFlag.nativeHover != 0 else { return look }
    guard let target = snapshot.nativeTarget(id) else { return false }
    return nativeInput(target, entered ? .hoverenter : .hoverleave, value: value)
  }
}

// An app that reads the event's box links the concrete overload.
@MainActor @inline(__always) func hoverBox<T>(
  _: T, _: UIView, _: UIHoverGestureRecognizer, _: CGRect?
) -> String { "" }

// A leave needs the element's place only when a pointer reader is linked.
@MainActor @inline(__always) func hoverPointer<T>(
  _: T, _: UIView, _: UIHoverGestureRecognizer, _: @autoclosure () -> CGRect?, _ box: String
) -> String { box }

// A control inside a paragraph links the concrete overload.
@MainActor @inline(__always) private func inlineBox<T: UIView>(
  _: some UIView, _: T, _: UIGestureRecognizer
) -> CGRect? { nil }

private func hasHoverLook<T>(_: T, _: UInt32) -> Bool { false }
@MainActor private func drawHover<T>(_: T, _: UIView, _: Bool) {}

@MainActor func hoverTracking(
  _: SessionView, _ view: UIView, _ press: UInt32?
) -> (entered: Bool, pressed: UInt32) {
  guard let sample = view.gestureRecognizers?.first(where: { $0 is SceneHover }) as? SceneHover
  else { return (false, 0) }
  if let press { sample.pressed = press }
  return (sample.entered, sample.pressed)
}
