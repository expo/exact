// Keep the alternatives with the attributed hint so a reused field drops both together.
private let macChoicesKey = NSAttributedString.Key("ExactPlaceholderChoices")

@MainActor func installMacHints(_ field: NSTextField, _ text: String) {
  let choices = text.components(separatedBy: "\n").filter { !$0.isEmpty }
  guard let first = choices.first else {
    field.applyPlaceholder("", colour: nil)
    return
  }
  var attributes: [NSAttributedString.Key: Any] = [:]
  if let hint = field.placeholderAttributedString, hint.length > 0 {
    attributes = hint.attributes(at: 0, effectiveRange: nil)
  }
  if attributes[.font] == nil { attributes[.font] = field.font }
  if attributes[.foregroundColor] == nil {
    attributes[.foregroundColor] = NSColor.placeholderTextColor
  }
  attributes[macChoicesKey] = choices
  let hint = NSAttributedString(string: first, attributes: attributes)
  fitMacHints(field, hint)
}

@MainActor func fitMacHints(_ field: NSTextField) {
  if let hint = field.placeholderAttributedString { fitMacHints(field, hint) }
}

@MainActor private func fitMacHints(_ field: NSTextField, _ hint: NSAttributedString) {
  guard let cell = field.cell, hint.length > 0,
    let choices = hint.attribute(macChoicesKey, at: 0, effectiveRange: nil) as? [String],
    let fallback = choices.last
  else { return }
  let room =
    (cell as? NSSearchFieldCell)?.searchTextRect(forBounds: field.bounds)
    ?? cell.drawingRect(forBounds: field.bounds)
  let width = room.width - (field.isBezeled || field.isBordered ? 4 : 0)
  let attributes = hint.attributes(at: 0, effectiveRange: nil)
  let value =
    choices.dropLast().first {
      ($0 as NSString).size(withAttributes: attributes).width <= width
    } ?? fallback
  let next = NSAttributedString(string: value, attributes: attributes)
  if field.placeholderAttributedString != next { field.placeholderAttributedString = next }
}
