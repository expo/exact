import AppKit

extension SceneBoxView {
  private var cancelHost: SessionView? {
    guard let host = enclosingSessionView(), host.views[nodeId] === self else { return nil }
    return host
  }
  override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool {
    if selector == #selector(accessibilityPerformCancel) {
      return cancelHost?.cancelTarget(from: self) != nil
    }
    return super.isAccessibilitySelectorAllowed(selector)
  }
  override func accessibilityPerformCancel() -> Bool {
    cancelHost?.cancelSelection(from: self) ?? false
  }
}

extension SessionView {
  override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool {
    if selector == #selector(accessibilityPerformCancel) { return cancelTarget(from: self) != nil }
    return super.isAccessibilitySelectorAllowed(selector)
  }
  override func accessibilityPerformCancel() -> Bool { cancelSelection(from: self) }

  fileprivate func cancelSelection(from source: NSView) -> Bool {
    guard let scene = snapshot, let id = cancelTarget(from: source) else { return false }
    return performAccessiblePress(id) { self.snapshot === scene }
  }

  fileprivate func cancelTarget(from source: NSView) -> UInt32? {
    guard let scene = snapshot, let window = macInputWindow(self),
      source.window === window, !source.isHiddenOrHasHiddenAncestor
    else { return nil }
    var match: UInt32?
    for id in scene.all {
      guard let row: ExactSceneAuthored = scene.row(id, .authored),
        row.state & macEscapeAction != 0, let node = scene.node(id),
        node.flags & (SceneFlag.pressable | SceneFlag.disabled) == SceneFlag.pressable,
        scene.acceptsTarget(id, generation: node.generation),
        let button = views[id], button.window === window, !button.isHiddenOrHasHiddenAncestor,
        !button.visibleRect.isEmpty
      else { continue }
      let path = scene.path(id)
      guard scene.isShown(path, in: self), macModalDialog(self).map(path.contains) != false,
        !path.contains(where: routeRoots.hides)
      else { continue }
      guard match == nil else { return nil }
      match = id
    }
    return match
  }
}
