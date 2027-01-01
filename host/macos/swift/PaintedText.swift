import AppKit

/// A line of text as a paragraph draws it, from the top left of the paragraph.
struct MacPaintedLine {
  let line: CTLine
  /// Where the line's own offsets begin in the text of the paragraph.
  let start: Int
  let range: NSRange
  let x, top, height: CGFloat
}

/// The words of a paragraph as its app wrote them. A selection counts in these.
struct MacWrittenWords {
  private(set) var text = ""
  /// How many characters of the words come before each place in the drawn text. Empty if the two
  /// texts are the same.
  private var places: [Int] = []

  init(_ drawn: NSAttributedString) {
    let all = NSRange(location: 0, length: drawn.length)
    guard hasStandIns(drawn, all) else {
      text = drawn.string
      return
    }
    places = [0]
    drawn.enumerateAttributes(in: all) { _, run, _ in
      let step = hasStandIns(drawn, run) ? 1 : run.length
      for at in stride(from: run.location, to: NSMaxRange(run), by: step) {
        let words = pageLabel(drawn, NSRange(location: at, length: step))
        let before = places[at]
        places += (1...step).map { step == 1 ? before + words.utf16.count : before + $0 }
        text += words
      }
    }
  }

  func written(_ place: Int) -> Int { places.isEmpty ? place : places[place] }

  /// The range in the drawn text of a range of the words.
  func drawn(_ range: NSRange) -> NSRange {
    guard !places.isEmpty else { return range }
    func place(_ index: Int) -> Int { places.firstIndex { $0 >= index } ?? places.count - 1 }
    let start = place(range.location)
    return NSRange(location: start, length: max(0, place(NSMaxRange(range)) - start))
  }
}

/// The part of a paragraph that is selected. The paragraph paints it (LLP 1252.000 D1).
@MainActor struct MacPaintedSelection {
  fileprivate(set) weak var host: SessionView?
  fileprivate(set) var id: UInt32 = 0
  fileprivate(set) var takesPointer = false
  fileprivate(set) var range = NSRange()
  fileprivate var words: MacWrittenWords?
  fileprivate var shown: (words: NSRange, active: Bool)?
  fileprivate(set) var active = false
}

extension SceneTextView {
  /// Lets the paragraph show a selection, or ends that with nil.
  func offerSelection(_ host: SessionView?, _ id: UInt32, takesPointer: Bool) {
    if host == nil || painted.id != id { select(NSRange(), active: false) }
    (painted.host, painted.id, painted.takesPointer) = (host, id, takesPointer)
    (painted.words, painted.shown) = (nil, nil)
  }

  /// Leaves the selection to the text view of the paragraph, if it has one.
  func withdrawSelection(_ id: UInt32 = 0) { offerSelection(nil, id, takesPointer: false) }

  var paintsSelection: Bool { painted.range.length > 0 }

  /// Whether a selection of the page can cover this paragraph.
  var joinsSelection: Bool { painted.host != nil || groupReader(self) != nil }

  var selectionNode: UInt32 { painted.id }

  /// The text that is drawn. It can have signs that hold room, and pills.
  private var drawnText: NSAttributedString? {
    groupReader(self)?.textStorage ?? label.map { readerText($0) }
  }

  private var written: MacWrittenWords {
    if let words = painted.words { return words }
    let words = MacWrittenWords(drawnText ?? NSAttributedString())
    painted.words = words
    return words
  }

  var selectionWords: String { written.text }

  /// The words with their fonts, so that the keys go from line to line as the paragraph shows them.
  var styledSelectionWords: NSAttributedString {
    guard let text = drawnText, text.length > 0 else { return NSAttributedString() }
    guard selectionWords != text.string else { return NSAttributedString(attributedString: text) }
    var attributes = text.attributes(at: 0, effectiveRange: nil)
    attributes[.attachment] = nil
    let labels = NSMutableAttributedString(string: selectionWords, attributes: attributes)
    markPagePills(text, labels, written.written)
    return labels
  }

  /// The place in the words nearest to a point.
  func selectionIndex(at point: CGPoint) -> Int {
    guard let text = drawnText else { return 0 }
    var index = insertion(at: point)
    if let reader = groupReader(self) {
      let found = reader.characterIndexForInsertion(at: reader.convert(point, from: self))
      index = found == NSNotFound ? 0 : min(found, text.length)
    }
    return written.written(index)
  }

  func selectionBox(of range: NSRange) -> CGRect? {
    let range = written.drawn(range)
    guard let reader = groupReader(self), let window else { return boxes(of: range).first }
    let screen = reader.firstRect(forCharacterRange: range, actualRange: nil)
    return convert(window.convertFromScreen(screen), from: nil)
  }

  /// Shows a selection of the words.
  func selectWords(_ range: NSRange, active: Bool) {
    // A text view of its own can change what it selects.
    if let shown = painted.shown, shown == (range, active), groupReader(self) == nil { return }
    select(range.length > 0 ? written.drawn(range) : NSRange(), active: active)
    painted.shown = (range, active)
  }

  func select(_ range: NSRange, active: Bool) {
    if let reader = groupReader(self) {
      if reader.selectedRange() != range { reader.setSelectedRange(range) }
      return
    }
    let next = range.length > 0 ? range : NSRange()
    guard next != painted.range || (next.length > 0 && active != painted.active) else { return }
    (painted.range, painted.active) = (next, active)
    invalidateDisplay()
  }

  var paintedLines: [MacPaintedLine] {
    guard let label else { return [] }
    if let (line, origin) = singleLine(label, .black) {
      let metrics = macLineMetrics(line, label.lineHeight)
      let range = NSRange(location: 0, length: label.text.utf16.count)
      return [
        MacPaintedLine(
          line: line, start: 0, range: range, x: origin.x, top: origin.y - metrics.baseline,
          height: metrics.height)
      ]
    }
    let source = readerText(label)
    let text = source.string as NSString
    let (lines, origins) = textLines(label, source)
    let rect = label.contentRect(bounds)
    let shortened = truncates(label, lines, origins.count) ? origins.count - 1 : nil
    return origins.enumerated().map { i, origin in
      let metrics = macLineMetrics(lines[i], label.lineHeight)
      let drawn = CTLineGetStringRange(lines[i])
      let top = origin.y - metrics.baseline
      let whole = MacPaintedLine(
        line: lines[i], start: 0, range: NSRange(location: drawn.location, length: drawn.length),
        x: origin.x, top: top, height: metrics.height)
      guard i == shortened else { return whole }
      // The last line goes on to the ellipsis, where the frame's own line wraps.
      let end =
        label.cutsMiddle
        ? text.length : macTruncationEnd(lines, from: i, width: rect.width, text: text)
      let range = NSRange(location: drawn.location, length: end - drawn.location)
      let token = NSAttributedString(
        string: "\u{2026}",
        attributes: source.attributes(at: drawn.location, effectiveRange: nil))
      guard
        let line = CTLineCreateTruncatedLine(
          CTLineCreateWithAttributedString(source.attributedSubstring(from: range)), rect.width,
          label.cutsMiddle ? .middle : .end, CTLineCreateWithAttributedString(token))
      else { return whole }
      let room = rect.width - metrics.width + CTLineGetTrailingWhitespaceWidth(lines[i])
      let flush = room > 0 ? min(1, max(0, (origin.x - rect.minX) / room)) : 0
      return MacPaintedLine(
        line: line, start: drawn.location, range: range,
        x: rect.minX + CTLineGetPenOffsetForFlush(line, flush, rect.width), top: top,
        height: metrics.height)
    }
  }

  /// The place between two characters that is nearest to a point.
  func insertion(at point: CGPoint) -> Int {
    let lines = paintedLines
    guard let first = lines.first, let last = lines.last, let label else { return 0 }
    if point.y < first.top { return 0 }
    if point.y >= last.top + last.height { return readerText(label).length }
    let line = lines.first { point.y < $0.top + $0.height } ?? last
    let index = CTLineGetStringIndexForPosition(
      line.line, CGPoint(x: point.x - line.x, y: 0))
    guard index != kCFNotFound else { return line.range.location }
    var end = NSMaxRange(line.range)
    let text = readerText(label).string as NSString
    while end > line.range.location, end <= text.length,
      [10, 13, 0x2028].contains(text.character(at: end - 1))
    { end -= 1 }
    return min(max(line.range.location, line.start + index), end)
  }

  /// The boxes of the characters of a range. A line that the range goes on from is filled to its
  /// end.
  func boxes(of range: NSRange) -> [CGRect] {
    guard let label, range.length > 0 else { return [] }
    let content = label.contentRect(bounds)
    var boxes: [CGRect] = []
    for line in paintedLines {
      let part = NSIntersectionRange(range, line.range)
      guard part.length > 0 else { continue }
      let count = boxes.count
      for run in CTLineGetGlyphRuns(line.line) as! [CTRun] {
        let glyphs = CTRunGetGlyphCount(run)
        var indices = [CFIndex](repeating: 0, count: glyphs)
        var places = [CGPoint](repeating: .zero, count: glyphs)
        var advances = [CGSize](repeating: .zero, count: glyphs)
        CTRunGetStringIndices(run, CFRange(), &indices)
        CTRunGetPositions(run, CFRange(), &places)
        CTRunGetAdvances(run, CFRange(), &advances)
        var (left, right) = (CGFloat.infinity, -CGFloat.infinity)
        for i in 0..<glyphs where NSLocationInRange(line.start + indices[i], part) {
          left = min(left, places[i].x)
          right = max(right, places[i].x + advances[i].width)
        }
        guard left < right else { continue }
        let box = CGRect(x: line.x + left, y: line.top, width: right - left, height: line.height)
        if boxes.count > count, let last = boxes.last, abs(last.maxX - box.minX) < 0.5 {
          boxes[boxes.count - 1] = last.union(box)
        } else {
          boxes.append(box)
        }
      }
      if NSMaxRange(range) > NSMaxRange(line.range), label.alignment != .right,
        boxes.count > count, boxes[boxes.count - 1].maxX < content.maxX
      {
        boxes[boxes.count - 1].size.width = content.maxX - boxes[boxes.count - 1].minX
      }
    }
    return boxes
  }

  /// Fills the background of what is selected. The context counts up from the bottom.
  func fillSelection(in context: CGContext) {
    guard paintsSelection else { return }
    context.saveGState()
    defer { context.restoreGState() }
    macViewAppearance(self).performAsCurrentDrawingAppearance {
      let colour: NSColor =
        painted.active
        ? .selectedTextBackgroundColor : .unemphasizedSelectedTextBackgroundColor
      context.setFillColor(colour.cgColor)
    }
    context.fill(
      boxes(of: painted.range).map {
        CGRect(x: $0.minX, y: bitmapHeight - $0.maxY, width: $0.width, height: $0.height)
      })
  }

  /// Whether a point is on text that can be selected.
  func takesSelection(_ point: NSPoint) -> Bool {
    painted.host != nil && painted.takesPointer && !isHidden && frame.contains(point)
  }

  fileprivate var showsBeam: Bool { painted.host != nil && painted.takesPointer }

  private var page: MacPageReader? { painted.host.map(MacPageReader.of) }

  override func mouseDown(with event: NSEvent) {
    guard painted.host != nil, let page else { return super.mouseDown(with: event) }
    if event.modifierFlags.contains(.control) { return rightMouseDown(with: event) }
    page.press(self, event)
  }

  /// The menu of the app, for this text or a box around it, comes before the system's.
  override func rightMouseDown(with event: NSEvent) {
    if let host = painted.host {
      host.flushPendingFocusOut()
      let point = host.convert(event.locationInWindow, from: nil)
      if host.triggerContextMenu(for: painted.id, at: point, event) { return }
    }
    super.rightMouseDown(with: event)
  }

  override func menu(for event: NSEvent) -> NSMenu? {
    guard painted.host != nil, let page else { return super.menu(for: event) }
    return page.menu(for: event, in: self)
  }

  override func quickLook(with event: NSEvent) {
    guard painted.host != nil, let page else { return super.quickLook(with: event) }
    page.lookUp(event, in: self)
  }

  // What a paragraph with a text view of its own tells assistive technology about its characters.
  // It counts in the words that the app wrote.

  private var offers: Bool { painted.host != nil }

  private var words: String { selectionWords }

  private func within(_ range: NSRange) -> NSRange? {
    range.location >= 0 && range.length >= 0 && NSMaxRange(range) <= words.utf16.count
      ? range : nil
  }

  private func drawn(_ range: NSRange) -> NSRange? { within(range).map { written.drawn($0) } }

  private func written(_ range: NSRange) -> NSRange {
    let start = written.written(range.location)
    return NSRange(location: start, length: written.written(NSMaxRange(range)) - start)
  }

  override func accessibilityNumberOfCharacters() -> Int {
    offers ? words.utf16.count : super.accessibilityNumberOfCharacters()
  }

  override func accessibilityVisibleCharacterRange() -> NSRange {
    offers
      ? NSRange(location: 0, length: words.utf16.count)
      : super.accessibilityVisibleCharacterRange()
  }

  override func accessibilitySelectedText() -> String? {
    guard offers else { return super.accessibilitySelectedText() }
    return (words as NSString).substring(with: written(painted.range))
  }

  override func accessibilitySelectedTextRange() -> NSRange {
    offers ? written(painted.range) : super.accessibilitySelectedTextRange()
  }

  override func setAccessibilitySelectedTextRange(_ range: NSRange) {
    guard offers else { return super.setAccessibilitySelectedTextRange(range) }
    if let range = within(range) { page?.select(range, in: self) }
  }

  override func accessibilityString(for range: NSRange) -> String? {
    guard offers else { return super.accessibilityString(for: range) }
    return within(range).map { (words as NSString).substring(with: $0) }
  }

  override func accessibilityAttributedString(for range: NSRange) -> NSAttributedString? {
    // The languages and the spelling of a text come first.
    if let spoken = super.accessibilityAttributedString(for: range) { return spoken }
    guard offers else { return nil }
    guard let label, let range = drawn(range) else { return nil }
    return readerText(label).attributedSubstring(from: range)
  }

  override func accessibilityFrame(for range: NSRange) -> NSRect {
    guard offers else { return super.accessibilityFrame(for: range) }
    guard let window, let range = drawn(range) else { return .zero }
    let box = boxes(of: range).reduce(CGRect.null) { $0.union($1) }
    return box.isNull ? .zero : window.convertToScreen(convert(box, to: nil))
  }

  override func accessibilityLine(for index: Int) -> Int {
    guard offers else { return super.accessibilityLine(for: index) }
    guard let at = drawn(NSRange(location: index, length: 0))?.location else { return 0 }
    let lines = paintedLines
    return lines.firstIndex { at < NSMaxRange($0.range) } ?? max(0, lines.count - 1)
  }

  override func accessibilityRange(forLine line: Int) -> NSRange {
    guard offers else { return super.accessibilityRange(forLine: line) }
    let lines = paintedLines
    return lines.indices.contains(line) ? written(lines[line].range) : NSRange()
  }

  override func accessibilityRange(for point: NSPoint) -> NSRange {
    guard offers else { return super.accessibilityRange(for: point) }
    guard let window else { return NSRange() }
    let at = insertion(at: convert(window.convertPoint(fromScreen: point), from: nil))
    let index = written(NSRange(location: 0, length: at)).length
    let words = words as NSString
    guard index < words.length else { return NSRange(location: index, length: 0) }
    return words.rangeOfComposedCharacterSequence(at: index)
  }
}

// `ShownWords` replaces these in a build with signs that hold room or with pills.
@inline(__always) private func hasStandIns<T>(_: T, _: NSRange) -> Bool { false }
@inline(__always) private func markPagePills<T>(_: T, _: NSMutableAttributedString, _: (Int) -> Int)
{}
@inline(__always) private func pageLabel<T: NSAttributedString>(_ text: T, _ range: NSRange)
  -> String
{ (text.string as NSString).substring(with: range) }

@MainActor func macShowsBeam(_ hit: NSView?) -> Bool { (hit as? SceneTextView)?.showsBeam == true }

/// The text view of a paragraph in a group. A plan without one links the generic overload.
@inline(__always) private func groupReader<T>(_: T) -> NSTextView? { nil }
