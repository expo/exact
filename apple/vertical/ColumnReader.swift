import UIKit

@MainActor func columnReader(_ host: SessionView, _ type: UIView.Type) -> UIView.Type {
  type == SelectableParagraph.self ? ColumnReader.self : type
}

// UIKit owns word selection, the edit menu and the UTF-16 document. The label
// draws the same Core Text lines as a paragraph without selection.
private final class ColumnReader: SelectableParagraph {
  private var label: TypographyLabel?
  private lazy var drag = ColumnDrag()
  private var cached: ColumnLayout?
  private var geometry: ColumnLayout? {
    guard let label else { return nil }
    if let cached, cached.rect == label.textContentBounds { return cached }
    cached = columnSelection(label)
    return cached
  }

  override func resetForReuse() {
    clearColumns()
    super.resetForReuse()
  }

  private func clearColumns() {
    cached = nil
    if label != nil { drag.detach() }
    label?.removeFromSuperview()
    label = nil
  }

  override func formatted(
    _ source: NSAttributedString, _ host: SessionView, _ id: UInt32, _ white: UInt32
  ) -> NSAttributedString {
    guard (host.textStyle(id)?.decoration ?? 0) & 4 != 0 else {
      clearColumns()
      textContainerInset = host.textInsets(id)
      return super.formatted(source, host, id, white)
    }
    if label == nil {
      let ink = TypographyLabel(frame: bounds)
      ink.isAccessibilityElement = false
      ink.autoresizingMask = [.flexibleHeight, .flexibleWidth]
      addGestureRecognizer(drag)
      addSubview(ink)
      label = ink
    }
    cached = nil
    let ink = label!
    textContainerInset = .zero
    contentInset = .zero
    contentOffset = .zero
    ink.frame = bounds
    ink.textColor = host.labelInk(host.snapshot?.row(id, .textcolour))
    host.applyLabel(ink, id)
    let text = NSMutableAttributedString(attributedString: paragraphText(source, white))
    text.removeAttribute(.baselineOffset, range: NSRange(location: 0, length: text.length))
    text.addAttribute(
      .foregroundColor, value: UIColor.clear, range: NSRange(location: 0, length: text.length))
    return text
  }

  override func closestPosition(to point: CGPoint) -> UITextPosition? {
    guard let geometry else { return super.closestPosition(to: point) }
    return position(from: beginningOfDocument, offset: geometry.index(point))
  }

  override func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? {
    guard label != nil, let p = closestPosition(to: point) else {
      return super.closestPosition(to: point, within: range)
    }
    if compare(p, to: range.start) == .orderedAscending { return range.start }
    return compare(p, to: range.end) == .orderedDescending ? range.end : p
  }

  override func characterRange(at point: CGPoint) -> UITextRange? {
    guard let geometry else { return super.characterRange(at: point) }
    let index = min(geometry.index(point), geometry.string.length - 1)
    let span = geometry.string.rangeOfComposedCharacterSequence(at: index)
    guard let start = position(from: beginningOfDocument, offset: span.location),
      let end = position(from: start, offset: span.length)
    else { return nil }
    return textRange(from: start, to: end)
  }

  override func caretRect(for position: UITextPosition) -> CGRect {
    geometry?.caret(offset(from: beginningOfDocument, to: position))
      ?? super.caretRect(for: position)
  }

  override func firstRect(for range: UITextRange) -> CGRect {
    guard label != nil else { return super.firstRect(for: range) }
    return selectionRects(for: range).first?.rect ?? caretRect(for: range.start)
  }

  override func selectionRects(for range: UITextRange) -> [UITextSelectionRect] {
    guard let geometry else { return super.selectionRects(for: range) }
    let span = NSRange(
      location: offset(from: beginningOfDocument, to: range.start),
      length: offset(from: range.start, to: range.end))
    return geometry.fragments(span, from: self, to: self)
  }
}
