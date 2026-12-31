// Caret edges and the bottom of the capitals in a borderless 48px field in Chromium at 1x.
@MainActor func checkCaret(_ editor: NSTextView, _ frame: NSRect, _ size: CGFloat, area: Bool) {
  let rect = window.convertFromScreen(
    editor.firstRect(forCharacterRange: NSRange(0..<0), actualRange: nil))
  let top: CGFloat = area ? 0 : (size == 16 ? 15 : 11)
  let bottom = top + (size == 16 ? 18 : 26)
  precondition(
    abs(rect.minX - frame.minX) <= 1 && abs(frame.maxY - rect.maxY - top) <= 1
      && abs(frame.maxY - rect.minY - bottom) <= 1, "caret \(rect) in \(frame)")
}

@MainActor func checkHintSizes() {
  let field = SceneTextField(nodeId: 7)
  field.host = host
  defer { field.removeFromSuperview() }
  for size: CGFloat in [16, 22] {
    let face = NSFont.systemFont(ofSize: size)
    bare(field, face, 48)
    let frame = field.frame
    let baseline = Int(100 - frame.maxY) + (size == 16 ? 30 : 32)
    for hint: CGFloat in [12, 28] {
      field.applyPlaceholder("HH", colour: .black, size: hint)
      let idle = shown()
      precondition(window.makeFirstResponder(field))
      let view = editor(field)
      let empty = shown()
      checkCaret(view, frame, size, area: false)
      view.insertText("HH", replacementRange: NSRange())
      let filled = shown()
      checkCaret(view, frame, size, area: false)
      precondition(view.font == face)
      view.insertText("", replacementRange: NSRange(0..<2))
      let cleared = shown()
      checkCaret(view, frame, size, area: false)
      precondition(field.frame == frame)
      precondition(window.makeFirstResponder(other))
      for ink in [idle, empty, filled, cleared] {
        precondition(abs(ink.bottom - baseline) <= 1, "\(size) \(hint) \(ink) vs \(baseline)")
      }
      for ink in [idle, empty, cleared] {
        precondition(
          abs(ink.bottom - ink.top - (hint == 12 ? 9 : 20)) <= 1, "\(size) \(hint) \(ink)")
      }
    }
  }
}
checkHintSizes()

@MainActor func checkAreaHints() {
  let frame = NSRect(x: 10, y: 52, width: 220, height: 48)
  let area = SceneTextAreaView(nodeId: 7, frame: frame)
  content.addSubview(area)
  area.applyContentBox(NSEdgeInsets(), in: SceneTextAreaScroll())
  area.insertionPointColor = .clear
  precondition(window.makeFirstResponder(area))
  for size: CGFloat in [16, 22] {
    area.applyPlainStyle(.systemFont(ofSize: size), .black)
    for hint: CGFloat in [12, 28] {
      area.applyPlaceholder("HH", colour: .black, dark: false, size: hint)
      for value in ["", "HH", ""] {
        area.applyControlledValue(value)
        let ink = shown()
        checkCaret(area, frame, size, area: true)
        let baseline = value.isEmpty ? (hint == 12 ? 12 : 27) : (size == 16 ? 15 : 21)
        precondition(abs(ink.bottom - baseline) <= 1, "area \(size) \(hint) \(ink)")
        precondition(area.frame == frame && area.font?.pointSize == size)
      }
    }
  }
}
checkAreaHints()
