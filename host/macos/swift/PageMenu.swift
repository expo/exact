// AppKit must receive the opening press before the mouse is released.
@MainActor func beginPageMenu(_ host: SessionView, _ window: NSWindow, _ event: NSEvent) -> Bool {
  let button: SceneControlView?
  switch event.type {
  case .leftMouseDown where !event.modifierFlags.contains(.control):
    guard host.activePointerRoot(in: window) != nil else { return false }
    button = host.contentHit(at: event.locationInWindow) as? SceneControlView
  case .keyDown where event.keyCode == 125:
    guard event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty
    else { return false }
    button = window.firstResponder as? SceneControlView
  default: return false
  }
  guard let button, !button.isDisabled, let scene = host.snapshot,
    pageMenu(host, scene, button.nodeId) != nil
  else { return false }
  return host.performAccessiblePress(
    button.nodeId, mouse: event.type == .leftMouseDown ? event : nil)
}

@MainActor private func pageMenu(_ host: SessionView, _ scene: Snapshot, _ id: UInt32) -> UInt32? {
  guard scene.node(id)?.kind == SceneKind.button.rawValue,
    let root = macInvokedMenu(scene, id), let dialog: ExactSceneDialog = scene.row(root, .dialog),
    dialog.kind == 3, dialog.closedby == 2, macDialogCanOpen(scene, root, false),
    let button = host.views[id] as? SceneControlView, button.window === host.window,
    !button.visibleContentBounds.isEmpty,
    !ProcessInfo.processInfo.arguments.contains("--exact-background"),
    let dialogs = host.dialogHostStorage as? MacDialogHost, !dialogs.isOpenDialog(root),
    fitsPageMenu(scene, root, [])
  else { return nil }
  return root
}

// The context menu collector skips arbitrary content. A pull-down must preserve every visible row.
private func fitsPageMenu(_ scene: Snapshot, _ root: UInt32, _ ancestors: Set<UInt32>) -> Bool {
  guard !ancestors.contains(root), !scene.displayNone(root) else { return false }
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
          let part: ExactSceneDialogPart = scene.row(id, .dialogpart), part.part == 4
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
        if sub != id {
          guard let panel: ExactSceneDialog = scene.row(sub, .dialog),
            panel.kind == 3, panel.closedby == 2
          else { return false }
        }
        guard fitsPageMenu(scene, sub, path) else { return false }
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
    let target = scene.node(root),
    let menus = host.menuHostStorage as? MacMenuHost, let button = host.views[id],
    let window = button.window
  else { return false }
  host.pendingContextMenu = nil
  menus.activeContextMenu?.cancelTracking()
  menus.menuRequest += 1
  let request = menus.menuRequest
  menus.lists.onList = false
  menus.context = (id, owner.generation, root, target.generation, .zero)
  defer { if menus.menuRequest == request { menus.context = nil } }
  let menu = menus.buildMenu(root, scene, request, [], page: true)
  let rect = window.convertToScreen(button.convert(button.bounds, to: nil))
  let height = menu.size.height
  let below = rect.minY - 2
  let above = below - height < (window.screen?.visibleFrame.minY ?? 0)
  menu.popUp(
    positioning: nil, at: NSPoint(x: rect.minX, y: above ? rect.maxY + 2 + height : below), in: nil)
  return true
}
