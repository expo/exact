@MainActor private func redrawMacLook(_ host: SessionView, _ id: UInt32) {
  drawHover(host, id, macLookPath(host).contains { $0.node == id })
}

// AppKit reports the direction for native traversal. The scene's own Tab loop and
// arrow-key groups call this after AppKit accepts their chosen first responder.
@MainActor func macKeyboardLook(_ host: SessionView, _ view: NSView) {
  guard let box = view as? SceneBoxView, box.window?.firstResponder === box else { return }
  box.showKeyboardLook(host)
}

// AppKit keeps the first responder when its window gives up the keyboard.
@MainActor private final class KeyboardLook: NSObject {
  static let key = unsafeBitCast(KeyboardLook.self, to: UnsafeRawPointer.self)
  let generation: UInt32
  private weak var box: SceneBoxView?
  private(set) var visible = true

  init(_ box: SceneBoxView, _ generation: UInt32) {
    self.box = box
    self.generation = generation
    super.init()
    for name in [NSWindow.didResignKeyNotification, NSWindow.didBecomeKeyNotification] {
      NotificationCenter.default.addObserver(
        self, selector: #selector(keyChanged), name: name, object: box.window)
    }
  }

  deinit { NotificationCenter.default.removeObserver(self) }

  @objc private func keyChanged(_ note: Notification) {
    let active = note.name == NSWindow.didBecomeKeyNotification
    guard visible != active, let box, let host = box.enclosingSessionView() else { return }
    visible = active
    redrawMacLook(host, box.nodeId)
  }
}

extension SceneBoxView {
  fileprivate var keyboardLook: KeyboardLook? {
    get { objc_getAssociatedObject(self, KeyboardLook.key) as? KeyboardLook }
    set {
      objc_setAssociatedObject(self, KeyboardLook.key, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  fileprivate func showKeyboardLook(_ host: SessionView) {
    guard let node = host.snapshot?.node(nodeId), keyboardLook?.generation != node.generation
    else { return }
    keyboardLook = KeyboardLook(self, node.generation)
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
    guard keyboardLook != nil else { return }
    keyboardLook = nil
    if let host = enclosingSessionView() { redrawMacLook(host, nodeId) }
  }
}

@MainActor func forgetKeyboardLook(_ box: SceneBoxView) {
  box.clearKeyboardLook()
}

@MainActor func macPointerLook(_ host: SessionView, _ event: NSEvent) {
  switch event.type {
  case .leftMouseDown, .rightMouseDown, .otherMouseDown: break
  default: return
  }
  // A manual popover leaves its document open to clicks.
  let window = event.window ?? NSApp.window(withWindowNumber: event.windowNumber)
  guard let box = window?.firstResponder as? SceneBoxView, host.views[box.nodeId] === box else {
    return
  }
  box.clearKeyboardLook()
}

@MainActor func hasKeyboardLook(_ view: NSView?) -> Bool {
  (view as? SceneBoxView)?.keyboardLook != nil
}

@MainActor func refreshFocusLooks(_ host: SessionView, _ path: [ExactSceneTarget]) {
  // A popover can report its document’s responder. Paint it only in its own window.
  func refresh(_ window: NSWindow?) {
    guard let box = window?.firstResponder as? SceneBoxView, box.window === window,
      box.keyboardLook != nil,
      host.views[box.nodeId] === box, !path.contains(where: { $0.node == box.nodeId })
    else { return }
    drawHover(host, box.nodeId, false)
  }
  refresh(host.window)
  eachMacPresentationWindow(host, refresh)
}

@MainActor func applyFocusLook(
  _ host: SessionView, _ view: NSView, _ row: inout ExactSceneHoverFeedback?
) {
  guard let box = view as? SceneBoxView, let scene = host.snapshot else { return }
  let id = box.nodeId
  var paint = row ?? ExactSceneHoverFeedback()
  var flags: UInt32 = 0
  if let look = box.keyboardLook {
    if let node = scene.node(id), node.generation == look.generation,
      node.flags & SceneFlag.disabled == 0, !scene.inert(id), !box.isHiddenOrHasHiddenAncestor
    {
      if look.visible {
        flags = exact_snapshot_focus_look(scene.raw, id, &paint)
        if flags != 0 { row = paint }
      }
    } else {
      box.keyboardLook = nil
    }
  }
  turnMacUniform(host, keyed: id, flags != 0, flags & 2 != 0)
}
