class MacVerticalArea: MacVerticalBase {
  private var verticalInput: Bool {
    guard let node = host?.snapshot?.node(nodeId) else { return false }
    return node.flags & SceneFlag.fieldMultiline == 0
  }

  private func singleValue(_ value: String) -> String {
    value.replacingOccurrences(of: "\r", with: "").replacingOccurrences(of: "\n", with: "")
  }

  override func applyControlledValue(_ value: String) {
    super.applyControlledValue(verticalInput ? singleValue(value) : value)
  }

  override func insertNewline(_ sender: Any?) {
    guard verticalInput else { return super.insertNewline(sender) }
    guard isEditable, !hasMarkedText() else { return }
    host?.deliverFieldSubmit(nodeId: nodeId)
  }

  override func shouldChangeText(
    inRanges ranges: [NSValue], replacementStrings strings: [String]?
  ) -> Bool {
    if verticalInput, ranges.count == 1, let text = strings?.first {
      let clean = singleValue(text)
      if clean != text {
        insertText(clean, replacementRange: ranges[0].rangeValue)
        return false
      }
    }
    return super.shouldChangeText(inRanges: ranges, replacementStrings: strings)
  }
}
