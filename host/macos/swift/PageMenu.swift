/// AppKit must receive the opening press before the mouse is released. `send` hands the press to
/// the window, which comes to the front and marks the button as pressed if it takes the click.
@MainActor func beginPageMenu(
  _ host: SessionView, _ window: NSWindow, _ event: NSEvent, send: () -> Void
) -> Bool {
  let press = event.type == .leftMouseDown
  guard press || (event.type == .keyDown && event.keyCode == 125),
    event.modifierFlags.isDisjoint(with: press ? .control : [.command, .control, .option, .shift]),
    event.belongs(to: window), host.activePointerRoot(in: window) != nil
  else { return false }
  let start = press ? host.contentHit(at: event.locationInWindow) : window.firstResponder as? NSView
  let pressable = sequence(first: start, next: { $0?.superview }).first {
    ($0 as? SceneBoxView)?.isPressable == true
  }
  guard let button = pressable as? SceneControlView, press || button === start, !button.isDisabled,
    let scene = host.snapshot, pageMenu(host, scene, button.nodeId) != nil
  else { return false }
  let id = button.nodeId
  guard press else { return host.performAccessiblePress(id) }
  guard button.acceptsPointerPress(at: event.locationInWindow) else { return false }
  if !host.routePointer(event, from: window) {
    send()
  } else if !window.isKeyWindow {
    window.makeKeyAndOrderFront(nil)
  }
  guard button.pressed else { return true }
  // The menu takes the release, so the page's own contact ends here.
  host.pointerInput.end(host)
  _ = host.performAccessiblePress(id, mouse: event)
  button.setPressed(false)
  return true
}

@MainActor private func pageMenu(_ host: SessionView, _ scene: Snapshot, _ id: UInt32) -> UInt32? {
  guard let root = macInvokedMenu(scene, id), let button = host.views[id] as? SceneControlView,
    button.window === host.window, !button.isHiddenOrHasHiddenAncestor,
    !button.visibleContentBounds.isEmpty,
    let dialogs = host.dialogHostStorage as? MacDialogHost, !dialogs.background,
    !dialogs.isOpenDialog(root), fitsPageMenu(scene, root, owner: root, [])
  else { return nil }
  return root
}

// The context menu collector skips arbitrary content. A pull-down must preserve every visible row.
private func fitsPageMenu(
  _ scene: Snapshot, _ root: UInt32, owner: UInt32, _ ancestors: Set<UInt32>
) -> Bool {
  guard !ancestors.contains(root), !scene.displayNone(root) else { return false }
  if root == owner {
    guard let panel: ExactSceneDialog = scene.row(root, .dialog), panel.kind == 3,
      panel.closedby == 2, macDialogCanOpen(scene, root, false)
    else { return false }
  }
  let path = ancestors.union([root])
  var rows = false
  var nested = Set<UInt32>()
  var panels = Set<UInt32>()
  func visit(_ parent: UInt32) -> Bool {
    for id in scene.children(parent) where !scene.displayNone(id) {
      guard let node = scene.node(id) else { return false }
      let role = scene.role(id)
      if role == .separator { continue }
      if role == .menu {
        panels.insert(id)
        continue
      }
      let group = role == .group && macGroupRow(scene, id) != nil
      if node.kind == SceneKind.box.rawValue, role == .none || role == .group,
        !group, (scene.row(id, .dialog) as ExactSceneDialog?) == nil
      {
        if !visit(id) { return false }
        continue
      }
      if !group {
        guard node.kind == SceneKind.button.rawValue || node.kind == SceneKind.pressable.rawValue,
          let part: ExactSceneDialogPart = scene.row(id, .dialogpart), part.part == 4,
          part.owner == owner
        else { return false }
        var hasImage = false
        for child in scene.children(id) where !scene.displayNone(child) {
          if scene.node(child)?.kind == SceneKind.text.rawValue { continue }
          guard !hasImage, let kind = scene.node(child)?.kind,
            isImageSceneKind(kind), macRowSymbol(scene, id).0 != nil
          else { return false }
          hasImage = true
        }
      }
      if let sub = macSubmenu(scene, id), !path.contains(sub) {
        guard fitsPageMenu(scene, sub, owner: sub == id ? owner : sub, path) else { return false }
        nested.insert(sub)
      }
      rows = true
    }
    return true
  }
  return visit(root) && rows && panels.isSubset(of: nested)
}

@MainActor func showPageMenu(_ host: SessionView, _ scene: Snapshot, _ id: UInt32, _ root: UInt32)
  -> Bool
{
  guard pageMenu(host, scene, id) == root, let owner = scene.node(id),
    let target = scene.node(root), let menus = host.menuHostStorage as? MacMenuHost,
    let dialogs = host.dialogHostStorage as? MacDialogHost, let button = host.views[id],
    let window = button.window
  else { return false }
  host.pendingContextMenu = nil
  menus.activeContextMenu?.cancelTracking()
  menus.menuRequest += 1
  let request = menus.menuRequest
  menus.lists.onList = false
  menus.context = (id, owner.generation, root, target.generation, .zero)
  let menu = menus.buildMenu(root, scene, request, [], page: true)
  menu.delegate = menus
  menus.activeContextMenu = menu
  let rect = window.convertToScreen(button.convert(button.bounds, to: nil))
  let height = menu.size.height
  let below = rect.minY - 2
  let above = below - height < (window.screen?.visibleFrame.minY ?? 0)
  let corner = NSPoint(x: rect.minX, y: above ? rect.maxY + 2 + height : below)
  let point = host.convert(window.convertPoint(fromScreen: corner), from: nil)
  let opening = MacDialogOpening(node: root, generation: target.generation, kind: 3)
  dialogs.notifyToggle(opening, open: true)
  let closed = { [weak dialogs] in dialogs?.notifyToggle(opening, open: false) ?? () }
  if !menus.offerContextMenu(menu, in: host, at: point, closed: closed) {
    menu.popUp(positioning: nil, at: point, in: host)
    if menus.menuRequest == request { menus.context = nil }
    closed()
  }
  return true
}
