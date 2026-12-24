class MacGrowingArea: MacGrowingBase {
  var growsWithContent = false

  // The scroll view sets minSize to the clip size after insets. TextKit
  // can round a fitting document up to the next whole point.
  private func roundedPastClip(_ height: CGFloat) -> Bool {
    guard growsWithContent else { return false }
    let available = minSize.height
    return available > 0 && height > available && height - available <= 1
  }

  override func setFrameSize(_ newSize: NSSize) {
    var size = newSize
    if roundedPastClip(size.height) { size.height = minSize.height }
    super.setFrameSize(size)
  }

  // When only the clip grows, TextKit may keep the old document frame.
  override var minSize: NSSize {
    didSet {
      if roundedPastClip(frame.height) { setFrameSize(frame.size) }
    }
  }

  // Layout already owns the frame. TextKit owns the document and scrolls
  // inside it when the author limits the available height.
  func applyGrowingEditor(_ style: ExactSceneTextStyle?) {
    guard !hasMarkedText() else { return }
    defer { selectionWatch.refresh() }
    let height = style.flatMap { $0.line_height_set == 0 ? nil : CGFloat($0.line_height) } ?? 0
    let paragraph = NSMutableParagraphStyle()
    paragraph.minimumLineHeight = height
    // A Markdown heading can be taller than a body line.
    if formatting == nil { paragraph.maximumLineHeight = height }
    paragraph.alignment = alignment
    if defaultParagraphStyle != paragraph {
      defaultParagraphStyle = paragraph
    }
    if let storage = textStorage, storage.length > 0,
      storage.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
        != paragraph
    {
      storage.addAttribute(
        .paragraphStyle, value: paragraph, range: NSRange(location: 0, length: storage.length))
    }
    if typingAttributes[.paragraphStyle] as? NSParagraphStyle != paragraph {
      typingAttributes[.paragraphStyle] = paragraph
    }
    if let prompt = placeholderField, prompt.superview != nil, !prompt.isHidden {
      let label = NSMutableAttributedString(attributedString: prompt.attributedStringValue)
      label.addAttribute(
        .paragraphStyle, value: paragraph, range: NSRange(location: 0, length: label.length))
      if prompt.attributedStringValue != label { prompt.attributedStringValue = label }
    }
  }
}
