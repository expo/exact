import AppKit

final class WritingSurface: EditingSurface, NSTextInputClient {
  private var command = false
  private var active: Bool { editing && window?.firstResponder === self }

  override func viewWillMove(toWindow next: NSWindow?) {
    let center = NotificationCenter.default
    let name = NSWindow.didResignKeyNotification
    if let window {
      cancelDraft()
      center.removeObserver(self, name: name, object: window)
    }
    if let next {
      center.addObserver(self, selector: #selector(lostFocus(_:)), name: name, object: next)
    }
    super.viewWillMove(toWindow: next)
  }

  override func cancelDraft() {
    let marked = hasMarkedText()
    super.cancelDraft()
    if marked { inputContext?.discardMarkedText() }
  }

  override func drainWorldOutputs() {
    let previous = cursor
    super.drainWorldOutputs()
    if active && previous != cursor { inputContext?.invalidateCharacterCoordinates() }
  }

  override func keyDown(with event: NSEvent) {
    command = false
    if active, event.modifierFlags.intersection([.control, .command]).isEmpty,
      inputContext?.handleEvent(event) == true, !command
    {
      return
    }
    super.keyDown(with: event)
  }

  // AppKit has translated a key into an editing command. Keep the physical key for
  // navigation and shortcuts, including its repeat and release.
  override func doCommand(by selector: Selector) {
    switch selector {
    case #selector(deleteBackward(_:)): if active { erase(forward: false) }
    case #selector(deleteForward(_:)): if active { erase(forward: true) }
    default: command = true
    }
  }

  private func text(_ value: Any) -> String {
    (value as? NSAttributedString)?.string ?? (value as? String ?? "")
  }

  func insertText(_ value: Any, replacementRange: NSRange) {
    if active { write(text(value), replacing: replacementRange) }
  }
  func setMarkedText(_ value: Any, selectedRange: NSRange, replacementRange: NSRange) {
    if active { write(text(value), replacing: replacementRange, marked: selectedRange) }
  }
  func unmarkText() {
    if active && hasMarkedText() { write(draft as String) }
  }
  func hasMarkedText() -> Bool { draft.length > 0 }
  func markedRange() -> NSRange {
    NSRange(location: hasMarkedText() ? 0 : NSNotFound, length: draft.length)
  }
  func selectedRange() -> NSRange { selection }
  func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
  func attributedSubstring(
    forProposedRange range: NSRange, actualRange actual: NSRangePointer?
  ) -> NSAttributedString? {
    guard let kept = withinDraft(range) else { return nil }
    actual?.pointee = kept
    return NSAttributedString(string: draft.substring(with: kept))
  }
  func firstRect(forCharacterRange range: NSRange, actualRange actual: NSRangePointer?) -> NSRect {
    actual?.pointee = selection
    return window?.convertToScreen(convert(cursor, to: nil)) ?? .zero
  }
  func characterIndex(for point: NSPoint) -> Int { NSNotFound }
}
