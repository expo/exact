import AppKit

// A row may reuse another label's bitmap. Resolve fragments lazily in the receiving view.
struct MacInlineHits {
  private var size = CGSize.zero
  private var fragments: [(CGRect, UInt32)] = []

  @MainActor mutating func link(in view: SceneTextView, at point: NSPoint) -> SceneLinkTextView? {
    guard let label = view.label, label.runs.joined != nil, !view.isHidden,
      view.frame.contains(point)
    else { return nil }
    if size != view.bounds.size {
      size = view.bounds.size
      fragments.removeAll(keepingCapacity: true)
      guard label.runs.hasLinks else { return nil }
      let (lines, origins) = view.textLines(label, view.readerText(label))
      for (line, origin) in zip(lines, origins) {
        for run in CTLineGetGlyphRuns(line) as! [CTRun] where CTRunGetGlyphCount(run) > 0 {
          let attrs = CTRunGetAttributes(run) as NSDictionary
          guard let id = attrs[MacInlineRuns.linkKey] as? UInt32 else { continue }
          var start = CGPoint.zero
          CTRunGetPositions(run, CFRange(location: 0, length: 1), &start)
          var ascent: CGFloat = 0
          var descent: CGFloat = 0
          let width = CTRunGetTypographicBounds(run, CFRange(), &ascent, &descent, nil)
          let rect = CGRect(
            x: origin.x + start.x, y: origin.y - ascent,
            width: width, height: ascent + descent)
          fragments.append((rect, id))
        }
      }
    }
    guard !fragments.isEmpty else { return nil }
    let local = view.convert(point, from: view.superview)
    guard let (_, id) = fragments.first(where: { $0.0.contains(local) }) else { return nil }
    var stack = view.subviews
    while let child = stack.popLast() {
      if let link = child as? SceneLinkTextView, link.nodeId == id {
        return link.isDisabled || link.pointerEventsNone || link.isHiddenOrHasHiddenAncestor
          ? nil : link
      }
      stack.append(contentsOf: child.subviews)
    }
    return nil
  }
}
