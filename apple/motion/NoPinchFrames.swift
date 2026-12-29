import UIKit

let pinchesEnabled = false

struct PinchFrames {
  func update(_: UInt64, _: UInt32, _: String) -> Bool { false }
  func remove(_: UInt64) {}
  func take() -> [UInt64: String] { [:] }
}

@MainActor func stopPinchScroll(_: UIView?) {}
