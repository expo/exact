import AppKit

func macColumns(
  _ text: NSAttributedString, _ font: CTFont, _ lineHeight: CGFloat?, _ length: CGFloat
) -> VerticalText {
  let height = fixedLine(lineHeight) ?? normalBox(font).map { $0.above + $0.below }
  return VerticalText(text, font, height, lineRoom(lineHeight), length)
}

func verticalMetrics(
  _ paragraph: ExactSceneMeasureParagraph, _ text: NSAttributedString,
  _ font: @autoclosure () -> CTFont,
  _ height: CGFloat?, _ offer: Float
) -> ExactSceneMetrics? {
  guard paragraph.direction & 4 != 0 else { return nil }
  let layout = macColumns(text, font(), height, CGFloat(offer))
  return ExactSceneMetrics(
    width: Float(layout.advance), height: Float(layout.extent), baseline: Float(layout.pitch / 2))
}
