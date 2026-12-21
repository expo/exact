import UIKit

@MainActor
final class LayoutPan: ScrollPolicyPan {
  enum Sample {
    case move(CGPoint)
    case release(CGPoint)
    case cancel
  }

  private var deliver: ((Sample) -> Void)?
  private var previous: CGPoint?

  init(deliver: @escaping (Sample) -> Void) {
    self.deliver = deliver
    super.init(target: nil, action: nil)
    #if !os(tvOS)
      maximumNumberOfTouches = 1
    #endif
    addTarget(self, action: #selector(changed))
  }

  override func clearContact() {
    super.clearContact()
    previous = nil
  }

  override func retire() {
    deliver = nil
    super.retire()
  }

  @objc func changed() {
    // Translation omits the distance travelled before UIKit recognized the pan.
    let point = contact == nil ? translation(in: nil) : location(in: nil)
    track(state, translation: point, velocity: velocity(in: nil))
  }

  // Window points stay stable when the handler moves the view under the finger.
  func track(_ phase: UIGestureRecognizer.State, translation point: CGPoint, velocity: CGPoint) {
    if phase == .began { previous = contact ?? .zero }
    guard let last = previous else { return }
    let cancelled = phase == .cancelled || phase == .failed
    let finished = cancelled || phase == .ended
    previous = finished ? nil : point
    if !cancelled && point != last {
      deliver?(.move(CGPoint(x: point.x - last.x, y: point.y - last.y)))
    }
    if cancelled && policy & 16 != 0 {
      deliver?(.cancel)
    } else if finished && policy & 8 != 0 {
      deliver?(.release(cancelled ? .zero : velocity))
    }
  }

  override func accepts(_ direction: CGPoint) -> Bool {
    if policy & 3 == 0 { return layoutPanCanBegin(direction, at: touchedView, within: view) }
    return super.accepts(direction)
  }

  func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer, shouldRequireFailureOf other: UIGestureRecognizer
  ) -> Bool {
    if other is UIScreenEdgePanGestureRecognizer { return true }
    guard let child = other as? LayoutPan,
      let parent = view, let descendant = child.view
    else { return false }
    return descendant !== parent && descendant.isDescendant(of: parent)
  }

  override func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer,
    shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
  ) -> Bool {
    !canPrevent(other)
      && !(other is LayoutPan || other is UIScreenEdgePanGestureRecognizer)
  }
}
