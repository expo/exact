import CoreText
import ExactAppModules

import enum ExactModules.ModuleCallError

#if os(iOS)
  import UIKit
  typealias Ink = UIColor
  typealias BodyFont = UIFont
#else
  import AppKit
  typealias Ink = NSColor
  typealias BodyFont = NSFont
#endif

final class ReadingTextModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [Sentence.tag: Sentence.factory { _, events in Sentence(events: events) }]
  }
}

private struct Part {
  let id: String
  let range: NSRange
}

private final class Document {
  let text: String
  var bases: [Part] = []
  var spans: [Part] = []
  var readings: [(Part, String)] = []

  init(_ runs: [ReadingRun]) throws {
    text = runs.map(\.base).joined()
    var edges = Set(text.indices.map { $0.utf16Offset(in: text) })
    edges.insert(text.utf16.count)
    var start = 0
    for run in runs {
      let length = run.base.utf16.count
      guard edges.contains(start + length) else {
        throw ModuleCallError.invalidArgument(
          field: "runs",
          detail: "Run \(run.id) ends inside a character. Keep the whole character in one run.")
      }
      let base = Part(id: run.id, range: NSRange(location: start, length: length))
      bases.append(base)
      if let ruby = run.reading, !ruby.isEmpty, length > 0 { readings.append((base, ruby)) }
      defer { start += length }
      guard !run.spans.isEmpty else { continue }
      var last = 0
      for span in run.spans.sorted(by: { $0.start < $1.start }) {
        guard let a = Int(exactly: span.start), let b = Int(exactly: span.end),
          a >= last, b > a, b <= length, edges.contains(start + a), edges.contains(start + b)
        else {
          throw ModuleCallError.invalidArgument(
            field: "spans",
            detail:
              "Give span \(span.id) of run \(run.id) whole characters in UTF-16 offsets without overlap."
          )
        }
        spans.append(Part(id: span.id, range: NSRange((start + a)..<(start + b))))
        last = b
      }
    }
  }
}

private struct ReadingSize {
  let points: CGFloat
  let reference: BodyFont.TextStyle?

  init(_ raw: String) throws {
    let value = raw.lowercased().trimmingCharacters(in: .whitespacesAndNewlines)
    let invalid = ModuleCallError.invalidArgument(
      field: "font-size", detail: "Use a positive px size or -exact-scaled(21px, -exact-headline).")
    var length = value
    if value.hasPrefix("-exact-scaled("), value.hasSuffix(")") {
      let parts = value.dropFirst("-exact-scaled(".count).dropLast().components(separatedBy: ",")
      let styles: [String: BodyFont.TextStyle] = [
        "-exact-large-title": .largeTitle, "-exact-title1": .title1, "-exact-title2": .title2,
        "-exact-title3": .title3, "-exact-headline": .headline, "-exact-subheadline": .subheadline,
        "-exact-body": .body, "-exact-callout": .callout, "-exact-footnote": .footnote,
        "-exact-caption1": .caption1, "-exact-caption2": .caption2,
      ]
      guard parts.count == 2,
        let style = styles[parts[1].trimmingCharacters(in: .whitespacesAndNewlines)]
      else { throw invalid }
      reference = style
      length = parts[0].trimmingCharacters(in: .whitespacesAndNewlines)
    } else {
      reference = nil
    }
    let number = length.dropLast(2)
    guard length.hasSuffix("px"), number.last != ".",
      number.utf8.allSatisfy({ (48...57).contains($0) || $0 == 46 }),
      let size = Double(number), size.isFinite, size > 0
    else { throw invalid }
    points = size
  }
}

private func readingFamilies(_ raw: String) throws -> [String] {
  let trim = CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "\"'"))
  let names = raw.components(separatedBy: ",").map { $0.trimmingCharacters(in: trim) }
    .filter { !$0.isEmpty }
  let reserved = [
    "inherit", "initial", "revert", "revert-layer", "unset", "serif", "sans-serif", "monospace",
    "system-ui", "cursive", "fantasy", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded",
    "emoji", "math", "fangsong",
  ]
  if names.isEmpty || names.contains(where: { reserved.contains($0.lowercased()) }) {
    throw ModuleCallError.invalidArgument(
      field: "font-family",
      detail: "List installed font names separated by commas. Received \(raw).")
  }
  return names
}

private func readingFont(_ families: [String], size: CGFloat) -> BodyFont {
  for name in families {
    let descriptor = CTFontDescriptorCreateWithAttributes(
      [kCTFontFamilyNameAttribute: name, kCTFontTraitsAttribute: [kCTFontWeightTrait: 0]]
        as CFDictionary)
    let candidate = CTFontCreateWithFontDescriptor(descriptor, size, nil)
    // Core Text substitutes a different family when the requested one is missing.
    if (CTFontCopyFamilyName(candidate) as String).caseInsensitiveCompare(name) == .orderedSame {
      return candidate as BodyFont
    }
    if let face = BodyFont(name: name, size: size) { return face }
  }
  return .systemFont(ofSize: size)
}

final class Sentence: LocalReadingText_ReadingText {
  private let page = ReadingView()
  private var props: Props?
  private var document: Document?
  private var families: [String] = []
  private var size: ReadingSize?
  private var foreground: Ink?
  #if os(iOS)
    private var preferred: UIContentSizeCategory?
    private var textSize: UIContentSizeCategory {
      page.traitCollection.preferredContentSizeCategory
    }
  #else
    private var preferred: BodyFont?
    private var textSize: BodyFont { page.bodyFont }
  #endif
  private var body: BodyFont?
  private var label: (line: NSAttributedString, visible: Int)?
  private var reported = CGSize.zero
  private var marks: [Part] = []
  private var color: Ink?
  override var view: ExactNativeView { page }
  #if os(macOS)
    override var keyView: NSView? { page.text.isSelectable ? page.text : nil }
  #endif

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    page.prepare(self)
  }

  override func update(_ next: Props) throws {
    guard next.scale > 0, next.scale <= 1 else {
      throw ModuleCallError.invalidArgument(
        field: "scale", detail: "Use a number above 0 and up to 1.")
    }
    let fill = try next.highlightColor.map { try paint($0, field: "highlightColor") }
    let nextFamilies = try next.fontFamily.map(readingFamilies) ?? []
    let nextSize = try next.fontSize.map(ReadingSize.init)
    let ink: Ink?
    switch next.color?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
    case nil, "-exact-label": ink = nil
    case "-exact-secondary-label":
      #if os(iOS)
        ink = .secondaryLabel
      #else
        ink = .secondaryLabelColor
      #endif
    case let raw?: ink = try paint(raw, field: "color")
    }
    // Canonically equivalent bases can have different span offsets.
    let sameRuns = props?.runs.elementsEqual(next.runs) {
      $0 == $1 && $0.base.utf16.elementsEqual($1.base.utf16)
    }
    let replace = sameRuns != true || props?.singleLine != next.singleLine
    if replace { document = try Document(next.runs) }
    let restyle =
      replace || props?.scale != next.scale || props?.lang != next.lang
      || props?.fontFamily != next.fontFamily || props?.fontSize != next.fontSize
      || props?.color != next.color
    families = nextFamilies
    size = nextSize
    foreground = ink
    let reveal = restyle || props?.revealed != next.revealed
    props = next
    guard let document else { return }
    let marked = Set(next.highlighted ?? [])
    marks = (document.bases + document.spans).filter { marked.contains($0.id) }
    color = fill
    if restyle || (reveal && next.singleLine) {
      style(replace: replace)
    } else if reveal {
      annotate()
    }
    page.refresh()
  }

  private func style(replace: Bool, traitsChanged: Bool = false) {
    guard let document, let props else { return }
    let base = page.bodyFont
    preferred = textSize
    var font = base
    if size != nil || props.fontFamily != nil {
      font = readingFont(families, size: size?.points ?? base.pointSize)
      #if os(iOS)
        if let reference = size?.reference {
          font = UIFontMetrics(forTextStyle: reference).scaledFont(
            for: font, compatibleWith: page.traitCollection)
        }
      #endif
    }
    if traitsChanged && font == body { return }
    body = font
    let paragraph = NSMutableParagraphStyle()
    // TextKit reserves the horizontal advance of ruby but uses the base font for line height.
    let room = document.readings.isEmpty ? 0 : ceil((font.ascender - font.descender) * props.scale)
    paragraph.lineSpacing = room
    page.inset(room)
    let storage = page.storage
    if replace { page.clearSelection() }
    page.setSingleLine(props.singleLine)
    storage.beginEditing()
    if props.singleLine {
      // Keep UTF-16 offsets intact when flattening hard line breaks.
      storage.mutableString.setString(
        String(
          decoding: document.text.utf16.map { unit in
            if let scalar = UnicodeScalar(unit), CharacterSet.newlines.contains(scalar) {
              return 32
            }
            return unit
          }, as: UTF16.self))
    } else if replace {
      storage.mutableString.setString(document.text)
    }
    var attributes: [NSAttributedString.Key: Any] = [
      .font: font, .foregroundColor: foreground ?? page.ink, .paragraphStyle: paragraph,
    ]
    attributes[.init(kCTLanguageAttributeName as String)] = props.lang
    storage.setAttributes(
      attributes,
      range: NSRange(location: 0, length: storage.length))
    annotate()
    storage.endEditing()
    label = props.singleLine ? (NSAttributedString(attributedString: storage), storage.length) : nil
    if props.singleLine { reported.width = 0 }
  }

  private func annotate() {
    guard let document, let props else { return }
    let visible = Set(props.revealed)
    let storage = page.storage
    storage.beginEditing()
    var spoken: [String] = []
    for (base, reading) in document.readings {
      var attributes: [CFString: Any] = [kCTRubyAnnotationSizeFactorAttributeName: props.scale]
      if visible.contains(base.id) {
        if !props.singleLine {
          spoken.append("\((document.text as NSString).substring(with: base.range)) \(reading)")
        }
      } else {
        attributes[kCTForegroundColorAttributeName] = Ink.clear.cgColor
      }
      let ruby = CTRubyAnnotationCreateWithAttributes(
        .auto, props.singleLine ? .none : .auto, .before, reading as CFString,
        attributes as CFDictionary)
      storage.addAttribute(
        NSAttributedString.Key(kCTRubyAnnotationAttributeName as String),
        value: ruby, range: base.range)
    }
    storage.endEditing()
    page.describe(spoken.isEmpty ? nil : spoken.joined(separator: ", "))
  }

  // Measure the ellipsis with the prefix. A break may divide plain text, never a ruby base.
  private func fit(_ line: NSAttributedString, document: Document, width: CGFloat) -> Int {
    func fits(_ value: NSAttributedString) -> Bool {
      CTLineGetTypographicBounds(CTLineCreateWithAttributedString(value), nil, nil, nil) <= width
    }
    let storage = page.storage
    if fits(line) {
      storage.setAttributedString(line)
      return line.length
    }
    var attributes = line.attributes(at: 0, effectiveRange: nil)
    attributes.removeValue(forKey: NSAttributedString.Key(kCTRubyAnnotationAttributeName as String))
    let ellipsis = NSAttributedString(string: "…", attributes: attributes)
    let text = line.string
    var readings = document.readings[...]
    let cuts = text.indices.compactMap { index -> Int? in
      let offset = index.utf16Offset(in: text)
      while let first = readings.first, NSMaxRange(first.0.range) <= offset {
        readings.removeFirst()
      }
      if let first = readings.first, first.0.range.location < offset { return nil }
      return offset
    }
    var low = 0
    var high = cuts.count
    // Preserve a line fragment even when the ellipsis itself cannot fit.
    var best = NSAttributedString(string: "\u{200B}", attributes: attributes)
    while low < high {
      let mid = (low + high) / 2
      let candidate = NSMutableAttributedString(
        attributedString: line.attributedSubstring(from: NSRange(0..<cuts[mid])))
      candidate.append(ellipsis)
      if fits(candidate) {
        best = candidate
        low = mid + 1
      } else {
        high = mid
      }
    }
    storage.setAttributedString(best)
    return max(0, best.length - 1)
  }

  func layout() {
    guard page.bounds.width > 0 else { return }
    if (size == nil || size?.reference != nil) && preferred != textSize {
      style(replace: false, traitsChanged: true)
    }
    if let line = label?.line, let document, reported.width != page.bounds.width {
      let visible = fit(line, document: document, width: page.bounds.width)
      label?.visible = visible
    }
    let size = CGSize(width: page.bounds.width, height: max(1, ceil(page.measuredHeight)))
    if reported != size {
      reported = size
      events.intrinsicSize(size)
    }
  }

  private func boxes(_ part: Part, _ visit: (CGRect) -> Void) {
    let end = label?.visible ?? page.storage.length
    guard part.range.location < end, let manager = page.text.textLayoutManager,
      let a = manager.location(manager.documentRange.location, offsetBy: part.range.location),
      let b = manager.location(a, offsetBy: min(part.range.length, end - part.range.location)),
      let range = NSTextRange(location: a, end: b)
    else { return }
    manager.enumerateTextSegments(in: range, type: .standard, options: .rangeNotRequired) {
      _, rect, _, _ in
      visit(rect.offsetBy(dx: self.page.origin.x, dy: self.page.origin.y))
      return true
    }
  }

  func draw(_ context: CGContext, accent: Ink) {
    guard !marks.isEmpty, let font = body else { return }
    context.setFillColor((color ?? accent.withAlphaComponent(0.25)).cgColor)
    for part in marks {
      boxes(part) { rect in
        context.addRect(
          CGRect(
            x: rect.minX, y: rect.midY - font.pointSize / 2, width: rect.width,
            height: font.pointSize))
      }
    }
    context.fillPath()
  }

  func lookupActions<Action>(
    addingTo actions: [Action]?, make: (String, @escaping () -> Bool) -> Action
  ) -> [Action]? {
    guard let document, props?.singleLine == false, !document.spans.isEmpty else { return actions }
    let text = document.text as NSString
    var result = actions ?? []
    for (index, span) in document.spans.enumerated() {
      let name = "\(text.substring(with: span.range)) \(index + 1)"
      result.append(
        make(name) { [weak self, weak document] in
          // VoiceOver can keep an action after the view has changed sentences.
          guard let self, let document, self.document === document else { return false }
          do {
            try self.emitActivated(span.id)
            return true
          } catch {
            return false
          }
        })
    }
    return result
  }

  func span(at point: CGPoint) -> String? {
    guard let document else { return nil }
    for span in document.spans {
      var hit = false
      boxes(span) { hit = hit || $0.contains(point) }
      if hit { return span.id }
    }
    return nil
  }
}

private func paint(_ raw: String, field: String) throws -> Ink {
  let value = raw.lowercased().trimmingCharacters(in: .whitespacesAndNewlines)
  func hex(_ text: String) -> Ink? {
    let digits = text.trimmingCharacters(in: .whitespacesAndNewlines)
    guard digits.first == "#", [4, 5, 7, 9].contains(digits.count),
      digits.dropFirst().allSatisfy(\.isHexDigit)
    else { return nil }
    var bytes = String(digits.dropFirst())
    if bytes.count < 6 { bytes = bytes.map { "\($0)\($0)" }.joined() }
    guard let rgba = UInt32(bytes + (bytes.count == 6 ? "ff" : ""), radix: 16) else { return nil }
    func component(_ shift: Int) -> CGFloat { CGFloat((rgba >> shift) & 255) / 255 }
    return Ink(red: component(24), green: component(16), blue: component(8), alpha: component(0))
  }
  if let single = hex(value) { return single }
  let pair = value.dropFirst("light-dark(".count).dropLast().components(separatedBy: ",")
  guard value.hasPrefix("light-dark("), value.hasSuffix(")"), pair.count == 2,
    let light = hex(pair[0]), let dark = hex(pair[1])
  else {
    throw ModuleCallError.invalidArgument(
      field: field,
      detail: "Use a hex color or light-dark() with two hex colors.")
  }
  #if os(iOS)
    return Ink { $0.userInterfaceStyle == .dark ? dark : light }
  #else
    return Ink(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light }
  #endif
}
