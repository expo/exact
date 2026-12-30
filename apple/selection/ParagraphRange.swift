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
  func space(_ c: unichar?) -> Bool {
    switch c {
    case 9, 12, 32: return true
    case 10, 13: return mode != .preline
    default: return false
    }
  }
  func skipSpaces() {
    while space(unit()) { cursor += 1 }
  }
  func consume(_ c: unichar) -> Bool {
    if collapse && space(c) {
      // A whitespace run can cross the edge of a pill.
      guard space(unit()) else {
        return cursor > 0 && space(original.character(at: cursor - 1))
      }
      skipSpaces()
    } else if c == 10 && unit() == 13 {
      cursor += 1
      if unit() == 10 { cursor += 1 }
    } else {
      guard unit() == c else { return false }
      cursor += 1
    }
    return true
  }
  for i in 0..<NSMaxRange(range) {
    let c = display.character(at: i)
    if collapse && !space(c) { skipSpaces() }
    if i == range.location { start = cursor }
    if c == 0xfffc, let label = labelAt(i) {
      for letter in label.utf16 {
        guard consume(letter) else { return nil }
      }
    } else if !consume(c) {
      return nil
    }
  }
  if range.length == 0 {
    if collapse && range.location < display.length && !space(display.character(at: range.location))
    {
      skipSpaces()
    }
    start = cursor
  }
  return NSRange(start..<cursor)
}
