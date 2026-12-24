import AppKit

@MainActor class MacParagraphBase: NSTextView {
  private weak var host: SessionView?
  private var node: UInt32 = 0
  private weak var handledClick: NSEvent?

  func bindMenu(_ host: SessionView, _ id: UInt32) {
    self.host = host
    node = id
  }

  // NSTextView selects the clicked word inside super.menu(for:).
  private func request(_ event: NSEvent, replacingOnly: Bool) -> Bool {
    guard let host, host.views[node] === superview, let scene = host.snapshot,
      let owner = scene.node(node), appContextTarget(scene, owner)
    else { return false }
    let text: ExactSceneText? = scene.row(node, .text)
    let replace = text?.selectable == 2 || snapshotContextMenuTarget(scene, node) != nil
    if replacingOnly && !replace { return false }
    host.flushPendingFocusOut()
    host.triggerContextMenu(for: node, at: host.convert(event.locationInWindow, from: nil))
    return replace
  }

  override func rightMouseDown(with event: NSEvent) {
    if !request(event, replacingOnly: true) { super.rightMouseDown(with: event) }
  }

  override func menu(for event: NSEvent) -> NSMenu? {
    guard request(event, replacingOnly: false) else { return super.menu(for: event) }
    handledClick = event
    return nil
  }

  override func mouseDown(with event: NSEvent) {
    // A Control-click falls through when menu(for:) returns nil.
    if event !== handledClick { super.mouseDown(with: event) }
  }
}
