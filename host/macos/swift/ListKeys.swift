import AppKit

/// Linked only with a list that has `bind=`. A click on a row gives its list the keys, as in
/// AppKit's table, unless the row leaves the focus where it is.
@MainActor func focusMacList(_ row: SceneControlView) {
  guard let scene = row.enclosingSessionView()?.snapshot, let window = row.window,
    selectionState(scene, row.nodeId) & macBoundRowMask != 0, !macRetainsFocus(scene, row.nodeId)
  else { return }
  let owners = sequence(first: row as NSView, next: \.superview)
  guard let list = owners.lazy.compactMap(macListKeyView).first, window.firstResponder !== list
  else { return }
  window.makeFirstResponder(list)
}

/// `NSScrollView` hands the focus to its document view, so a list is a Tab stop as that view.
@MainActor func macListKeyView(_ view: NSView) -> NSView? {
  let document = view as? FlippedDocumentView ?? (view as? SceneScrollView)?.flippedDoc
  return document?.selects == true ? document : nil
}

/// A list that has the focus. Its own `keydown` hears a key before one around it.
@MainActor func macListKeyNode(_ focused: NSResponder?) -> UInt32? {
  guard let document = focused as? FlippedDocumentView, document.selects else { return nil }
  return document.scrollOwner?.nodeId
}

@MainActor private func selectionState(_ scene: Snapshot, _ id: UInt32) -> UInt32 {
  let authored: ExactSceneAuthored? = scene.row(id, .authored)
  return authored?.state ?? 0
}

extension FlippedDocumentView {
  fileprivate var selects: Bool {
    guard let scroll = scrollOwner, let scene = scroll.host?.snapshot else { return false }
    return selectionState(scene, scroll.nodeId) & macBoundListMask != 0
  }

  override var acceptsFirstResponder: Bool { selects }

  // Edit > Select All looks for the first responder that has the method.
  override func responds(to selector: Selector!) -> Bool {
    selector == #selector(selectAll(_:)) ? selects : super.responds(to: selector)
  }

  override func selectAll(_ sender: Any?) { move(8) }

  override func keyDown(with event: NSEvent) {
    let keys: [NSEvent.SpecialKey] = [.upArrow, .downArrow, .home, .end, .pageUp, .pageDown]
    guard selects, let scroll = scrollOwner, let host = scroll.host, let key = event.specialKey,
      keys.contains(key)
    else { return super.keyDown(with: event) }
    // An app's `keydown` hears the key first and can prevent what the list does with it.
    if host.editorData.delivered !== event, host.dispatchMacKeyEvent(event, defaultOf: self) {
      return
    }
    let clip = scroll.contentView
    let (at, end) = (clip.scrollPosition, clip.scrollRange.height)
    let page = max(1, clip.bounds.height - scroll.verticalPageScroll)
    func show(_ y: CGFloat) { scroll.revealPosition(CGPoint(x: at.x, y: min(end, max(0, y)))) }
    switch key {
    case .home: show(0)
    case .end: show(end)
    case .pageUp: show(at.y - page)
    case .pageDown: show(at.y + page)
    default:
      // The bits of `keys` in the engine's `selection.rs`.
      let flags = event.modifierFlags
      move(
        (key == .upArrow ? 1 : 0) | (flags.contains(.shift) ? 2 : 0)
          | (flags.contains(.option) ? 4 : 0))
    }
  }

  private func move(_ key: Int) {
    guard let scroll = scrollOwner, let host = scroll.host, let session = host.session else {
      return
    }
    host.flushPendingFocusOut()
    guard let scene = host.snapshot, let node = scene.node(scroll.nodeId) else { return }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: node.node, generation: node.generation)
    let kind = SceneNativeEvent.controlchange.rawValue
    if postAppNativeEvent(session, target, kind, String(key), scene) { host.take() }
  }
}
