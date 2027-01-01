private func titleWhiteSpace(_: some Any) -> UInt32 { 0 }

extension Snapshot {
  /// Native layout joins trimmed captions and uses the first contributing text node's font.
  func buttonCaption(_ ids: [UInt32]) -> (title: String, first: UInt32?) {
    var parts = [String]()
    var first: UInt32?
    for id in ids {
      let scalars = text(id).unicodeScalars
      guard let start = scalars.firstIndex(where: { !$0.properties.isWhitespace }),
        let end = scalars.lastIndex(where: { !$0.properties.isWhitespace })
      else { continue }
      if first == nil { first = id }
      // UIKit draws every space of a title. Layout collapses those of normal (0) and nowrap (2) text.
      let style: ExactSceneTextStyle? = row(id, .textstyle)
      let spaces = [0, 2].contains(style.map { titleWhiteSpace($0) } ?? 0) ? " \t\n\r\u{0C}" : ""
      let words = scalars[start...end].split { spaces.unicodeScalars.contains($0) }
      parts.append(words.map { String($0) }.joined(separator: " "))
    }
    return (parts.joined(separator: " "), first)
  }

  func buttonTitleInk(_ title: UInt32?, button: UInt32) -> ExactSceneTextColour? {
    title.flatMap { row($0, .textcolour) } ?? row(button, .textcolour)
  }
}
