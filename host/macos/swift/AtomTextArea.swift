import AppKit

/// A field draws and edits each atom as one pill (LLP 1045.000 D5).
extension MacMarkdownArea {
  private static let token = NSObject()

  fileprivate var atoms: FieldAtoms {
    let owner = UnsafeRawPointer(Unmanaged.passUnretained(Self.token).toOpaque())
    if let held = objc_getAssociatedObject(self, owner) as? FieldAtoms { return held }
    let made = FieldAtoms()
    objc_setAssociatedObject(self, owner, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return made
  }

  /// Reads the faces of the scene that is applied now.
  func applyAtoms(_ snapshot: Snapshot) {
    atoms.attach(host, self, textContentStorage)
    atoms.read(snapshot, nodeId)
    markAtoms()
  }

  fileprivate func markAtoms() {
    guard !hasMarkedText(), let textStorage else { return }
    atoms.mark(textStorage, plain: formatting == nil)
    readPresses(self, atoms, textStorage)
    // A new face can make a pill around the caret.
    let live = selectedRanges
    if placed(live) != live {
      setSelectedRanges(live, affinity: selectionAffinity, stillSelecting: false)
    }
  }

  // A composition can end without an edit.
  override func unmarkText() {
    super.unmarkText()
    markAtoms()
  }

  /// Moves each end of these selections off the inside of a pill.
  private func placed(_ ranges: [NSValue]) -> [NSValue] {
    guard let textStorage, !hasMarkedText() else { return ranges }
    var result: [NSRange] = []
    for range in ranges.map(\.rangeValue) {
      let old = ranges.count == 1 ? selectedRange() : range
      let next = FieldAtoms.place(range, from: old, textStorage)
      if let last = result.last, next.location < NSMaxRange(last) || next == last {
        result[result.count - 1] = NSUnionRange(last, next)
      } else {
        result.append(next)
      }
    }
    return result.map { NSValue(range: $0) }
  }

  override func setSelectedRanges(
    _ ranges: [NSValue], affinity: NSSelectionAffinity, stillSelecting: Bool
  ) {
    super.setSelectedRanges(placed(ranges), affinity: affinity, stillSelecting: stillSelecting)
  }

  private func selectPill(forward: Bool) -> Bool {
    guard isEditable, !hasMarkedText(), selectedRanges.count == 1, let textStorage,
      let pill = FieldAtoms.beside(selectedRange(), forward: forward, textStorage)
    else { return false }
    setSelectedRange(pill)
    return true
  }

  override func deleteBackward(_ sender: Any?) {
    if !selectPill(forward: false) { super.deleteBackward(sender) }
  }

  override func deleteForward(_ sender: Any?) {
    if !selectPill(forward: true) { super.deleteForward(sender) }
  }

  /// Replaces all of a pill that AppKit would edit in part. Several selections hold whole pills.
  override func shouldChangeText(
    inRanges ranges: [NSValue], replacementStrings strings: [String]?
  ) -> Bool {
    if ranges.count == 1, let text = strings?.first, let textStorage, !hasMarkedText(),
      !writingValue
    {
      let range = ranges[0].rangeValue
      let whole = FieldAtoms.whole(range, textStorage)
      if whole != range {
        insertText(text, replacementRange: whole)
        return false
      }
    }
    return super.shouldChangeText(inRanges: ranges, replacementStrings: strings)
  }

  override func accessibilityValue() -> String? {
    guard let textStorage else { return super.accessibilityValue() }
    return FieldAtoms.spoken(textStorage, NSRange(location: 0, length: textStorage.length))
  }

  override func accessibilityString(for range: NSRange) -> String? {
    guard let textStorage, range.location >= 0, NSMaxRange(range) <= textStorage.length else {
      return super.accessibilityString(for: range)
    }
    return FieldAtoms.spoken(textStorage, range)
  }
}

// A field whose pills hear a press links the concrete overload.
@inline(__always) private func readPresses(
  _: some NSView, _: FieldAtoms, _: NSTextStorage
) {}

@MainActor func markAtoms(_ area: SceneTextAreaView) { (area as? MacMarkdownArea)?.markAtoms() }

/// The same pasteboard methods serve Copy, Cut, drags and services.
class MacAtomArea: MacAtomBase {
  private var selectedPills: Bool {
    guard atoms.enabled, let textStorage else { return false }
    return selectedRanges.contains { FieldAtoms.hasPill(textStorage, $0.rangeValue) }
  }

  override var writablePasteboardTypes: [NSPasteboard.PasteboardType] {
    guard selectedPills else { return super.writablePasteboardTypes }
    return [AtomTransfer.sourceType] + super.writablePasteboardTypes
  }

  override func writeSelection(to board: NSPasteboard, type: NSPasteboard.PasteboardType) -> Bool {
    let source = type == AtomTransfer.sourceType
    guard source || type == .string || type.rawValue == "NSStringPboardType",
      selectedPills, let textStorage
    else { return super.writeSelection(to: board, type: type) }
    let words = selectedRanges.map { value in
      let range = value.rangeValue
      let labels = source ? nil : FieldAtoms.replacingPills(textStorage, range)
      return copiedWords(self, labels ?? textStorage.attributedSubstring(from: range))
    }
    return board.setString(words.joined(), forType: type)
  }

  override var readablePasteboardTypes: [NSPasteboard.PasteboardType] {
    guard atoms.enabled else { return super.readablePasteboardTypes }
    return [AtomTransfer.sourceType] + super.readablePasteboardTypes
  }

  override func readSelection(from board: NSPasteboard, type: NSPasteboard.PasteboardType) -> Bool {
    guard type == AtomTransfer.sourceType, atoms.enabled else {
      return super.readSelection(from: board, type: type)
    }
    guard isEditable, !hasMarkedText(), !writingValue, let source = board.string(forType: type)
    else {
      return false
    }
    breakUndoCoalescing()
    if selectedRanges.count > 1, let textStorage {
      paste(source, over: selectedRanges.map(\.rangeValue), in: textStorage)
    } else {
      insertText(source, replacementRange: selectedRange())
    }
    breakUndoCoalescing()
    return true
  }

  // AppKit inserts once and removes every selected range. Keep the gaps in
  // the same edit so Undo restores them and the limit counts only one paste.
  private func paste(_ text: String, over ranges: [NSRange], in storage: NSTextStorage) {
    let span = NSUnionRange(ranges[0], ranges.last!)
    var kept = ""
    for (left, right) in zip(ranges, ranges.dropFirst()) {
      let gap = NSRange(NSMaxRange(left)..<right.location)
      kept += copiedWords(self, storage.attributedSubstring(from: gap))
    }
    var removed = span
    let source = sourceForSelection(&removed)
    removed.length -= kept.utf16.count
    let inserted = fittingText(self, text, source, removed)
    insertAppText(self, inserted + kept, span)
    let caret = NSRange(location: removed.location + inserted.utf16.count, length: 0)
    if let place = editorRange(forSourceRange: caret) { setSelectedRange(place) }
  }
}

@MainActor func copySource(_ text: NSTextStorage, _ range: NSRange) -> String {
  FieldAtoms.copySource(text, range)
}

// A Markdown editor expands each picture into its source.
@inline(__always) private func copiedWords<T>(_: T, _ text: NSAttributedString) -> String {
  text.string
}

@MainActor func copiedLabels(_ text: NSAttributedString) -> NSAttributedString {
  FieldAtoms.replacingPills(text, NSRange(0..<text.length)) ?? text
}
