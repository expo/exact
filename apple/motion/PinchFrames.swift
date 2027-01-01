import UIKit

let pinchesEnabled = true

@MainActor
struct PinchFrames {
  private var active: Set<UInt64> = []
  private var pending: [UInt64: String] = [:]

  mutating func update(_ node: UInt64, _ wire: UInt32, _ payload: String, _ view: UIView?) -> Bool {
    if wire == SceneNativeEvent.pinchrelease.rawValue { remove(node) }
    guard wire == SceneNativeEvent.pinch.rawValue else { return false }
    if active.insert(node).inserted { stopPinchScroll(view) }
    pending[node] = payload
    return true
  }

  mutating func remove(_ node: UInt64) {
    active.remove(node)
    pending.removeValue(forKey: node)
  }

  mutating func take() -> [UInt64: String] {
    let frame = pending
    pending.removeAll()
    return frame
  }
}

// Let the scroll pan begin with one finger. Once the pinch wins, cancel that pan
// so it cannot move the content underneath the midpoint.
@MainActor func stopPinchScroll(_ origin: UIView?) {
  guard let origin else { return }
  for case let scroll as UIScrollView in sequence(first: origin, next: \.superview) {
    let pan = scroll.panGestureRecognizer
    if pan.isEnabled {
      pan.isEnabled = false
      pan.isEnabled = true
    }
  }
}
