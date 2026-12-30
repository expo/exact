#if canImport(UIKit)
  import UIKit
  typealias MarkdownView = UIView
  typealias MarkdownFont = UIFont
  typealias MarkdownColor = UIColor
#else
  import AppKit
  typealias MarkdownView = NSView
  typealias MarkdownFont = NSFont
  typealias MarkdownColor = NSColor
#endif

extension NSAttributedString.Key {
  static let markdownCode = NSAttributedString.Key("ExactMarkdownCode")
  // Keep the source and its line height while drawing a divider over the markers.
  static let markdownRule = NSAttributedString.Key("ExactMarkdownRule")
}

struct MarkdownStyle: Sendable {
  let paragraphs: [[Int]]
  let content: [Int]
  let spans: [(NSRange, Int, String)]
  let hidden: [[Int]]
  let tasks: [MarkdownTask]
  let taskSyntax: IndexSet
  let markers: [MarkdownMarker]
  let rules: [NSRange]
  let code: [NSRange]

  init?(_ source: String, _ selection: NSRange?) {
    guard let result = runMarkdown(source, selection.map { [$0] } ?? []),
      let paragraphs = result["p"] as? [[Int]], let spans = result["s"] as? [[Any]],
      let content = result["content"] as? [Int], content.count == paragraphs.count,
      let hidden = result["h"] as? [[Int]], let replaced = result["r"] as? [[Any]]
    else { return nil }
    let length = source.utf16.count
    func valid(_ start: Int, _ end: Int) -> Bool {
      0 <= start && start <= end && end <= length
    }
    guard paragraphs.allSatisfy({ $0.count == 6 && valid($0[0], $0[1]) }),
      hidden.allSatisfy({ $0.count == 2 && valid($0[0], $0[1]) })
    else { return nil }
    for row in spans {
      guard row.count == 4, let start = row[0] as? Int, let end = row[1] as? Int,
        valid(start, end)
      else { return nil }
    }
    self.paragraphs = paragraphs
    (tasks, taskSyntax) = MarkdownTask.read(source, paragraphs, content, hidden, spans)
    self.content = content
    self.hidden = hidden
    self.code = paragraphs.compactMap { p in
      guard p.count == 6, p[2] == 7 else { return nil }
      // The newline gives a final empty code line its TextKit fragment.
      let end = p[1] < length ? p[1] + 1 : p[1]
      return p[0] < end ? NSRange(p[0]..<end) : nil
    }
    var markers: [MarkdownMarker] = []
    for row in replaced where row.count == 4 && row[2] as? Int == 0 {
      if let start = row[0] as? Int, let end = row[1] as? Int, start < end, valid(start, end) {
        markers.append(MarkdownMarker(range: NSRange(start..<end), quote: false))
      }
    }
    // The styler merges adjacent hidden delimiters. Reserve just the quote sign,
    // even when a heading or emphasis opener follows it without a space.
    let text = source as NSString
    for pair in hidden where pair[0] < pair[1] && text.character(at: pair[0]) == 0x3E {
      var start = pair[0]
      while start > 0 && text.character(at: start - 1) == 0x20 { start -= 1 }
      guard start == 0 || text.character(at: start - 1) == 0x0A else { continue }
      for offset in pair[0]..<pair[1] {
        let unit = text.character(at: offset)
        if unit == 0x20 || unit == 0x09 { continue }
        guard unit == 0x3E else { break }
        markers.append(MarkdownMarker(range: NSRange(location: offset, length: 1), quote: true))
      }
    }
    self.markers = markers
    self.rules = replaced.compactMap { row in
      guard row.count == 4, row[2] as? Int == 3,
        let start = row[0] as? Int, let end = row[1] as? Int, start < end, valid(start, end)
      else { return nil }
      return NSRange(start..<end)
    }
    self.spans = spans.compactMap { row in
      guard row.count == 4, let start = row[0] as? Int, let end = row[1] as? Int,
        let flags = row[2] as? Int, let href = row[3] as? String
      else { return nil }
      return (NSRange(location: start, length: end - start), flags, href)
    }
  }
  private static let hiddenAttributes: [NSAttributedString.Key: Any] = [
    .font: MarkdownFont.systemFont(ofSize: 0.01), .foregroundColor: MarkdownColor.clear,
  ]

  @MainActor func paint(
    _ storage: NSMutableAttributedString, _ font: MarkdownFont, _ color: MarkdownColor,
    _ paragraph: NSParagraphStyle, live: Bool = true, url: (String) -> URL?
  ) {
    let base: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
    let mono = MarkdownFont.monospacedSystemFont(ofSize: font.pointSize, weight: .regular)
    #if canImport(UIKit)
      let secondary = UIColor.secondaryLabel
    #else
      let secondary = NSColor.secondaryLabelColor
    #endif
    var headings: [Int: MarkdownFont] = [:]
    struct Variant: Hashable {
      let face: ObjectIdentifier
      let mask: Int
    }
    var converted: [Variant: MarkdownFont] = [:]
    func derive(_ face: MarkdownFont, _ mask: Int) -> MarkdownFont {
      let key = Variant(face: ObjectIdentifier(face), mask: mask)
      if let hit = converted[key] { return hit }
      #if canImport(UIKit)
        var traits = face.fontDescriptor.symbolicTraits
        if mask & 1 != 0 { traits.insert(.traitBold) }
        if mask & 2 != 0 { traits.insert(.traitItalic) }
        let out =
          face.fontDescriptor.withSymbolicTraits(traits).map {
            UIFont(descriptor: $0, size: face.pointSize)
          } ?? face
      #else
        let fm = NSFontManager.shared
        var out = face
        if mask & 1 != 0 { out = fm.convert(out, toHaveTrait: .boldFontMask) }
        if mask & 2 != 0 { out = fm.convert(out, toHaveTrait: .italicFontMask) }
      #endif
      converted[key] = out
      return out
    }
    storage.beginEditing()
    // Clear the attributes we own without disturbing attachments or input services.
    let whole = NSRange(location: 0, length: storage.length)
    storage.removeAttribute(.link, range: whole)
    storage.removeAttribute(.strikethroughStyle, range: whole)
    storage.addAttribute(.paragraphStyle, value: paragraph, range: whole)
    storage.removeAttribute(.markdownRule, range: whole)
    storage.removeAttribute(.markdownCode, range: whole)
    storage.addAttributes(base, range: whole)
    for p in paragraphs where p.count == 6 {
      let range = NSRange(p[0]..<p[1])
      guard range.length > 0 else { continue }
      if p[5] > 0 { storage.addAttribute(.foregroundColor, value: secondary, range: range) }
      switch p[2] {
      case 1:
        let size = font.pointSize * max(1, 1.7 - CGFloat(p[3]) * 0.15)
        let heading = headings[p[3]] ?? MarkdownFont.boldSystemFont(ofSize: size)
        headings[p[3]] = heading
        storage.addAttribute(.font, value: heading, range: range)
      case 4 where p[3] == 1:
        storage.addAttribute(
          .strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: range)
      case 6, 9:
        storage.addAttribute(.font, value: mono, range: range)
      default: break
      }
    }
    for range in code {
      storage.addAttributes([.font: mono, .markdownCode: true], range: range)
    }
    for (range, bits, href) in spans where range.length > 0 {
      if bits & 7 != 0 {
        let start =
          bits & 4 != 0
          ? mono
          : (storage.attribute(.font, at: range.location, effectiveRange: nil) as? MarkdownFont
            ?? font)
        let mask = bits & 3
        storage.addAttribute(.font, value: mask == 0 ? start : derive(start, mask), range: range)
      }
      if bits & 8 != 0 {
        storage.addAttribute(
          .strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: range)
      }
      if bits & 16 != 0, let url = url(href) {
        storage.addAttribute(.link, value: url, range: range)
      }
      if bits & 64 != 0 { storage.addAttribute(.foregroundColor, value: secondary, range: range) }
    }
    for pair in hidden where pair.count == 2 {
      storage.addAttributes(
        Self.hiddenAttributes, range: NSRange(location: pair[0], length: pair[1] - pair[0]))
    }
    if live {
      for marker in markers {
        storage.addAttributes(
          [.font: font, .foregroundColor: MarkdownColor.clear], range: marker.range)
      }
      for task in tasks {
        // Keep the same room when the caret reveals other syntax in this line.
        storage.addAttributes(
          [.font: font, .foregroundColor: MarkdownColor.clear], range: task.boxRange)
      }
    }
    // Measure the rendered marker, including spacing and any hidden syntax.
    for (p, content) in zip(paragraphs, content)
    where p.count == 6 && (2...4).contains(p[2]) && p[0] < content && content <= p[1] {
      let marker = storage.attributedSubstring(from: NSRange(p[0]..<content))
      let list = paragraph.mutableCopy() as! NSMutableParagraphStyle
      if p[2] == 4 {
        list.fitTask(marker)
      } else {
        list.headIndent = list.firstLineHeadIndent + marker.size().width
      }
      storage.addAttribute(.paragraphStyle, value: list, range: NSRange(p[0]..<p[1]))
    }
    for range in rules {
      storage.addAttributes(
        [.foregroundColor: MarkdownColor.clear, .markdownRule: true], range: range)
    }
    storage.endEditing()
  }
}

struct MarkdownMarker: Sendable, Equatable {
  let range: NSRange
  let quote: Bool

  @MainActor func frame(_ layout: NSTextLayoutManager, _ origin: CGPoint) -> CGRect? {
    guard let content = layout.textContentManager,
      let start = content.location(content.documentRange.location, offsetBy: range.location),
      let end = content.location(start, offsetBy: range.length),
      let span = NSTextRange(location: start, end: end)
    else { return nil }
    var frame: CGRect?
    // TextKit resolves the neutral prefix against the line's writing direction.
    layout.enumerateTextSegments(in: span, type: .standard, options: [.rangeNotRequired]) {
      _, rect, _, _ in
      guard !rect.isEmpty, !rect.isInfinite else { return false }
      let width = quote ? 2 : min(rect.width, rect.height / 4)
      let height = quote ? rect.height : width
      frame = CGRect(
        x: origin.x + rect.midX - width / 2, y: origin.y + rect.midY - height / 2,
        width: width, height: height)
      return false
    }
    return frame
  }
}

@MainActor final class MarkdownMarkerView: MarkdownView {
  #if canImport(UIKit)
    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool { false }
  #else
    private var ink = NSColor.clear { didSet { refreshInk() } }

    override func viewDidChangeEffectiveAppearance() {
      super.viewDidChangeEffectiveAppearance()
      refreshInk()
    }

    private func refreshInk() {
      effectiveAppearance.performAsCurrentDrawingAppearance {
        layer?.backgroundColor = ink.cgColor
      }
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
  #endif

  static func place(
    _ markers: [MarkdownMarker], in area: MarkdownView, layout: NSTextLayoutManager,
    origin: CGPoint, color: MarkdownColor
  ) {
    var held = area.subviews.compactMap { $0 as? MarkdownMarkerView }[...]
    for marker in markers {
      guard let frame = marker.frame(layout, origin) else { continue }
      let mark = held.popFirst() ?? MarkdownMarkerView(frame: frame)
      if mark.frame != frame { mark.frame = frame }
      #if canImport(UIKit)
        let layer = mark.layer
        mark.backgroundColor = marker.quote ? .secondaryLabel : color
      #else
        mark.wantsLayer = true
        guard let layer = mark.layer else { continue }
        mark.ink = marker.quote ? .secondaryLabelColor : color
      #endif
      layer.cornerRadius = frame.width / 2
      if mark.superview == nil { area.addSubview(mark) }
    }
    for mark in held { mark.removeFromSuperview() }
  }
}
