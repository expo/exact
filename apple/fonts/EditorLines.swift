import CoreText

#if canImport(UIKit)
  import UIKit
  private func editorDescent(_ font: CTFont) -> CGFloat { CTFontGetDescent(font) }
  private func editorHeadroom(_ font: CTFont) -> CGFloat { 0 }
  private func fittedEditorHeight(_ height: CGFloat) -> CGFloat {
    let scale = max(1, UITraitCollection.current.displayScale)
    return ceil(height * scale) / scale
  }

  private func naturalEditorBox(_ font: CTFont) -> EditorBox {
    (CTFontGetAscent(font), CTFontGetDescent(font))
  }
#else
  import AppKit
  private func fittedEditorHeight(_ height: CGFloat) -> CGFloat { height }
  private func editorDescent(_ font: CTFont) -> CGFloat { CTFontGetDescent(font).rounded() }
  // For some system sizes TextKit rounds the descent up and draws a point higher.
  private func editorHeadroom(_ font: CTFont) -> CGFloat {
    CTFontGetLeading(font) == 0 ? ceil(CTFontGetDescent(font)) - editorDescent(font) : 0
  }

  // Match the height of an ASCII line measured by macLineMetrics.
  func naturalEditorHeight(_ font: CTFont) -> CGFloat {
    ceil(CTFontGetAscent(font) + CTFontGetDescent(font) + CTFontGetLeading(font))
  }

  private func naturalEditorBox(_ font: CTFont) -> EditorBox {
    let above = CTFontGetAscent(font).rounded()
    return (above, naturalEditorHeight(font) - above)
  }
#endif

private typealias EditorBox = (above: CGFloat, below: CGFloat)

/// A fallback font can be taller than the author's font. A stack of marks can reach past both.
private func editorRows(
  _ text: NSAttributedString, _ strut: CTFont, _ width: CGFloat,
  _ visit: (NSRange, CTLine, EditorBox) -> Void
) {
  // Measure the ink before applying the offset that places it in its new line.
  var words = text
  if text.length > 0,
    let offset = text.attribute(.baselineOffset, at: 0, effectiveRange: nil) as? CGFloat,
    offset != 0
  {
    let plain = NSMutableAttributedString(attributedString: text)
    plain.removeAttribute(.baselineOffset, range: NSRange(0..<text.length))
    words = plain
  }
  let typesetter = CTTypesetterCreateWithAttributedString(words)
  let limit = width > 0 && width.isFinite ? width : CGFloat.greatestFiniteMagnitude
  let own = lineBox([strut])
  let natural = normalBox(strut) == nil ? naturalEditorBox(strut) : own
  let headroom = editorHeadroom(strut)
  let string = text.string as NSString
  var start = 0
  while start < text.length {
    let count = CTTypesetterSuggestLineBreak(typesetter, start, limit)
    let row =
      count > 0
      ? NSRange(location: start, length: count)
      : string.rangeOfComposedCharacterSequence(at: start)
    start = NSMaxRange(row)
    let line = CTTypesetterCreateLine(
      typesetter, CFRange(location: row.location, length: row.length))
    // TextKit leaves ASCII paragraphs alone, even in a note with taller scripts.
    if (row.location..<start).allSatisfy({ string.character(at: $0) < 128 }) {
      visit(row, line, natural)
      continue
    }
    let box = lineBox(lineFonts(line).fonts + [strut])
    let ink = CTLineGetImageBounds(line, nil)
    var fitted = box
    if !ink.isEmpty {
      fitted.above = max(box.above, ceil(ink.maxY) + headroom)
      fitted.below = max(box.below, ceil(-ink.minY))
    }
    visit(row, line, fitted == own ? natural : fitted)
  }
}

func editorMetrics(_ text: NSAttributedString, _ font: CTFont, _ width: Float, _ gap: CGFloat)
  -> ExactSceneMetrics?
{
  guard !text.string.utf8.allSatisfy({ $0 < 128 }) else { return nil }
  var height: CGFloat = 0
  var baseline: CGFloat = 0
  var advance: CGFloat = 0
  editorRows(text, font, CGFloat(width)) { row, line, box in
    if row.location == 0 { baseline = box.above } else { height += gap }
    height += box.above + box.below
    advance = max(advance, CTLineGetTypographicBounds(line, nil, nil, nil))
  }
  // TextKit fits the whole editor to pixels. Rounding each line would move later baselines.
  return ExactSceneMetrics(
    width: layoutAdvance(advance), height: Float(fittedEditorHeight(height)),
    baseline: Float(baseline))
}

/// Give only the layout copy a height and baseline per visual line. Typing and Undo keep
/// the authored attributes. TextKit positions the baseline one descent above the line bottom.
private final class EditorLines: NSObject, NSTextContentStorageDelegate {
  var width: CGFloat?
  var available: CGFloat = .infinity

  func textContentStorage(_ content: NSTextContentStorage, textParagraphWith range: NSRange)
    -> NSTextParagraph?
  {
    guard range.length > 0, let text = content.textStorage?.attributedSubstring(from: range),
      !text.string.utf8.allSatisfy({ $0 < 128 }),
      let font = text.attribute(.font, at: 0, effectiveRange: nil),
      let container = content.textLayoutManagers.first?.textContainer
    else { return nil }
    let base = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
    let strut = font as! CTFont
    let own = normalBox(strut) ?? naturalEditorBox(strut)
    let width = container.size.width - 2 * container.lineFragmentPadding
    var raised: NSMutableAttributedString?
    editorRows(text, strut, width) { row, _, box in
      guard box != own else { return }
      // A higher baseline can hide more ink if even one line exceeds the viewport.
      guard box.above + box.below <= available else { return }
      let copy = raised ?? NSMutableAttributedString(attributedString: text)
      raised = copy
      let style = (base ?? .default).mutableCopy() as! NSMutableParagraphStyle
      style.minimumLineHeight = box.above + box.below
      style.maximumLineHeight = style.minimumLineHeight
      // AppKit uses the newline's style for the empty caret line after it.
      var glyphs = row
      if (text.string as NSString).character(at: NSMaxRange(row) - 1) == 10 { glyphs.length -= 1 }
      copy.addAttributes(
        [.paragraphStyle: style, .baselineOffset: box.below - editorDescent(strut)], range: glyphs)
    }
    return raised.map { NSTextParagraph(attributedString: $0) }
  }
}

@MainActor @inline(__always) func editorFallback(_ manager: NSTextLayoutManager?, _ enabled: Bool) {
  installLines(manager, enabled, EditorLines(), width: \.width)
}

@MainActor @inline(__always) func resizeEditorLines(
  _ manager: NSTextLayoutManager?, available: @autoclosure () -> CGFloat
) {
  guard let content = manager?.textContentManager as? NSTextContentStorage,
    let lines = content.delegate as? EditorLines
  else { return }
  let height = available()
  if lines.available != height {
    lines.available = height
    lines.width = nil
  }
  resizeLines(manager, \EditorLines.width)
}
