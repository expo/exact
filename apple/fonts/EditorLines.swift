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

/// Change only the layout copy. A reader keeps its original selection offsets,
/// and typing and Undo in an editor keep the author's font.
private final class EditorLines: NSObject, NSTextContentStorageDelegate {
  var width: CGFloat?

  func textContentStorage(_ content: NSTextContentStorage, textParagraphWith range: NSRange)
    -> NSTextParagraph?
  {
    guard range.length > 0, let text = content.textStorage?.attributedSubstring(from: range),
      let font = text.attribute(.font, at: 0, effectiveRange: nil),
      let base = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
    else { return nil }
    if let strut = text.attribute(lineStrut, at: 0, effectiveRange: nil) {
      return readerParagraph(
        text, strut as! CTFont, base, content.textLayoutManagers.first?.textContainer)
    }
    // TextKit draws fallback glyphs but sizes an editor line from its named fonts.
    guard !text.string.utf8.allSatisfy({ $0 < 128 }) else { return nil }
    let strut = font as! CTFont
    let line = CTLineCreateWithAttributedString(text)
    let own = lineBox([strut])
    let box = lineBox(lineFonts(line).fonts + [strut])
    guard box != own, let container = content.textLayoutManagers.first?.textContainer,
      !editorWraps(text, container.size.width - 2 * container.lineFragmentPadding)
    else { return nil }
    let copy = NSMutableAttributedString(attributedString: text)
    let all = NSRange(location: 0, length: text.length)
    let style = base.mutableCopy() as! NSMutableParagraphStyle
    style.maximumLineHeight = box.above + box.below
    copy.addAttribute(.paragraphStyle, value: style, range: all)
    copy.removeAttribute(.baselineOffset, range: all)
    for run in CTLineGetGlyphRuns(line) as! [CTRun] {
      let span = CTRunGetStringRange(run)
      if let face = (CTRunGetAttributes(run) as NSDictionary)[kCTFontAttributeName] {
        copy.addAttribute(
          .font, value: face, range: NSRange(location: span.location, length: span.length))
      }
    }
    return NSTextParagraph(attributedString: copy)
  }
}

@MainActor func editorFallback(_ manager: NSTextLayoutManager?, _ enabled: Bool) {
  guard let content = manager?.textContentManager as? NSTextContentStorage,
    content.delegate == nil || content.delegate is EditorLines,
    enabled != (content.delegate != nil)
  else { return }
  let delegate = enabled ? EditorLines() : nil
  let key = Unmanaged.passUnretained(EditorLines.self as AnyObject).toOpaque()
  objc_setAssociatedObject(content, key, delegate, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  content.delegate = delegate
  delegate?.width = manager?.textContainer?.size.width
  refreshParagraphs(content)
}

// TextKit caches the delegate's paragraph even after its container changes width.
@MainActor func resizeEditorLines(_ manager: NSTextLayoutManager?) {
  guard let content = manager?.textContentManager as? NSTextContentStorage,
    let delegate = content.delegate as? EditorLines,
    let width = manager?.textContainer?.size.width, delegate.width != width
  else { return }
  delegate.width = width
  refreshParagraphs(content)
}

@MainActor private func refreshParagraphs(_ content: NSTextContentStorage) {
  if let storage = content.textStorage {
    storage.beginEditing()
    storage.edited(.editedAttributes, range: NSRange(0..<storage.length), changeInLength: 0)
    storage.endEditing()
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
  editorFallback(layout, hasBox && style?.maximumLineHeight == 0)
  return text
}

@MainActor func resizeReader(_ layout: NSTextLayoutManager?) { resizeEditorLines(layout) }
