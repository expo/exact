import UIKit

// Observe the touch before the pan threshold. Never recognize, delay a
// control's action or compete with the pan of an enclosing pager.
private final class TrackingTouch: UIGestureRecognizer {
  override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
  override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
    (view as? GeometryScroll)?.requestSample()
  }

  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
    (view as? GeometryScroll)?.requestSample()
    if numberOfTouches <= touches.count { state = .failed }
  }

  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
    state = .failed
    (view as? GeometryScroll)?.requestSample()
  }
}

@MainActor private func observeTracking(_ port: GeometryScroll) {
  let current = port.gestureRecognizers?.first { $0 is TrackingTouch }
  if port.geometryFields & 128 == 0 {
    if let current { port.removeGestureRecognizer(current) }
  } else if current == nil {
    let touch = TrackingTouch(target: nil, action: nil)
    touch.cancelsTouchesInView = false
    touch.delaysTouchesEnded = false
    port.addGestureRecognizer(touch)
  }
}

@MainActor private func scrollPhase(_ port: GeometryScroll) -> UInt8 {
  // UIKit keeps isDragging true while a released pan coasts.
  if port.isDecelerating && !port.isTracking { return 3 }
  if port.isDragging { return 2 }
  if port.isTracking { return 1 }
  if (port as? CompletionScroll)?.animatingOffset == true { return 4 }
  return 0
}

@MainActor func phaseChanged(_ scroll: UIScrollView) {
  guard let port = scroll as? GeometryScroll, port.geometryFields & 128 != 0,
    port.reported?.phase != scrollPhase(port)
  else { return }
  port.requestSample()
}
