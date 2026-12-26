import Foundation

/// How VoiceOver reads the texts with `speak-as` (LLP 1172.015 E3).
extension Snapshot {
  private func accessState(_ id: UInt32) -> UInt32 {
    (row(id, .authored) as ExactSceneAuthored?)?.state ?? 0
  }

  /// The texts with `speak-as` and the nodes around them. The name of each of these can hold one.
  func aroundSpokenText() -> Set<UInt32> {
    let marks = SpokenState.spellOut | SpokenState.literalPunctuation
    var nodes = Set<UInt32>()
    for id in all where accessState(id) & marks != 0 {
      var at = Int64(id)
      while let node = UInt32(exactly: at), nodes.insert(node).inserted { at = parent(node) }
    }
    return nodes
  }

  /// `name`, which is the name of `element`, with `spell` and `punctuation` on the texts that ask
  /// for them, or nil if none does. A name holds its texts in the order of the scene, so the search
  /// for each starts behind the one before it.
  func spoken(
    _ name: String, of element: UInt32, spell: NSAttributedString.Key,
    punctuation: NSAttributedString.Key
  ) -> NSAttributedString? {
    let result = NSMutableAttributedString(string: name)
    let paragraph = node(element)?.kind == SceneKind.text.rawValue
    let merged = !paragraph && (row(element, .label) as ExactSceneLabel?) != nil
    let ways = SpokenState.normal | SpokenState.spellOut | SpokenState.literalPunctuation
    var (rest, marked) = (NSRange(location: 0, length: result.length), false)
    func read(_ id: UInt32, _ outer: UInt32) {
      let state = accessState(id)
      let way = state & ways == 0 ? outer : state & ways
      let named = (row(id, .label) as ExactSceneLabel?) != nil
      let words = named || node(id)?.kind == SceneKind.text.rawValue
      // The compiler hides the words that it has put into the name of a merged element. Any other
      // hidden node is not in the name, such as a list that the element offers as details.
      guard !displayNone(id), id == element || state & SpokenState.hidden == 0 || merged && words
      else { return }
      let inner = children(id)
      if !inner.isEmpty, id == element || !named {
        for child in inner { read(child, way) }
        return
      }
      let text = self.name(id).trimmingCharacters(in: .whitespacesAndNewlines)
      let found = result.mutableString.range(of: text, options: .literal, range: rest)
      guard found.location != NSNotFound else { return }
      let end = NSMaxRange(found)
      rest = NSRange(location: end, length: result.length - end)
      for (state, key) in [
        (SpokenState.spellOut, spell), (SpokenState.literalPunctuation, punctuation),
      ] where way & state != 0 {
        result.addAttribute(key, value: true, range: found)
        marked = true
      }
    }
    read(element, 0)
    return marked ? result : nil
  }
}
