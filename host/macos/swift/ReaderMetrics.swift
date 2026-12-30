import AppKit

// AppKit rounds text descent to points. Round both pill edges on that grid
// so the attachment neither deepens the line nor shifts its own label.
func readerDescent(_ value: CGFloat) -> CGFloat { value.rounded() }

func readerPill(_ bounds: CGRect, _ attributes: [NSAttributedString.Key: Any]) -> CGRect {
  guard attributes[lineStrut] != nil else { return bounds }
  var rect = bounds
  rect.origin.y = readerDescent(bounds.minY)
  rect.size.height = bounds.maxY.rounded() - rect.minY
  return rect
}

@MainActor func readerLines(_ text: NSAttributedString, _ reader: NSTextView) -> NSAttributedString
{
  let attributes = text.length > 0 ? text.attributes(at: 0, effectiveRange: nil) : [:]
  let style = attributes[.paragraphStyle] as? NSParagraphStyle
  let hasBox = attributes[lineStrut] != nil
  omitsLineGap(reader, hasBox)
  installLines(
    reader.textLayoutManager, hasBox && style?.maximumLineHeight == 0, ReaderLines(), width: \.width
  )
  return text
}
