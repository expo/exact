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

func sectionMetrics(
  _ style: ExactSceneResolvedStyle, _ text: @autoclosure () -> String, _ font: CTFont,
  _ width: Float, _ p: ExactSceneMeasureParagraph
) -> ExactSceneMetrics? {
  guard style.family == headline || style.family == footnote, p.strut.line_height_set == 0,
    p.clamp == 0, style.spacing == 0, width > 0
  else { return nil }
  let paragraph = NSMutableParagraphStyle()
  paragraph.lineBreakStrategy = .standard
  let content = NSAttributedString(
    string: text(), attributes: [.font: font, .paragraphStyle: paragraph])
  let box = paragraphText(content, p.whitespace).boundingRect(
    with: CGSize(
      width: width.isFinite ? CGFloat(width) : .greatestFiniteMagnitude,
      height: .greatestFiniteMagnitude),
    options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil)
  // TextKit includes positive leading after the last line. A table puts it only between lines.
  let scale = max(1, UITraitCollection.current.displayScale)
  let height = Float(ceil(max(0, box.height - max(0, CTFontGetLeading(font))) * scale) / scale)
  return ExactSceneMetrics(
    width: layoutAdvance(box.width), height: height,
    baseline: clampBaseline(CTFontGetAscent(font), height: height))
}
