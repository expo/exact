import UIKit

@inline(__always) private func areaHint<T>(_ input: T) -> (UILabel, UIFont)? { nil }

@MainActor func applyHintSize(_ input: TextInputView, _ id: UInt32, _ scene: Snapshot) {
  guard let row: ExactSceneFieldHints = scene.row(id, .fieldhints) else { return }
  let size = CGFloat((row.editor_events >> 9) & 127)
  guard size > 0 else { return }
  guard let field = input as? UITextField, let font = field.font else {
    if let (label, face) = areaHint(input) {
      label.font = face.withSize(size)
    }
    return
  }
  guard let value = field.attributedPlaceholder, value.length > 0 else { return }
  let hint = font.withSize(size)
  // UIKit centers the placeholder independently. Give the line room for either font
  // and lift its baseline by the difference between the two descents.
  let height = max(hint.lineHeight, font.lineHeight)
  let line = NSMutableParagraphStyle()
  line.minimumLineHeight = height
  line.maximumLineHeight = height
  line.alignment = field.textAlignment
  line.lineBreakMode = .byTruncatingTail
  let offset = (height - font.lineHeight) / 2 + hint.descender - font.descender
  let text = NSMutableAttributedString(attributedString: value)
  text.addAttributes(
    [.font: hint, .paragraphStyle: line, .baselineOffset: offset],
    range: NSRange(location: 0, length: text.length))
  field.attributedPlaceholder = text
}
