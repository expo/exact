import AppKit

/// Linked only with a list that has `bind=`. A click on a row gives its list the keys, as in
/// AppKit's table, unless the row leaves the focus where it is.
@MainActor func focusMacList(_ row: SceneControlView) {
  guard let scene = row.enclosingSessionView()?.snapshot, let window = row.window,
    selectionState(scene, row.nodeId) & SceneState.selectionMode != 0,
    !macRetainsFocus(scene, row.nodeId)
  else { return }
  let owners = sequence(first: row as NSView, next: \.superview)
  guard let list = owners.first(where: { ($0 as? SceneScrollView)?.selects == true }),
    window.firstResponder !== list
  else { return }
  window.makeFirstResponder(list)
}

@MainActor private func selectionState(_ scene: Snapshot, _ id: UInt32) -> UInt32 {
  let authored: ExactSceneAuthored? = scene.row(id, .authored)
  return authored?.state ?? 0
}

extension SceneScrollView {
  fileprivate var selects: Bool {
    guard let scene = host?.snapshot else { return false }
    return selectionState(scene, nodeId) & SceneState.boundList != 0
  }

  override var acceptsFirstResponder: Bool { selects || super.acceptsFirstResponder }

  // Edit > Select All looks for the first responder that has the method.
  override func responds(to selector: Selector!) -> Bool {
    selector == #selector(selectAll(_:)) ? selects : super.responds(to: selector)
  }

  override func selectAll(_ sender: Any?) { _ = move(8) }

  override func keyDown(with event: NSEvent) {
    guard selects else { return super.keyDown(with: event) }
    let flags = event.modifierFlags
    switch event.specialKey {
    case .upArrow?, .downArrow?:
      // The bits of `keys` in the engine's `selection.rs`.
      let key =
        (event.specialKey == .upArrow ? 1 : 0) | (flags.contains(.shift) ? 2 : 0)
        | (flags.contains(.option) ? 4 : 0)
      if !move(key) { nextResponder?.keyDown(with: event) }
    case .home?, .end?, .pageUp?, .pageDown?: super.keyDown(with: event)
    // A scroll view would scroll for Space. The app and the window have these keys.
    default: nextResponder?.keyDown(with: event)
    }
  }

  private func move(_ key: Int) -> Bool {
    guard let host, let session = host.session else { return false }
    host.flushPendingFocusOut()
    guard let scene = host.snapshot, let node = scene.node(nodeId) else { return false }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: nodeId, generation: node.generation)
    let kind = SceneNativeEvent.controlChange.rawValue
    guard postAppNativeEvent(session, target, kind, String(key), scene) else { return false }
    host.take()
    return true
  }
}
