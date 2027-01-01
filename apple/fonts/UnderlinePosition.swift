#if canImport(UIKit)
  import UIKit
  private typealias LineColor = UIColor
  private typealias LineFont = UIFont
#else
  import AppKit
  private typealias LineColor = NSColor
  private typealias LineFont = NSFont
#endif

private let underlineDistance = NSAttributedString.Key("ExactUnderlineDistance")

struct DecorationMetrics: Hashable {
  fileprivate let width: Float
  fileprivate var distance: CGFloat?

  init(_ width: Float = 0) { self.width = width }
}

func strokeWidth(_ metrics: DecorationMetrics) -> Float { metrics.width }

func readOffset(_ metrics: inout DecorationMetrics, _ row: ExactTextLineInk) {
  if row.lines & 4 != 0 { metrics.distance = CGFloat(row.underline_offset) }
}

func markOffset(_ metrics: DecorationMetrics, _ attrs: inout [NSAttributedString.Key: Any]) {
  guard let distance = metrics.distance, attrs.removeValue(forKey: .underlineStyle) != nil else {
    return
  }
  attrs[underlineDistance] = distance
}

// Work in Core Text coordinates, where the baseline is zero and y increases upwards.
func drawUnderlines(_ line: CTLine, _ ctx: CGContext) {
  let origin = ctx.textPosition
  ctx.saveGState()
  defer { ctx.restoreGState() }
  ctx.translateBy(x: origin.x, y: origin.y)
  for run in CTLineGetGlyphRuns(line) as! [CTRun] {
    let attrs = CTRunGetAttributes(run) as NSDictionary
    guard let offset = attrs[underlineDistance] as? CGFloat,
      let face = attrs[kCTFontAttributeName],
      let value = attrs[NSAttributedString.Key.underlineColor] ?? attrs[
        NSAttributedString.Key.foregroundColor] ?? attrs[kCTForegroundColorAttributeName]
    else { continue }
    let font = face as! CTFont
    let color = (value as? LineColor)?.cgColor ?? (value as! CGColor)
    ctx.setFillColor(color)
    let count = CTRunGetGlyphCount(run)
    guard count > 0 else { continue }
    var glyphs = [CGGlyph](repeating: 0, count: count)
    var positions = [CGPoint](repeating: .zero, count: count)
    CTRunGetGlyphs(run, CFRange(), &glyphs)
    CTRunGetPositions(run, CFRange(), &positions)
    drawStripe(
      ctx, font, offset, glyphs, positions,
      width: CGFloat(CTRunGetTypographicBounds(run, CFRange(), nil, nil, nil)))
  }
}

// The top of the stripe is measured down from the baseline. Glyph paths use a y-up axis.
private func drawStripe(
  _ ctx: CGContext, _ font: CTFont, _ offset: CGFloat, _ glyphs: UnsafePointer<CGGlyph>,
  _ positions: [CGPoint], width: CGFloat? = nil
) {
  guard let left = positions.lazy.map(\.x).min() else { return }
  let thickness = max(1, CTFontGetUnderlineThickness(font))
  let right: CGFloat
  if let width {
    right = left + width
  } else {
    let last = positions.indices.max { positions[$0].x < positions[$1].x }!
    var glyph = glyphs[last]
    right =
      positions[last].x + CGFloat(CTFontGetAdvancesForGlyphs(font, .horizontal, &glyph, nil, 1))
  }
  let stripe = CGRect(x: left, y: -offset - thickness, width: right - left, height: thickness)
  var gaps: [ClosedRange<CGFloat>] = []
  // Only cut out ink that crosses the stripe. The bowl of a descender
  // can be much wider than the part below the baseline.
  for (i, point) in positions.enumerated() {
    let local = stripe.offsetBy(dx: -point.x, dy: -point.y)
    var glyph = glyphs[i]
    guard CTFontGetBoundingRectsForGlyphs(font, .horizontal, &glyph, nil, 1).intersects(local),
      let path = CTFontCreatePathForGlyph(font, glyph, nil)
    else { continue }
    let hit = path.intersection(CGPath(rect: local, transform: nil)).boundingBoxOfPath
    guard !hit.isNull else { continue }
    gaps.append((point.x + hit.minX - thickness)...(point.x + hit.maxX + thickness))
  }
  // TextKit can supply a mixture of left-to-right and right-to-left glyphs in one call.
  var start = left
  gaps.sort { $0.lowerBound < $1.lowerBound }
  for gap in gaps {
    if gap.lowerBound > start {
      ctx.fill(CGRect(x: start, y: stripe.minY, width: gap.lowerBound - start, height: thickness))
    }
    start = max(start, gap.upperBound)
  }
  if start < right {
    ctx.fill(CGRect(x: start, y: stripe.minY, width: right - start, height: thickness))
  }
}

// Use the final positions, including tightening and the ellipsis replacing the hidden glyphs.
private final class OffsetLayout: NSLayoutManager {
  override func showCGGlyphs(
    _ glyphs: UnsafePointer<CGGlyph>, positions: UnsafePointer<CGPoint>, count: Int,
    font: LineFont, textMatrix: CGAffineTransform, attributes: [NSAttributedString.Key: Any],
    in ctx: CGContext
  ) {
    if count > 0, let offset = attributes[underlineDistance] as? CGFloat,
      let ink = (attributes[.underlineColor] ?? attributes[.foregroundColor]) as? LineColor
    {
      let baseline = positions[0].y
      let points = UnsafeBufferPointer(start: positions, count: count).map {
        CGPoint(x: $0.x, y: baseline - $0.y)
      }
      ctx.saveGState()
      ctx.translateBy(x: 0, y: baseline)
      ctx.scaleBy(x: 1, y: -1)
      ctx.setFillColor(ink.cgColor)
      drawStripe(ctx, font as CTFont, offset, glyphs, points)
      ctx.restoreGState()
    }
    super.showCGGlyphs(
      glyphs, positions: positions, count: count, font: font, textMatrix: textMatrix,
      attributes: attributes, in: ctx)
  }
}

private func hasOffset(_ source: NSAttributedString) -> Bool {
  var found = false
  source.enumerateAttribute(underlineDistance, in: NSRange(location: 0, length: source.length)) {
    value, _, stop in
    if value != nil {
      found = true
      stop.pointee = true
    }
  }
  return found
}

#if canImport(UIKit)
  // Markdown supplies decoration bits on each span, after the paragraph's own attributes.
  @MainActor func positionMarkdown(
    _ text: NSMutableAttributedString?, _ scene: Snapshot, _ id: UInt32
  ) {
    guard let text, let row = exact_snapshot_text_line_ink(scene.raw, id)?.pointee else { return }
    var metrics = DecorationMetrics()
    readOffset(&metrics, row)
    guard let distance = metrics.distance else { return }
    text.enumerateAttribute(.underlineStyle, in: NSRange(location: 0, length: text.length)) {
      style, range, _ in
      guard style != nil else { return }
      text.removeAttribute(.underlineStyle, range: range)
      text.addAttribute(underlineDistance, value: distance, range: range)
    }
  }

  func labelLayout(_: SelectionLayout.Type) -> NSLayoutManager { OffsetLayout() }

  // An underline can fall outside a label even when all its letters fit. Keep the
  // strip as thin as the ink, including when a large distance separates the two.
  @MainActor func underlineEdges(_ label: PlainTypographyLabel, _ strips: [CGRect]) -> [CGRect] {
    guard let text = label.attributedText, hasOffset(text), !label.textContentBounds.isEmpty else {
      return strips
    }
    let lines = SelectionLayout(label, text)
    let layout = lines.layout
    let bounds = label.bounds
    var result = strips
    layout.enumerateLineFragments(forGlyphRange: layout.glyphRange(for: lines.container)) {
      box, _, _, row, _ in
      guard row.length > 0 else { return }
      let base =
        label.textContentBounds.minY + box.minY + layout.location(forGlyphAt: row.location).y
      let range = layout.characterRange(forGlyphRange: row, actualGlyphRange: nil)
      lines.storage.enumerateAttributes(in: range) { attrs, _, _ in
        guard let distance = attrs[underlineDistance] as? CGFloat,
          let font = attrs[.font] as? UIFont
        else { return }
        let top = base + distance
        let bottom = top + max(1, CTFontGetUnderlineThickness(font))
        guard bottom > bounds.maxY || top < bounds.minY else { return }
        let y = top < bounds.minY ? floor(top) - 1 : max(bounds.maxY, floor(top) - 1)
        let end = top < bounds.minY ? min(bounds.minY, ceil(bottom) + 1) : ceil(bottom) + 1
        var edge = CGRect(x: bounds.minX, y: y, width: bounds.width, height: end - y)
        result.removeAll { other in
          guard other.intersects(edge) else { return false }
          edge = edge.union(other)
          return true
        }
        result.append(edge)
      }
    }
    return result
  }

  @MainActor func drawOffsetLabel(_ label: UILabel, _ rect: CGRect) -> Bool {
    guard let source = label.attributedText, hasOffset(source),
      let ctx = UIGraphicsGetCurrentContext()
    else { return false }
    let lines = SelectionLayout(label, source)
    let displayed = NSRange(location: 0, length: lines.storage.length)
    lines.storage.enumerateAttribute(.foregroundColor, in: displayed) { color, range, _ in
      if color == nil, let ink = label.textColor {
        lines.storage.addAttribute(.foregroundColor, value: ink, range: range)
      }
    }
    let layout = lines.layout
    let glyphs = layout.glyphRange(for: lines.container)
    ctx.saveGState()
    defer { ctx.restoreGState() }
    clipUnderline(ctx, rect)
    label.traitCollection.performAsCurrent {
      layout.drawBackground(forGlyphRange: glyphs, at: rect.origin)
      layout.drawGlyphs(forGlyphRange: glyphs, at: rect.origin)
    }
    return true
  }
#else
  @MainActor func drawOffsetTail(
    _ text: NSAttributedString, _ baseline: CGFloat, _ rect: CGRect, _ ctx: CGContext
  ) -> Bool {
    guard hasOffset(text) else { return false }
    let storage = NSTextStorage(attributedString: text)
    let layout = OffsetLayout()
    let container = NSTextContainer(
      size: CGSize(width: rect.width, height: .greatestFiniteMagnitude))
    container.lineFragmentPadding = 0
    container.maximumNumberOfLines = 1
    let style = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle
    container.lineBreakMode = style?.lineBreakMode ?? .byTruncatingTail
    layout.addTextContainer(container)
    storage.addLayoutManager(layout)
    let glyphs = layout.glyphRange(for: container)
    guard glyphs.length > 0 else { return false }
    ctx.saveGState()
    defer { ctx.restoreGState() }
    clipUnderline(ctx, rect)
    ctx.translateBy(x: rect.minX, y: baseline + layout.location(forGlyphAt: 0).y)
    ctx.scaleBy(x: 1, y: -1)
    NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: true)
    withExtendedLifetime(storage) {
      layout.drawBackground(forGlyphRange: glyphs, at: .zero)
      layout.drawGlyphs(forGlyphRange: glyphs, at: .zero)
    }
    return true
  }
#endif

// A shortened line can retain the hidden characters in its layout range.
private func clipUnderline(_ ctx: CGContext, _ used: CGRect) {
  let clip = ctx.boundingBoxOfClipPath
  ctx.clip(to: CGRect(x: used.minX, y: clip.minY, width: used.width, height: clip.height))
}

@MainActor func drawOffsetLines(
  _ layout: NSLayoutManager, _ glyphs: NSRange, _ origin: CGPoint, _ ctx: CGContext
) {
  guard let storage = layout.textStorage else { return }
  ctx.saveGState()
  defer { ctx.restoreGState() }
  ctx.translateBy(x: origin.x, y: origin.y)
  ctx.scaleBy(x: 1, y: -1)
  layout.enumerateLineFragments(forGlyphRange: glyphs) { box, used, _, row, _ in
    guard row.length > 0 else { return }
    let range = layout.characterRange(forGlyphRange: row, actualGlyphRange: nil)
    let text = storage.attributedSubstring(from: range)
    ctx.saveGState()
    defer { ctx.restoreGState() }
    clipUnderline(ctx, used)
    let baseline = box.minY + layout.location(forGlyphAt: row.location).y
    ctx.textPosition = CGPoint(x: used.minX, y: -baseline)
    drawUnderlines(CTLineCreateWithAttributedString(text), ctx)
  }
}
