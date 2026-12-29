import AppKit

func drawsColumns(_ label: MacLabel) -> Bool { label.decoration & 4 != 0 }

private func columnFlush(_ label: MacLabel) -> CGFloat {
  label.alignment == .center ? 0.5 : (label.alignment == .right ? 1 : 0)
}

func columnHit(_ label: MacLabel, _ text: NSAttributedString, _ rect: CGRect, _ point: CGPoint)
  -> (CTLine, CGFloat)?
{
  guard rect.contains(point) else { return nil }
  let layout = macColumns(text, label.font, label.lineHeight, label.clips ? .infinity : rect.height)
  let distance = rect.maxX - point.x
  for (index, line) in layout.lines.enumerated() {
    let x = distance - CGFloat(index) * (layout.pitch + layout.gap)
    guard x >= 0, x < layout.pitch else { continue }
    let offset = CTLineGetPenOffsetForFlush(line, columnFlush(label), rect.height)
    return (line, point.y - rect.minY - offset)
  }
  return nil
}

func drawColumns(
  _ label: MacLabel, _ text: NSAttributedString, _ rect: CGRect, _ ctx: CGContext
) {
  let layout = macColumns(text, label.font, label.lineHeight, label.clips ? .infinity : rect.height)
  layout.draw(ctx, in: rect, flush: columnFlush(label))
}

@MainActor func orientReader(_ reader: NSTextView, _ label: MacLabel, _ rect: CGRect) {
  let vertical = drawsColumns(label)
  if (reader.layoutOrientation == .vertical) != vertical {
    reader.setLayoutOrientation(vertical ? .vertical : .horizontal)
    reader.isHorizontallyResizable = false
    reader.isVerticallyResizable = false
    reader.textContainer?.widthTracksTextView = !vertical
    reader.textContainer?.heightTracksTextView = !vertical
    if reader.frame != rect { reader.frame = rect }
  }
  // AppKit rotates the bounds. Tracking the physical width would shorten each column.
  if vertical, let container = reader.textContainer, container.size.width != rect.height {
    container.size = NSSize(width: rect.height, height: .greatestFiniteMagnitude)
  }
}

// Core Text can halve a leading bracket's advance in Japanese. AppKit needs
// the font's vertical half metrics explicitly to start the column there.
@MainActor func readerPunctuation(_ source: NSAttributedString, _ reader: NSTextView)
  -> NSAttributedString
{
  guard reader.layoutOrientation == .vertical, let first = source.string.unicodeScalars.first,
    first.properties.generalCategory == .openPunctuation,
    let font = source.attribute(.font, at: 0, effectiveRange: nil) as? NSFont
  else { return source }
  let range = (source.string as NSString).rangeOfComposedCharacterSequence(at: 0)
  let prefix = source.attributedSubstring(from: range)
  let layout = VerticalText(prefix, font, nil, 0, .infinity)
  guard let line = layout.lines.first, let run = (CTLineGetGlyphRuns(line) as! [CTRun]).first
  else { return source }
  let face = (CTRunGetAttributes(run) as NSDictionary)[kCTFontAttributeName] as! CTFont
  var glyph = CGGlyph()
  CTRunGetGlyphs(run, CFRange(location: 0, length: 1), &glyph)
  let full = CTFontGetAdvancesForGlyphs(face, .vertical, &glyph, nil, 1)
  guard abs(layout.advance - full / 2) < 0.5 else { return source }
  let descriptor = CTFontDescriptorCreateWithAttributes(
    [
      kCTFontFeatureSettingsAttribute: [
        [kCTFontOpenTypeFeatureTag: "vhal", kCTFontOpenTypeFeatureValue: 1]
      ]
    ] as CFDictionary)
  let result = NSMutableAttributedString(attributedString: source)
  result.addAttribute(
    .font, value: CTFontCreateCopyWithAttributes(font, 0, nil, descriptor), range: range)
  return result
}
