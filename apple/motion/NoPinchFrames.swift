import UIKit

let pinchesEnabled = false

struct PinchFrames {
  func update(_: UInt64, _: UInt32, _: String, _: UIView?) -> Bool { false }
  func remove(_: UInt64) {}
  func take() -> [UInt64: String] { [:] }
}
