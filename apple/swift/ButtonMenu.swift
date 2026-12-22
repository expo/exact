import UIKit

func menuTarget(_ scene: Snapshot?, _ id: UInt32) -> UInt32? {
  // Ordinary panels use the same toggle command.
  guard let scene, let binding: ExactSceneInvocation = scene.row(id, .invocation),
    binding.command == 6, scene.role(binding.target) == .menu
  else { return nil }
  return binding.target
}

@MainActor
func bindButtonMenu(_ host: SessionView, _ view: UIView, _ node: ExactSceneNode?) {
  guard let button = view as? SceneButton else { return }
  guard let node, menuTarget(host.snapshot, node.node) != nil else {
    if button.showsMenuAsPrimaryAction {
      button.showsMenuAsPrimaryAction = false
      button.menu = nil
      if #available(iOS 17, *) { button.accessibilityValueBlock = nil }
    }
    return
  }
  if button.showsMenuAsPrimaryAction { return }
  if #available(iOS 17, *) {
    button.accessibilityValueBlock = { [weak host, weak button] in
      guard let scene = host?.snapshot, let button, let id = UInt32(exactly: button.tag),
        let target = menuTarget(scene, id)
      else { return nil }
      return scene.children(target).first { child in
        let state: ExactSceneAuthored? = scene.row(child, .authored)
        return scene.role(child) == .menuitemradio
          && (state?.state ?? 0) & (SceneState.displayNone | SceneState.checked) == SceneState.checked
      }.map { scene.name($0) }
    }
  }
  let deferred = UIDeferredMenuElement.uncached { [weak host, weak button] complete in
    complete(buttonMenuElements(host, button))
  }
  button.menu = UIMenu(children: [deferred])
  button.showsMenuAsPrimaryAction = true
}

// Resolve the current node on opening because the view can be recycled.
@MainActor
func buttonMenuElements(_ host: SessionView?, _ button: SceneButton?) -> [UIMenuElement] {
  guard let host, let button, let id = UInt32(exactly: button.tag), host.views[id] === button,
    let snapshot = host.snapshot, let opener = snapshot.node(id),
    let target = menuTarget(snapshot, id), let menu = snapshot.node(target)
  else { return [] }
  let opening = snapshot.header
  return menuElements(host, snapshot, menu, allowsGroup: false, trigger: id) { [weak host, weak button] live in
    guard let host, let button, button.isEnabled, host.views[id] === button,
      live.header.session == opening.session, live.header.generation == opening.generation
    else { return false }
    return live.acceptsTarget(id, generation: opener.generation) && menuTarget(live, id) == target
  }
}

typealias MenuSelection =
  @MainActor (SessionView, @escaping @MainActor (SessionView) -> Void) -> Void

@MainActor
func menuElements(
  _ host: SessionView, _ snapshot: Snapshot, _ menu: ExactSceneNode,
  allowsGroup: Bool = true, pop: MenuSelection? = nil,
  trigger: UInt32? = nil, barImage: UIImage? = nil,
  valid: @escaping @MainActor (Snapshot) -> Bool
) -> [UIMenuElement] {
  snapshot.children(menu.node).compactMap { child -> UIMenuElement? in
    guard let row = snapshot.node(child),
      let part: ExactSceneDialogPart = snapshot.row(child, .dialogpart),
      part.owner == menu.node, part.part == 4
    else { return nil }
    func menuState(_ scene: Snapshot) -> UInt32 {
      let role: ExactSceneAuthored? = scene.row(child, .authored)
      return (role?.state ?? 0) & (SceneState.displayNone | SceneState.checked)
    }
    let state = menuState(snapshot)
    if state & SceneState.displayNone != 0 { return nil }
    let enabled =
      row.flags & SceneFlag.disabled == 0 && (row.flags | menu.flags) & SceneFlag.authoredInert == 0
      && (pop != nil || snapshot.acceptsTarget(child, generation: row.generation))
    let title = snapshot.name(child)
    // A text-only choice can reuse matching trigger artwork. Snapshot the
    // current face on opening so badges and clipping follow the live view.
    let lines = title.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false)
    let label = String(lines[0])
    func triggerImage() -> UIImage? {
      guard let trigger, !label.isEmpty, snapshot.children(child).count == 1 else { return nil }
      if let barImage {
        return snapshot.children(trigger).contains { snapshot.name($0) == label } ? barImage : nil
      }
      guard let parent = UInt32(exactly: snapshot.parent(trigger)),
        let art = snapshot.children(parent).first(where: {
          snapshot.role($0) == .group && snapshot.name($0) == label
        }), let view = host.views[art], let button = host.views[trigger],
        !view.bounds.isEmpty, view.convert(view.bounds, to: button).intersects(button.bounds)
      else { return nil }
      return UIGraphicsImageRenderer(bounds: view.bounds).image {
        view.layer.render(in: $0.cgContext)
      }.withRenderingMode(.alwaysOriginal)
    }
    let image = menuSymbol(host, snapshot, child) ?? triggerImage()
    @MainActor func current(_ live: Snapshot) -> Bool {
      guard let owner: ExactSceneDialogPart = live.row(child, .dialogpart),
        owner.owner == menu.node, owner.part == 4, owner.style == part.style,
        live.node(menu.node)?.generation == menu.generation,
        live.parent(child) == Int64(menu.node),
        live.acceptsTarget(child, generation: row.generation),
        let node = live.node(child), node.flags & SceneFlag.disabled == 0
      else { return false }
      return menuState(live) == state && live.name(child) == title
    }
    if let binding: ExactSceneInvocation = snapshot.row(child, .invocation) {
      guard allowsGroup, binding.command == 6, let inner = snapshot.node(binding.target)
      else { return nil }
      // A link nests its group. A bar can own sibling popovers in the same visit.
      let owner = snapshot.parent(menu.node)
      let groupOwner = snapshot.parent(inner.node)
      guard groupOwner == Int64(menu.node) || (owner >= 0 && groupOwner == owner)
      else { return nil }
      let items =
        enabled
        ? menuElements(host, snapshot, inner, allowsGroup: false, pop: pop) { live in
          valid(live) && current(live) && live.parent(menu.node) == owner
            && live.parent(inner.node) == groupOwner && menuTarget(live, child) == inner.node
        } : []
      return UIMenu(title: title, image: image, children: items)
    }
    var attributes: UIMenuElement.Attributes = enabled ? [] : .disabled
    if part.style == 2 { attributes.insert(.destructive) }
    let checked = state & SceneState.checked != 0
    @MainActor func deliver(_ host: SessionView) {
      guard let live = host.snapshot, valid(live), current(live),
        live.row(child, .invocation) as ExactSceneInvocation? == nil,
        let target = live.nativeTarget(child)
      else { return }
      host.nativeInput(target, .activate)
    }
    let action = UIAction(
      title: label, image: image, attributes: attributes, state: checked ? .on : .off
    ) {
      [weak host] _ in
      guard enabled, let host else { return }
      if let pop { return pop(host, deliver) }
      deliver(host)
    }
    action.accessibilityIdentifier = host.testIdentifier(child)
    if lines.count == 2 { action.subtitle = String(lines[1]) }
    return action
  }
}
