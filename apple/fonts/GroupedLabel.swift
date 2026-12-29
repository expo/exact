import UIKit

// The last two family slots below the title face carry the UIKit section roles.
private let headline = UInt32(UInt16.max) - 1
private let footnote = UInt32(UInt16.max) - 2

func sectionFont(_ family: UInt32, _ size: CGFloat) -> UIFont? {
  guard family == headline || family == footnote else { return nil }
  let role: UIFont.TextStyle = family == headline ? .headline : .footnote
  var font = UIFont.preferredFont(forTextStyle: role)
  // An author can limit Dynamic Type below the device setting. Resizing the
  // device font would keep the leading of the larger category.
  if font.pointSize != size {
    var index: UInt32 = 1
    while let category = textSizeCategory(index) {
      let traits = UITraitCollection(preferredContentSizeCategory: category)
      let candidate = UIFont.preferredFont(forTextStyle: role, compatibleWith: traits)
      if candidate.pointSize == size {
        font = candidate
        break
      }
      index += 1
    }
  }
  let descriptor = font.fontDescriptor
  if family == footnote,
    let tight = descriptor.withSymbolicTraits(descriptor.symbolicTraits.union(.traitTightLeading))
  {
    return UIFont(descriptor: tight, size: size)
  }
  return font.pointSize == size ? font : font.withSize(size)
}

func sectionFont(_ row: ExactSceneTextStyle?, _ size: CGFloat) -> UIFont? {
  row.flatMap { sectionFont($0.family, size) }
}

func sectionWorkerFont(_ family: UInt32, _ size: CGFloat) -> CTFont? {
  sectionFont(family, size)
}

func isSectionLabel(_ row: ExactSceneTextStyle?) -> Bool {
  guard let style = row, style.line_height_set == 0 else { return false }
  let family = style.family
  return family == headline || family == footnote
}

@MainActor func applySectionBreaks(_ view: SessionView, _ label: UILabel, _ id: UInt32) {
  let breaks: NSParagraphStyle.LineBreakStrategy =
    isSectionLabel(view.textStyle(id)) ? .standard : []
  if label.lineBreakStrategy != breaks {
    // Changing the strategy on attributed text can make its line height the label's default.
    view.clearAttributedWithoutKernScan(label)
    label.lineBreakStrategy = breaks
  }
}

func hashSectionBreaks(_ hash: inout Hasher, _ paragraph: ExactSceneMeasureParagraph) {
  hash.combine(paragraph.hyphens)
  hash.combine(paragraph.overflow)
}

private func inLanguage<T>(_ attributes: T, _: ExactSceneMeasureRun, _: UnsafeBufferPointer<UInt8>)
  -> T
{
  attributes
}

func sectionMetrics(
  _ run: ExactSceneMeasureRun, _ text: @autoclosure () -> String,
  _ face: @autoclosure () -> CTFont, _ offer: Float, _ p: ExactSceneMeasureParagraph,
  _ bytes: UnsafeBufferPointer<UInt8>, _ breaks: inout CFStringTokenizer?
) -> (metrics: ExactSceneMetrics, advance: CGFloat?)? {
  let family = run.style.family
  guard family == headline || family == footnote, p.strut.line_height_set == 0 else { return nil }
  let font = face() as UIFont
  let white = SceneKernelWhiteSpace(rawValue: p.whitespace)!
  let (lines, mode) = paragraphSettings(p.clamp, p.overflow, p.whitespace)
  // A one-line label clips at the edge even when its paragraph would wrap at a word.
  let clip = lines == 1 && mode == .byWordWrapping
  let attrs = lineAttributes(
    font, nil, textAlignment(p.alignment), clip ? .byClipping : .byWordWrapping,
    CGFloat(run.style.spacing),
    p.direction == SceneKernelDirection.rtl.rawValue ? .rightToLeft : .natural,
    hyphenate: p.hyphens == SceneKernelHyphens.auto.rawValue, section: true)
  let words = NSAttributedString(string: text(), attributes: inLanguage(attrs, run, bytes))
  let content = paragraphText(words, p.whitespace)
  let paragraph = white == .prewrap ? prewrappedLayout(content) : content
  let width = fittingWidth(
    white == .nowrap || white == .pre ? .infinity : offer, paragraph, p.wrap, &breaks)
  // Bound the last visible line before measuring so hidden words cannot widen a clamped title.
  let first = font.lineHeight + max(0, font.leading)
  let limit =
    lines == 0
    ? CGFloat.greatestFiniteMagnitude
    : first + CGFloat(lines - 1) * (font.lineHeight + font.leading)
  var options: NSStringDrawingOptions = [.usesLineFragmentOrigin, .usesFontLeading]
  if mode == .byTruncatingTail { options.insert(.truncatesLastVisibleLine) }
  let box = paragraph.boundingRect(
    with: CGSize(width: width.isFinite ? CGFloat(width) : .greatestFiniteMagnitude, height: limit),
    options: options, context: nil)
  // TextKit includes positive leading after the last line. A table puts it only between lines.
  let scale = max(1, UITraitCollection.current.displayScale)
  let height = max(0, min(box.height, limit) - max(0, font.leading))
  let h = Float(ceil(height * scale) / scale)
  let advance = layoutAdvance(box.width)
  let measured = lines == 1 ? min(width, advance) : advance
  let metrics = ExactSceneMetrics(
    width: offer == 0 && width.isFinite ? width : measured, height: h,
    baseline: clampBaseline(font.ascender, height: h))
  // A clipped line or an ellipsis can fit without revealing the text's natural advance.
  let fits = (lines != 1 || !width.isFinite) && box.height <= first && advance <= width
  return (metrics, fits ? CGFloat(advance) : nil)
}
