import CoreText

#if canImport(UIKit)
  import UIKit
  typealias LineReader = UITextView

  @MainActor func readerLines(_ text: NSAttributedString, _ reader: UITextView, _ font: UIFont)
    -> NSAttributedString
  {
    let style =
      text.length > 0
      ? text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle : nil
    return readerLines(
      style?.maximumLineHeight == 0 ? strutted(text, font as CTFont) : text, reader)
  }

  private func readerDescent(_ value: CGFloat) -> CGFloat { value }
#else
  import AppKit
  typealias LineReader = NSTextView
  // AppKit rounds the descent of text to points. A fractional attachment descent
  // beyond it would add the difference to the height of each line with a pill.
  private func readerDescent(_ value: CGFloat) -> CGFloat { value.rounded() }

  func readerPill(_ bounds: CGRect, _ attributes: [NSAttributedString.Key: Any]) -> CGRect {
    guard attributes[lineStrut] != nil else { return bounds }
    var rect = bounds
    rect.origin.y = readerDescent(rect.origin.y)
    return rect
  }
#endif

private final class ReaderLines: NSObject, NSTextContentStorageDelegate {
  var width: CGFloat?

  func textContentStorage(_ content: NSTextContentStorage, textParagraphWith range: NSRange)
    -> NSTextParagraph?
  {
    guard range.length > 0, let text = content.textStorage?.attributedSubstring(from: range),
      let strut = text.attribute(lineStrut, at: 0, effectiveRange: nil),
      let style = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
    else { return nil }
    return readerParagraph(
      text, strut as! CTFont, style, content.textLayoutManagers.first?.textContainer)
  }
}

/// NSTextStorage makes a paragraph style uniform. On the layout copy each visual
/// line can have its own height without adding a break to the selectable text.
private func readerParagraph(
  _ text: NSAttributedString, _ strut: CTFont, _ style: NSParagraphStyle,
  _ container: NSTextContainer?
) -> NSTextParagraph {
  let result = NSMutableAttributedString(attributedString: text)
  let width = container.map { $0.size.width - 2 * $0.lineFragmentPadding } ?? 0
  let wraps = width > 0 && width.isFinite && style.lineBreakMode != .byClipping
  let setter =
    wraps && normalLineHeight(text, strut) == nil
    ? CTTypesetterCreateWithAttributedString(lineAdvances(text, within: width)) : nil
  var start = 0
  while start < text.length {
    let count = setter.map { CTTypesetterSuggestLineBreak($0, start, width) } ?? 0
    let row = NSRange(location: start, length: count > 0 ? count : text.length - start)
    let part = row.length == text.length ? text : text.attributedSubstring(from: row)
    let box = lineBox(lineFonts(part) + [strut])
    let height = box.above + box.below
    let paragraph = style.mutableCopy() as! NSMutableParagraphStyle
    (paragraph.minimumLineHeight, paragraph.maximumLineHeight) = (height, height)
    // TextKit anchors all the runs at the largest descent above the bottom.
    var descent: CGFloat = 0
    text.enumerateAttribute(.font, in: row) { font, _, _ in
      if let font { descent = max(descent, CTFontGetDescent(font as! CTFont)) }
    }
    result.addAttributes(
      [.paragraphStyle: paragraph, .baselineOffset: box.below - readerDescent(descent)], range: row)
    start = NSMaxRange(row)
  }
  return NSTextParagraph(attributedString: result)
}

@MainActor func readerLines(_ text: NSAttributedString, _ reader: LineReader) -> NSAttributedString
{
  let layout = reader.textLayoutManager
  let attributes = text.length > 0 ? text.attributes(at: 0, effectiveRange: nil) : [:]
  let style = attributes[.paragraphStyle] as? NSParagraphStyle
  let hasBox = attributes[lineStrut] != nil
  if layout?.usesFontLeading == hasBox { layout?.usesFontLeading = !hasBox }
  installLines(layout, hasBox && style?.maximumLineHeight == 0, ReaderLines(), width: \.width)
  return text
}

@MainActor func resizeReader(_ layout: NSTextLayoutManager?) {
  resizeLines(layout, \ReaderLines.width)
}
