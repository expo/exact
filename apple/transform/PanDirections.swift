import Foundation

extension UInt32 {
  // Bits 8 and 9 distinguish the two directions on each axis (LLP 1215.003).
  var panPolicy: UInt32 { self & 0x303 }
  var panContact: UInt32 { self & 0x33f }
  var panStartLength: CGFloat { CGFloat(Float(bitPattern: (self >> 10) << 9)) }

  /// `-exact-pan-start="none"`: a side without a length.
  var stopsPan: Bool { self >> 6 & 1 != 0 && self >> 10 == 0 }

  /// The finger moves opposite to the page's scroll. A positive y points down.
  func blocksScroll(_ finger: CGPoint) -> Bool {
    if panPolicy == 2 && abs(finger.x) == abs(finger.y) { return false }
    let right = self & 1
    let down = right ^ ((self >> 1) & 1)
    if abs(finger.x) > abs(finger.y) {
      let left = right ^ ((self >> 8) & 1)
      return (finger.x < 0 ? right : left) != 0
    }
    let up = down ^ ((self >> 9) & 1)
    return (finger.y < 0 ? down : up) != 0
  }
}
