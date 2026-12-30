import UIKit

class SurfaceView: UIView {
  var edits = [String]()
  var wantsText = true
  var acceptsInput = true
  override var isFirstResponder: Bool { acceptsInput }
  override func resignFirstResponder() -> Bool {
    acceptsInput = false
    return true
  }
  func turned() {}
  func drainWorldOutputs() {}
  func forwardPresses(_ presses: Set<UIPress>, down: Bool, timestamp: TimeInterval) -> Bool {
    !presses.isEmpty
  }
}

private final class LetterKey: UIKey {
  var held: UIKeyModifierFlags = []
  override var keyCode: UIKeyboardHIDUsage { .keyboardC }
  override var characters: String { "c" }
  override var modifierFlags: UIKeyModifierFlags { held }
}

private final class LetterPress: UIPress {
  let letter = LetterKey()
  override var key: UIKey? { letter }
}

@MainActor func hearEdits() {
  let view = WritingSurface()
  view.turned()
  let client: UITextInput = view
  let press = LetterPress()
  precondition(!view.forwardPresses([press], down: true, timestamp: 0))
  press.letter.held = .control
  precondition(view.forwardPresses([press], down: true, timestamp: 0))
  press.letter.held = []
  precondition(view.forwardPresses([press], down: false, timestamp: 0))
  client.setMarkedText("に", selectedRange: NSRange(1..<1))
  client.setMarkedText("にほん", selectedRange: NSRange(3..<3))
  precondition(client.text(in: client.markedTextRange!) == "にほん")
  view.drainWorldOutputs()
  let rect = CGRect(x: 20, y: 40, width: 1, height: 18)
  precondition(client.firstRect(for: client.markedTextRange!) == rect)
  precondition(client.caretRect(for: client.endOfDocument) == rect)
  client.insertText("日本")
  client.unmarkText()
  precondition(client.markedTextRange == nil)
  client.deleteBackward()
  client.setMarkedText("é𐐀", selectedRange: NSRange(3..<3))
  let start = client.beginningOfDocument
  let pair = client.position(from: start, offset: 2)!
  precondition(client.text(in: client.textRange(from: start, to: pair)!) == "é")
  client.deleteBackward()
  client.unmarkText()
  client.setMarkedText("中文", selectedRange: NSRange(1..<2))
  client.replace(client.selectedTextRange!, withText: "国")
  client.setMarkedText("拼", selectedRange: NSRange(1..<1))
  precondition(view.resignFirstResponder())
  client.insertText("stale")
  precondition(
    view.edits == ["~に", "~にほん", "+日本", "back", "~é𐐀", "~é", "+é", "~中文", "+中国", "~拼", "+"])
}
