import AppKit

// A flattened box still owns its place in the scene. An article and a paragraph with
// `user-select` each keep their selection independent. A scroller does so too, except in the rows
// of a list that selects them as one text.
extension Snapshot {
  fileprivate func selectionOwner(_ id: UInt32) -> UInt32? {
    var (current, crossed) = (id, false)
    while let node = node(current), node.flags & (SceneFlag.pressable | SceneFlag.editable) == 0 {
      let scrolls = node.flags & SceneFlag.scrolls != 0
      guard current == id || scrolls || node.kind == SceneKind.box.rawValue else { break }
      if let boundary: ExactSceneTextSelection = row(current, .textselection) {
        return current != id && boundary.enabled == 1 && (scrolls || !crossed) ? current : nil
      }
      crossed = crossed || scrolls
      guard let parent = UInt32(exactly: parent(current)) else { break }
      current = parent
    }
    return nil
  }
}

func selectionOwner(_ scene: Snapshot, _ id: UInt32) -> UInt32? { scene.selectionOwner(id) }

@MainActor func inheritedReader(
  _ host: SessionView, _ scene: Snapshot, _ id: UInt32, _ old: MacParagraph?, _ rect: NSRect
) -> MacParagraph? {
  guard let owner = scene.selectionOwner(id) else { return nil }
  let reader = old as? MacGroupReader ?? MacGroupReader(frame: rect)
  reader.sessionView = host
  reader.owner = owner
  return reader
}

@MainActor func groupReader(_ view: SceneTextView) -> NSTextView? {
  MacParagraph.reader(view) as? MacGroupReader
}

/// A paragraph of a group that keeps a text view of its own. The page's selection covers it like
/// the others.
@MainActor private final class MacGroupReader: MacParagraph {
  weak var sessionView: SessionView?
  var owner: UInt32 = 0

  private var paragraph: SceneTextView? { superview as? SceneTextView }
  private var page: MacPageReader? { sessionView.map(MacPageReader.of) }

  // A local keyboard selection or removeAllRanges replaces the selection of the page.
  override func setSelectedRanges(
    _ ranges: [NSValue], affinity: NSSelectionAffinity, stillSelecting: Bool
  ) {
    if selectedRanges != ranges, let page = sessionView?.editorData.pageReader { page.yield(self) }
    super.setSelectedRanges(ranges, affinity: affinity, stillSelecting: stillSelecting)
  }

  private func hitsLink(_ event: NSEvent) -> Bool {
    guard let window, let storage = textStorage else { return false }
    let point = window.convertPoint(toScreen: event.locationInWindow)
    let index = characterIndex(for: point)
    guard index < storage.length, storage.attribute(.link, at: index, effectiveRange: nil) != nil
    else { return false }
    // In the space after a wrapped line the nearest character can be on the next line.
    let range = NSRange(location: index, length: 1)
    return firstRect(forCharacterRange: range, actualRange: nil).contains(point)
  }

  override func mouseDown(with event: NSEvent) {
    let shift = event.modifierFlags.contains(.shift)
    guard !event.modifierFlags.contains(.control), let paragraph, let page else {
      return super.mouseDown(with: event)
    }
    if !shift, hitsLink(event) {
      // A press on selected words would drag them.
      page.clear()
      setSelectedRange(NSRange())
      window?.makeFirstResponder(self)
      return super.mouseDown(with: event)
    }
    page.press(paragraph, event)
  }

  override func menu(for event: NSEvent) -> NSMenu? {
    guard let paragraph, let page = sessionView?.editorData.pageReader,
      page.covers(event, in: paragraph)
    else { return super.menu(for: event) }
    return page.keep { super.menu(for: event) }
  }

  override func selectAll(_ sender: Any?) {
    guard let paragraph, let page else { return super.selectAll(sender) }
    page.selectAll(from: paragraph)
  }
}
