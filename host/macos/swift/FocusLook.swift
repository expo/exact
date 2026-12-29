@MainActor private func redrawMacLook(_ host: SessionView, _ id: UInt32) {
  drawHover(host, id, macLookPath(host).contains { $0.node == id })
}

// AppKit reports the direction for native traversal. The scene's own Tab loop and
// arrow-key groups call this after AppKit accepts their chosen first responder.
@MainActor func macKeyboardLook(_ host: SessionView, _ view: NSView) {
  guard let box = view as? SceneBoxView, box.window?.firstResponder === box else { return }
  box.showKeyboardLook(host)
}

@MainActor private let keyLook = unsafeBitCast(SceneBoxView.self, to: UnsafeRawPointer.self)

extension SceneBoxView {
  fileprivate var keyGeneration: UInt32? {
    get { objc_getAssociatedObject(self, keyLook) as? UInt32 }
    set { objc_setAssociatedObject(self, keyLook, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC) }
  }

  fileprivate func showKeyboardLook(_ host: SessionView) {
    guard let node = host.snapshot?.node(nodeId), keyGeneration != node.generation else { return }
    keyGeneration = node.generation
    redrawMacLook(host, nodeId)
  }

  override func becomeFirstResponder() -> Bool {
    guard super.becomeFirstResponder() else { return false }
    if let window, window.keyViewSelectionDirection != .directSelection,
      let host = enclosingSessionView()
    {
      showKeyboardLook(host)
    }
    return true
  }

  override func resignFirstResponder() -> Bool {
    guard super.resignFirstResponder() else { return false }
    clearKeyboardLook()
    return true
  }

  fileprivate func clearKeyboardLook() {
    guard keyGeneration != nil else { return }
    keyGeneration = nil
    if let host = enclosingSessionView() { redrawMacLook(host, nodeId) }
  }
}

@MainActor func forgetKeyboardLook(_ box: SceneBoxView) {
  box.clearKeyboardLook()
}

@MainActor func macPointerLook(_ host: SessionView, _ event: NSEvent) {
  guard let window = macInputWindow(host), event.belongs(to: window) else { return }
  (window.firstResponder as? SceneBoxView)?.clearKeyboardLook()
}

@MainActor func macKeyLookID(_ host: SessionView) -> UInt32? {
  guard let box = macInputWindow(host)?.firstResponder as? SceneBoxView, box.keyGeneration != nil
  else { return nil }
  return box.nodeId
}

@MainActor func applyFocusLook(
  _ host: SessionView, _ view: NSView, _ row: inout ExactSceneHoverFeedback?
) {
  guard let box = view as? SceneBoxView, let scene = host.snapshot else { return }
  let id = box.nodeId
  var paint = row ?? ExactSceneHoverFeedback()
  var flags: UInt32 = 0
  if let generation = box.keyGeneration, let node = scene.node(id),
    node.generation == generation, node.flags & SceneFlag.disabled == 0,
    !scene.inert(id), !box.isHiddenOrHasHiddenAncestor
  {
    flags = exact_snapshot_focus_look(scene.raw, id, &paint)
    if flags != 0 { row = paint }
  }
  turnMacUniform(host, keyed: id, flags != 0, flags & 2 != 0)
}
