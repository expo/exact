import CoreText

#if canImport(UIKit)
  import UIKit
#else
  import AppKit
#endif

/// TextKit draws fallback glyphs but sizes a line from the fonts named in its attributes.
/// Name the fallback fonts in the layout copy only, so typing and Undo keep the author's font.
private final class EditorLines: NSObject, NSTextContentStorageDelegate {
  var width: CGFloat?

  func textContentStorage(_ content: NSTextContentStorage, textParagraphWith range: NSRange)
    -> NSTextParagraph?
  {
    guard range.length > 0, let text = content.textStorage?.attributedSubstring(from: range),
      !text.string.utf8.allSatisfy({ $0 < 128 }),
      let font = text.attribute(.font, at: 0, effectiveRange: nil),
      let base = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
    else { return nil }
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
