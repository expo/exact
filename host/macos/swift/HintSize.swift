extension NSTextField {
  func applyPlaceholder(_ text: String, colour: NSColor?, dark: Bool = false, size: CGFloat) {
    let hint = size > 0 ? font.flatMap { NSFont(descriptor: $0.fontDescriptor, size: size) } : nil
    let ink = colour ?? (hint != nil && isBezeled ? NSColor.placeholderTextColor : nil)
    applyPlaceholder(text, colour: ink, dark: dark, hint: hint)
  }
}

@MainActor func alignHint(
  _ attrs: inout [NSAttributedString.Key: Any], _ field: NSTextField, _ hint: NSFont?
) {
  guard let main = field.font, let hint else { return }
  let layout = NSLayoutManager()
  let line = attrs[.paragraphStyle] as? NSMutableParagraphStyle ?? NSMutableParagraphStyle()
  line.lineBreakMode = field.lineBreakMode
  let height =
    layout.defaultBaselineOffset(for: main) + layout.defaultLineHeight(for: hint)
    - layout.defaultBaselineOffset(for: hint)
  line.minimumLineHeight = height
  line.maximumLineHeight = height
  attrs[.paragraphStyle] = line
}

// AppKit measures an empty cell from its placeholder. The editor always needs its own line.
@MainActor func hintLineHeight(_ cell: NSTextFieldCell) -> CGFloat? {
  guard let hint = (cell as? MacInsetCell)?.placeholderCache?.font, let font = cell.font,
    hint.pointSize != font.pointSize
  else { return nil }
  return NSLayoutManager().defaultLineHeight(for: font)
}

@MainActor func hintOverhang(_ field: NSTextField) -> Bool {
  guard field.stringValue.isEmpty, let font = field.font,
    let text = field.placeholderAttributedString, text.length > 0,
    let face = text.attribute(.font, at: 0, effectiveRange: nil) as? NSFont
  else { return false }
  return face.pointSize > font.pointSize
}

@MainActor func alignSearchHint(_ field: NSTextField) -> Bool {
  guard let cell = field.cell as? NSSearchFieldCell,
    let editor = field.currentEditor() as? NSTextView,
    let clip = editor.superview as? NSClipView, clip.superview === field,
    editor.textContainerInset.height != 0 || hintOverhang(field)
  else { return false }
  showTallGlyphs(editor, in: clip, cell.searchTextRect(forBounds: field.bounds))
  return true
}

extension SceneTextAreaView {
  func applyPlaceholder(_ text: String, colour: NSColor?, dark: Bool, size: CGFloat) {
    let face = authoredStyle?.font ?? font
    let hint = size > 0 ? face.flatMap { NSFont(descriptor: $0.fontDescriptor, size: size) } : nil
    applyPlaceholder(text, colour: colour, dark: dark, hint: hint)
  }
}
