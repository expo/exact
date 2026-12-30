import CoreText

#if canImport(UIKit)
  import UIKit

  private let readerWhite = NSAttributedString.Key("ExactReaderWhiteSpace")

  @MainActor func readerLines(
    _ text: NSAttributedString, _ reader: UITextView, _ font: UIFont, _ white: UInt32
  ) -> NSAttributedString {
    let style =
      text.length > 0
      ? text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle : nil
    let lines = style?.maximumLineHeight == 0 ? strutted(text, font as CTFont) : text
    let mode = SceneKernelWhiteSpace(rawValue: white)
    if lines !== text, mode == .prewrap || mode == .nowrap {
      (lines as? NSMutableAttributedString)?.addAttribute(
        readerWhite, value: white, range: NSRange(0..<lines.length))
    }
    setReaderLayout(reader, lines !== text, fixed: (style?.maximumLineHeight ?? 0) > 0)
    return lines
  }

  @MainActor func setReaderLayout(_ reader: UITextView, _ enabled: Bool, fixed: Bool = false) {
    let layout = reader.textLayoutManager
    let leading = !enabled && !fixed
    if layout?.usesFontLeading != leading { layout?.usesFontLeading = leading }
    installLines(layout, enabled, ReaderLines(), width: \.width)
  }

  private func readerDescent(_ value: CGFloat) -> CGFloat { value }
#else
  import AppKit
#endif

final class ReaderLines: NSObject, NSTextContentStorageDelegate {
  var width: CGFloat?

  func textContentStorage(_ content: NSTextContentStorage, textParagraphWith range: NSRange)
    -> NSTextParagraph?
  {
    guard range.length > 0, let text = content.textStorage?.attributedSubstring(from: range),
      let face = text.attribute(lineStrut, at: 0, effectiveRange: nil),
      let style = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
    else { return nil }
    let strut = face as! CTFont
    let container = content.textLayoutManagers.first?.textContainer
    // Apply per-line styles to a layout copy. NSTextStorage makes a paragraph style uniform.
    let result = NSMutableAttributedString(attributedString: text)
    let width = container.map { $0.size.width - 2 * $0.lineFragmentPadding } ?? 0
    var wraps =
      width > 0 && width.isFinite && style.lineBreakMode != .byClipping
      && normalLineHeight(text, strut) == nil
    var hints = [Int]()
    var measured = text
    #if canImport(UIKit)
      let white = text.attribute(readerWhite, at: 0, effectiveRange: nil) as? UInt32
      if white == SceneKernelWhiteSpace.nowrap.rawValue { wraps = false }
      if wraps && white == SceneKernelWhiteSpace.prewrap.rawValue {
        measured = prewrappedLayout(text) { hints.append($0 + hints.count) }
      }
    #endif
    let setter =
      wraps ? CTTypesetterCreateWithAttributedString(lineAdvances(measured, within: width)) : nil
    var offset = 0
    var skipped = 0
    while offset < measured.length {
      // Each layout hint adds one UTF-16 unit. Keep the selectable ranges in source units.
      let start = offset - skipped
      let count = setter.map { CTTypesetterSuggestLineBreak($0, offset, width) } ?? 0
      offset = count > 0 ? offset + count : measured.length
      while skipped < hints.count && hints[skipped] < offset { skipped += 1 }
      guard offset - skipped > start else { continue }
      let row = NSRange(start..<(offset - skipped))
      let part = row.length == text.length ? text : text.attributedSubstring(from: row)
      let box = lineBox(lineFonts(part) + [strut])
      let height = box.above + box.below
      let paragraph = style.mutableCopy() as! NSMutableParagraphStyle
      (paragraph.minimumLineHeight, paragraph.maximumLineHeight) = (height, height)
      // TextKit anchors the line by its stored fonts. A fallback can raise the box independently.
      var descent: CGFloat = 0
      text.enumerateAttribute(.font, in: row) { font, _, _ in
        if let font { descent = max(descent, CTFontGetDescent(font as! CTFont)) }
      }
      result.addAttributes(
        [.paragraphStyle: paragraph, .baselineOffset: box.below - readerDescent(descent)],
        range: row)
    }
    return NSTextParagraph(attributedString: result)
  }
}

@MainActor func resizeReader(_ layout: NSTextLayoutManager?) {
  resizeLines(layout, \ReaderLines.width)
}
