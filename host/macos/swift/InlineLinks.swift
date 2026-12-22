import AppKit

/// Range geometry in the same Core Text lines that paint a read-only label.
struct MacTextFragments {
  private let lines: [CTLine]
  private let origins: [CGPoint]
  private let content: CGRect

  @MainActor init?(_ view: SceneTextView) {
    guard let label = view.label else { return nil }
    (lines, origins) = view.textLines(label, view.readerText(label))
    content = label.contentRect(view.bounds)
  }

  func enumerate(in selection: NSRange? = nil, _ visit: (CTRun, CGRect) -> Void) {
    for (line, origin) in zip(lines, origins) {
      for run in CTLineGetGlyphRuns(line) as! [CTRun] where CTRunGetGlyphCount(run) > 0 {
        let source = CTRunGetStringRange(run)
        let range = NSRange(location: source.location, length: source.length)
        let selected = selection.map { NSIntersectionRange($0, range) } ?? range
        guard selected.length > 0 else { continue }
        var start = CGPoint.zero
        CTRunGetPositions(run, CFRange(location: 0, length: 1), &start)
        var ascent: CGFloat = 0
        var descent: CGFloat = 0
        let width = CGFloat(CTRunGetTypographicBounds(run, CFRange(), &ascent, &descent, nil))
        let rtl = CTRunGetStatus(run).contains(.rightToLeft)
        // At a bidi boundary the caret has two positions. Use this run's own edges.
        func edge(_ index: Int) -> CGFloat {
          if index == range.location { return start.x + (rtl ? width : 0) }
          if index == NSMaxRange(range) { return start.x + (rtl ? 0 : width) }
          return CGFloat(CTLineGetOffsetForStringIndex(line, index, nil))
        }
        let a = edge(selected.location)
        let b = edge(NSMaxRange(selected))
        let rect = CGRect(
          x: origin.x + min(a, b), y: origin.y - ascent, width: abs(b - a), height: ascent + descent
        ).intersection(content)
        if !rect.isEmpty { visit(run, rect) }
      }
    }
  }

  func rects(_ range: NSRange) -> [CGRect] {
    var result: [CGRect] = []
    enumerate(in: range) { _, rect in result.append(rect) }
    return result
  }

  func insertion(at point: CGPoint) -> Int? {
    var nearest: (distance: CGFloat, line: CTLine, origin: CGPoint)?
    for (line, origin) in zip(lines, origins) {
      var ascent: CGFloat = 0
      var descent: CGFloat = 0
      CTLineGetTypographicBounds(line, &ascent, &descent, nil)
      let distance = max(0, origin.y - ascent - point.y, point.y - origin.y - descent)
      if distance < (nearest?.distance ?? .infinity) { nearest = (distance, line, origin) }
    }
    guard let nearest else { return nil }
    let index = CTLineGetStringIndexForPosition(
      nearest.line, CGPoint(x: point.x - nearest.origin.x, y: nearest.origin.y - point.y))
    return index == kCFNotFound ? nil : index
  }
}

// Recycled labels can share a bitmap. Keep link geometry with the receiving view.
struct MacInlineHits {
  private var size = CGSize.zero
  private var fragments: [(CGRect, UInt32)] = []

  @MainActor mutating func layout(_ view: SceneTextView) -> [(CGRect, UInt32)] {
    guard size != view.bounds.size else { return fragments }
    size = view.bounds.size
    fragments.removeAll(keepingCapacity: true)
    guard let label = view.label, label.runs.hasLinks else { return [] }
    MacTextFragments(view)?.enumerate { run, rect in
      let attrs = CTRunGetAttributes(run) as NSDictionary
      if let id = attrs[MacInlineRuns.linkKey] as? UInt32 { fragments.append((rect, id)) }
    }
    return fragments
  }

  @MainActor mutating func link(in view: SceneTextView, at point: NSPoint) -> SceneLinkTextView? {
    guard view.label?.runs.joined != nil, !view.isHidden, view.frame.contains(point)
    else { return nil }
    let local = view.convert(point, from: view.superview)
    guard let (_, id) = layout(view).first(where: { $0.0.contains(local) }) else { return nil }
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

extension SceneLinkTextView {
  override func accessibilityFrame() -> NSRect {
    guard bounds.isEmpty, let window, !isHiddenOrHasHiddenAncestor else {
      return super.accessibilityFrame()
    }
    var parent = superview
    while let view = parent as? SceneTextView {
      let rect = view.inlineHits.layout(view).reduce(CGRect.null) { frame, run in
        run.1 == nodeId ? frame.union(run.0) : frame
      }
      if !rect.isNull { return window.convertToScreen(view.convert(rect, to: nil)) }
      parent = view.superview
    }
    return super.accessibilityFrame()
  }
}

extension SceneTextView {
  override func accessibilityChildrenInNavigationOrder() -> [NSAccessibilityElementProtocol]? {
    // Sorting by frame moves zero-size text siblings ahead of their link.
    guard label?.runs.hasLinks == true else {
      return super.accessibilityChildrenInNavigationOrder()
    }
    return accessibilityChildren() as? [NSAccessibilityElementProtocol]
  }
}
