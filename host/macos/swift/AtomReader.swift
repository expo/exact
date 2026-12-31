import AppKit

extension MacParagraph {
  /// The text where it shows more than its own characters.
  fileprivate var atoms: NSAttributedString? {
    textStorage.flatMap { hasStandIns($0, NSRange(location: 0, length: $0.length)) ? $0 : nil }
  }

  private var selectionWithStandIns: NSAttributedString? {
    guard let textStorage,
      selectedRanges.contains(where: { hasStandIns(textStorage, $0.rangeValue) })
    else { return nil }
    return textStorage
  }

  override var writablePasteboardTypes: [NSPasteboard.PasteboardType] {
    guard let text = selectionWithStandIns else { return super.writablePasteboardTypes }
    return AtomTransfer.types(
      selectedRanges.contains { text.containsAttachments(in: $0.rangeValue) })
  }

  override func writeSelection(to board: NSPasteboard, type: NSPasteboard.PasteboardType) -> Bool {
    guard let text = selectionWithStandIns else {
      return super.writeSelection(to: board, type: type)
    }
    guard writablePasteboardTypes.contains(type) else { return false }
    let words: PillWords = type == AtomTransfer.sourceType ? .source : .label
    return board.setString(
      selectedRanges.map { atomSource(text, $0.rangeValue, words) }.joined(), forType: type)
  }

  override func accessibilityValue() -> String? {
    guard atoms != nil, let view = superview as? SceneTextView, let label = view.label else {
      return super.accessibilityValue()
    }
    return atomSpeech(view) ?? label.text
  }

  override func accessibilityString(for range: NSRange) -> String? {
    guard let atoms, range.location >= 0, NSMaxRange(range) <= atoms.length else {
      return super.accessibilityString(for: range)
    }
    return atomSource(atoms, range, .spoken)
  }
}

@MainActor private func readAtoms(_ owner: NSView) -> NSAttributedString? {
  (owner as? SceneTextView).flatMap { MacParagraph.reader($0) }?.atoms
}

/// The offsets that `selectionchange` gives for a range, which count the words of each pill.
@MainActor func atomOffsets(_ owner: NSView, _ range: NSRange) -> NSRange {
  readAtoms(owner).map { appRange($0, range) } ?? range
}

/// The selected text, with each pill's words in its place.
@MainActor func atomWords(_ owner: NSView, _ range: NSRange, _ text: String) -> String {
  readAtoms(owner).map { atomSource($0, range, .label) } ?? text
}

// A text with inline atoms links the concrete overload.
@inline(__always) private func atomSpeech<T>(_: T) -> String? { nil }

func paragraphTypes(_ range: NSRange, _ parts: () -> [(NSAttributedString, Int)])
  -> [NSPasteboard.PasteboardType]
{
  AtomTransfer.types(parts().contains { hasSelectedPill($0.0, $0.1, range) })
}

func copiedText(
  _ text: String, _ range: NSRange, _ type: NSPasteboard.PasteboardType,
  _ parts: () -> [(NSAttributedString, Int)]
) -> String {
  paragraphText(text, range, parts(), type == AtomTransfer.sourceType ? .source : .label)
}
