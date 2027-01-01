#if canImport(UIKit)
  import UIKit
  private typealias LineColor = UIColor
#else
  import AppKit
  private typealias LineColor = NSColor
#endif

private let underlineDistance = NSAttributedString.Key("ExactUnderlineDistance")

struct DecorationMetrics: Hashable {
  var width: Float = 0
  private var distance: CGFloat?

  mutating func read(_ row: ExactTextLineInk) {
    if row.lines & 4 != 0 { distance = CGFloat(row.underline_offset) }
  }

  func mark(_ attrs: inout [NSAttributedString.Key: Any]) {
    guard let distance, attrs.removeValue(forKey: .underlineStyle) != nil else { return }
    attrs[underlineDistance] = distance
  }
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
    let thickness = max(1, CTFontGetUnderlineThickness(font))
    let count = CTRunGetGlyphCount(run)
    guard count > 0 else { continue }
    var glyphs = [CGGlyph](repeating: 0, count: count)
    var positions = [CGPoint](repeating: .zero, count: count)
    CTRunGetGlyphs(run, CFRange(), &glyphs)
    CTRunGetPositions(run, CFRange(), &positions)
    let stripe = CGRect(
      x: positions[0].x, y: -offset - thickness,
      width: CGFloat(CTRunGetTypographicBounds(run, CFRange(), nil, nil, nil)), height: thickness)
    var start = stripe.minX
    // Only cut out ink that crosses the stripe. The bowl of a descender
    // can be much wider than the part below the baseline.
    for i in glyphs.indices {
      let local = stripe.offsetBy(dx: -positions[i].x, dy: -positions[i].y)
      var glyph = glyphs[i]
      guard CTFontGetBoundingRectsForGlyphs(font, .horizontal, &glyph, nil, 1).intersects(local),
        let path = CTFontCreatePathForGlyph(font, glyph, nil)
      else { continue }
      let hit = path.intersection(CGPath(rect: local, transform: nil)).boundingBoxOfPath
      guard !hit.isNull else { continue }
      let end = positions[i].x + hit.minX - thickness
      if end > start {
        ctx.fill(CGRect(x: start, y: stripe.minY, width: end - start, height: thickness))
      }
      start = max(start, positions[i].x + hit.maxX + thickness)
    }
    if start < stripe.maxX {
      ctx.fill(CGRect(x: start, y: stripe.minY, width: stripe.maxX - start, height: thickness))
    }
  }
}

#if canImport(UIKit)
  @MainActor func drawOffsetLabel(_ label: UILabel, _ rect: CGRect) -> Bool {
    guard let source = label.attributedText, source.length > 0,
      let ctx = UIGraphicsGetCurrentContext()
    else { return false }
    let all = NSRange(location: 0, length: source.length)
    var marked = false
    source.enumerateAttribute(underlineDistance, in: all) { value, _, stop in
      if value != nil {
        marked = true
        stop.pointee = true
      }
    }
    guard marked else { return false }
    let lines = SelectionLayout(label, source)
    source.enumerateAttribute(.foregroundColor, in: all) { color, range, _ in
      if color == nil, let ink = label.textColor {
        lines.storage.addAttribute(.foregroundColor, value: ink, range: range)
      }
    }
    let layout = lines.layout
    let glyphs = layout.glyphRange(for: lines.container)
    layout.drawBackground(forGlyphRange: glyphs, at: rect.origin)
    drawOffsetLines(layout, glyphs, rect.origin, ctx)
    layout.drawGlyphs(forGlyphRange: glyphs, at: rect.origin)
    return true
  }
#else
  func drawTailUnderline(
    _ line: CTLine, _ x: CGFloat, _ baseline: CGFloat, _ rect: CGRect, _ ctx: CGContext
  ) {
    ctx.saveGState()
    defer { ctx.restoreGState() }
    clipUnderline(ctx, rect)
    ctx.textPosition = CGPoint(x: x, y: baseline)
    drawUnderlines(line, ctx)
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
