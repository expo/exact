import AppKit

// Keep the source with the label even after a row leaves the screen. Distinct values keep two
// identical pills side by side in separate runs.
private final class PagePill: NSObject {
  static let key = NSAttributedString.Key("ExactPagePill")
  let source: String
  let length: Int
  init(_ source: String, _ length: Int) {
    self.source = source
    self.length = length
  }
}

func markPagePills(
  _ text: NSAttributedString, _ labels: NSMutableAttributedString, _ place: (Int) -> Int
) {
  text.enumerateAttribute(.attachment, in: NSRange(0..<text.length)) { value, run, _ in
    guard let source = pillWords(value, .source) else { return }
    for at in run.location..<NSMaxRange(run) {
      let label = NSRange(place(at)..<place(at + 1))
      labels.addAttribute(PagePill.key, value: PagePill(source, label.length), range: label)
    }
  }
}

@inline(__always) func pageCopiesPills(_: MacPageReader) -> Bool { true }

extension MacPageReader {
  private var pagePills: [(NSRange, String)] {
    let selected = selectedRange()
    var pills: [(NSRange, String)] = []
    textStorage?.enumerateAttribute(PagePill.key, in: selected, options: .reverse) {
      value, run, _ in
      guard let pill = value as? PagePill, run.length == pill.length else { return }
      pills.append(
        (NSRange(location: run.location - selected.location, length: run.length), pill.source))
    }
    return pills
  }

  override var writablePasteboardTypes: [NSPasteboard.PasteboardType] {
    AtomTransfer.types(!pagePills.isEmpty)
  }

  override func writeSelection(to board: NSPasteboard, type: NSPasteboard.PasteboardType) -> Bool {
    guard selectedRange().length > 0 else { return false }
    let text = NSMutableString(string: (string as NSString).substring(with: selectedRange()))
    if type == AtomTransfer.sourceType {
      let pills = pagePills
      guard !pills.isEmpty else { return false }
      for (range, source) in pills { text.replaceCharacters(in: range, with: source) }
    } else if type != .string && type != AtomTransfer.serviceText {
      return false
    }
    return board.setString(text as String, forType: type)
  }
}
