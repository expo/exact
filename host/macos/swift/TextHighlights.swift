import AppKit

/// Keep the paint in the bitmap key even when only the search result changed.
struct MacHighlights: Hashable {
  private var spans: [ExactSceneFieldSpan] = []
  var isEmpty: Bool { spans.isEmpty }

  init() {}

  @MainActor init(_ host: SessionView, _ snapshot: Snapshot, _ id: UInt32) {
    let wire = snapshot.sideText(id, .fielddecorations)
    guard !wire.isEmpty else { return }
    guard let paint = fieldSpans(wire) else {
      host.presentRefusal("Invalid decoration spans")
      return
    }
    spans = paint
  }

  // The wire consists of consecutive UInt32 fields, with no padding.
  static func == (lhs: Self, rhs: Self) -> Bool {
    lhs.spans.withUnsafeBytes { a in rhs.spans.withUnsafeBytes { a.elementsEqual($0) } }
  }

  func hash(into hasher: inout Hasher) {
    spans.withUnsafeBytes { hasher.combine(bytes: $0) }
  }

  /// A collapsed space keeps the paint of the first character in the whitespace run.
  mutating func collapse(_ source: String, to shown: String) {
    guard !isEmpty, source.utf16.count != shown.utf16.count else { return }
    var units = shown.utf16.makeIterator()
    var next = units.next()
    var positions: [UInt32] = [0]
    var position: UInt32 = 0
    for unit in source.utf16 {
      if unit == next || (next == 10 && unit == 13)
        || (next == 32 && (unit == 9 || unit == 10 || unit == 12 || unit == 13))
      {
        position += 1
        next = units.next()
      }
      positions.append(position)
    }
    for i in spans.indices
    where Int(spans[i].end) < positions.count && spans[i].start < spans[i].end {
      spans[i].start = positions[Int(spans[i].start)]
      spans[i].end = positions[Int(spans[i].end)]
    }
  }

  @MainActor func apply(_ text: NSMutableAttributedString, _ dark: Bool) {
    text.paintSpans(spans) { packedNSColor(dark ? $1 : $0) }
  }
}

/// TextKit and the truncated tail draw background attributes. Core Text draws only glyphs.
@MainActor func drawHighlights(_ runs: MacInlineRuns, _ line: CTLine, in context: CGContext) {
  guard !runs.highlights.isEmpty else { return }
  let origin = context.textPosition
  for run in CTLineGetGlyphRuns(line) as! [CTRun] {
    guard
      let color = (CTRunGetAttributes(run) as NSDictionary)[NSAttributedString.Key.backgroundColor]
        as? NSColor, CTRunGetGlyphCount(run) > 0
    else { continue }
    var point = CGPoint.zero
    CTRunGetPositions(run, CFRange(location: 0, length: 1), &point)
    var ascent: CGFloat = 0
    var descent: CGFloat = 0
    let width = CTRunGetTypographicBounds(run, CFRange(), &ascent, &descent, nil)
    context.setFillColor(color.cgColor)
    context.fill(
      CGRect(
        x: origin.x + point.x, y: origin.y + point.y - descent,
        width: width, height: ascent + descent))
  }
}
