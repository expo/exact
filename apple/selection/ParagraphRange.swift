import Foundation

// Walk TextKit's UTF-16 units up to the selection. A space can stand for a run of
// whitespace, and one attachment stands for the entire label in the scene.
func paragraphSourceRange(
  _ range: NSRange, _ source: String, _ shown: String, _ white: UInt32,
  labelAt: (Int) -> String?
) -> NSRange? {
  guard NSMaxRange(range) <= shown.utf16.count else { return nil }
  if source.utf8.elementsEqual(shown.utf8) { return range }
  let original = source as NSString
  let display = shown as NSString
  let mode = SceneKernelWhiteSpace(rawValue: white)
  let collapse = mode == .normal || mode == .nowrap || mode == .preline
  var cursor = 0
  var start = 0
  func unit() -> unichar? { cursor < original.length ? original.character(at: cursor) : nil }
  func space() -> Bool {
    switch unit() {
    case 9, 12, 32: return true
    case 10, 13: return mode != .preline
    default: return false
    }
  }
  for i in 0..<NSMaxRange(range) {
    let c = display.character(at: i)
    if collapse && c != 32 { while space() { cursor += 1 } }
    if i == range.location { start = cursor }
    if c == 32 && collapse && space() {
      repeat { cursor += 1 } while space()
    } else if c == 10 && unit() == 13 {
      cursor += 1
      if unit() == 10 { cursor += 1 }
    } else if c == 0xfffc, let label = labelAt(i) {
      cursor += label.utf16.count
    } else {
      guard unit() == c else { return nil }
      cursor += 1
    }
  }
  guard cursor <= original.length else { return nil }
  if range.length == 0 { start = cursor }
  return NSRange(start..<cursor)
}
