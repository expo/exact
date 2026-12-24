import UIKit

func menuTarget(_ scene: Snapshot?, _ id: UInt32) -> UInt32? {
  // Ordinary panels use the same toggle command.
  guard let scene, let binding: ExactSceneInvocation = scene.row(id, .invocation),
    binding.command == 6, scene.role(binding.target) == .menu
  else { return nil }
  return binding.target
}

// A bare button (`appearance="none"`) mounts as a SceneControl (UIControl), not a UIButton.
// UIKit's native UIMenu pull-down with Liquid Glass morphing lives on UIButton.showsMenuAsPrimaryAction,
// so attach a transparent full-bounds UIButton overlay inside the control (or its glass contentView).
@MainActor
final class ControlMenuButton: UIButton {
  fileprivate var menuSignature: ButtonMenuSignature?
}

private struct ButtonMenuItemSignature: Equatable {
  let id: UInt32
  let generation: UInt32
  let style: UInt32
  let state: UInt32
  let enabled: Bool
  let title: String
  let subtitle: String?
  let name: String
  let symbol: String
}

private struct ButtonMenuSignature: Equatable {
  let session: UInt64
  let generation: UInt64
  let opener: UInt32
  let openerGeneration: UInt32
  let target: UInt32
  let targetGeneration: UInt32
  let scheme: UIUserInterfaceStyle
  let displayScale: CGFloat
  let legibilityWeight: UILegibilityWeight
  let contrast: UIAccessibilityContrast
  let contentSize: UIContentSizeCategory
  let items: [ButtonMenuItemSignature]
}

@MainActor
private final class ButtonMenuEntry {
  weak var owner: UIControl?
  weak var button: UIButton?
  weak var mount: UIView?
  var target: UInt32
  var sig: ButtonMenuSignature?

  init(owner: UIControl, button: UIButton, mount: UIView?, target: UInt32, sig: ButtonMenuSignature?) {
    self.owner = owner
    self.button = button
    self.mount = mount
    self.target = target
    self.sig = sig
  }
}

@MainActor
private final class ButtonMenuState {
  // Track every bound button menu so revision/trait updates can refresh eager UIMenus when rows or traits change.
  var bound: [UInt32: ButtonMenuEntry] = [:]
  var symbolCache: [String: UIImage] = [:]
  var symbolScheme: UIUserInterfaceStyle = .unspecified
  var symbolScale: CGFloat = 0
  var symbolLegibility: UILegibilityWeight = .unspecified
  var symbolContrast: UIAccessibilityContrast = .unspecified
  var symbolContentSize: UIContentSizeCategory = .unspecified
}

private let buttonMenuStateToken = NSObject()
private let buttonMenuStateKey = UnsafeRawPointer(
  Unmanaged.passUnretained(buttonMenuStateToken).toOpaque())
private let controlMenuOverlayToken = NSObject()
private let controlMenuOverlayKey = UnsafeRawPointer(
  Unmanaged.passUnretained(controlMenuOverlayToken).toOpaque())

@MainActor
private func controlMenuOverlay(for control: UIControl) -> ControlMenuButton? {
  objc_getAssociatedObject(control, controlMenuOverlayKey) as? ControlMenuButton
}

@MainActor
private func setControlMenuOverlay(_ overlay: ControlMenuButton?, for control: UIControl) {
  objc_setAssociatedObject(
    control, controlMenuOverlayKey, overlay, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor
private func buttonMenuState(_ host: SessionView) -> ButtonMenuState {
  if let existing = objc_getAssociatedObject(host, buttonMenuStateKey) as? ButtonMenuState {
    return existing
  }
  let created = ButtonMenuState()
  objc_setAssociatedObject(host, buttonMenuStateKey, created, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  return created
}

@MainActor
private func cachedMenuSymbol(_ host: SessionView, _ snapshot: Snapshot, _ child: UInt32, render: Bool) -> (String, UIImage?) {
  let state = buttonMenuState(host)
  let traits = host.traitCollection
  let scheme = traits.userInterfaceStyle
  let scale = traits.displayScale
  let legibility = traits.legibilityWeight
  let contrast = traits.accessibilityContrast
  let contentSize = traits.preferredContentSizeCategory
  if state.symbolScheme != scheme || state.symbolScale != scale
    || state.symbolLegibility != legibility || state.symbolContrast != contrast
    || state.symbolContentSize != contentSize
  {
    state.symbolCache.removeAll(keepingCapacity: true)
    state.symbolScheme = scheme
    state.symbolScale = scale
    state.symbolLegibility = legibility
    state.symbolContrast = contrast
    state.symbolContentSize = contentSize
  }
  let probe = menuSymbol(host, snapshot, child, render: false)
  guard let symKey = probe.key else { return ("", nil) }
  let cacheKey = String(describing: symKey)
  if !render { return (cacheKey, nil) }
  if let cached = state.symbolCache[cacheKey] {
    return (cacheKey, cached)
  }
  let image = menuSymbol(host, snapshot, child, render: true).image
  if let image {
    if state.symbolCache.count > 256 { state.symbolCache.removeAll(keepingCapacity: true) }
    state.symbolCache[cacheKey] = image
  }
  return (image != nil ? cacheKey : "", image)
}

@MainActor
private func buttonMenuSignature(
  _ host: SessionView, _ snapshot: Snapshot, _ opener: ExactSceneNode, _ target: UInt32,
  _ menu: ExactSceneNode
) -> ButtonMenuSignature {
  let traits = host.traitCollection
  let items = snapshot.children(menu.node).compactMap { child -> ButtonMenuItemSignature? in
    let role: ExactSceneAuthored? = snapshot.row(child, .authored)
    let state = (role?.state ?? 0) & (SceneState.displayNone | SceneState.checked)
    if state & SceneState.displayNone != 0 { return nil }
    if snapshot.role(child) == .separator {
      return ButtonMenuItemSignature(
        id: child, generation: snapshot.node(child)?.generation ?? 0, style: 0, state: 0,
        enabled: false, title: "", subtitle: nil, name: "", symbol: "-")
    }
    guard let row = snapshot.node(child),
      let part: ExactSceneDialogPart = snapshot.row(child, .dialogpart),
      part.owner == menu.node, part.part == 4,
      snapshot.row(child, .invocation) as ExactSceneInvocation? == nil
    else { return nil }
    let enabled =
      row.flags & SceneFlag.disabled == 0 && (row.flags | menu.flags) & SceneFlag.authoredInert == 0
      && snapshot.acceptsTarget(child, generation: row.generation)
    let (title, subtitle, name) = menuItemLabels(snapshot, child)
    let (symKey, _) = cachedMenuSymbol(host, snapshot, child, render: false)
    return ButtonMenuItemSignature(
      id: child, generation: row.generation, style: part.style, state: state,
      enabled: enabled, title: title, subtitle: subtitle, name: name, symbol: symKey)
  }
  return ButtonMenuSignature(
    session: UInt64(snapshot.header.session), generation: UInt64(snapshot.header.generation),
    opener: opener.node, openerGeneration: opener.generation,
    target: target, targetGeneration: menu.generation,
    scheme: traits.userInterfaceStyle, displayScale: traits.displayScale,
    legibilityWeight: traits.legibilityWeight, contrast: traits.accessibilityContrast,
    contentSize: traits.preferredContentSizeCategory, items: items)
}

@MainActor
private func detachControlMenu(_ state: ButtonMenuState, _ control: UIControl) {
  if let existing = controlMenuOverlay(for: control) {
    setControlMenuOverlay(nil, for: control)
    existing.showsMenuAsPrimaryAction = false
    existing.menu = nil
    existing.menuSignature = nil
    existing.removeFromSuperview()
  }
  if let id = UInt32(exactly: control.tag), state.bound[id]?.owner === control {
    state.bound.removeValue(forKey: id)
  }
}

@MainActor
func bindButtonMenu(
  _ host: SessionView, _ view: UIView, _ node: ExactSceneNode?, mountTarget: UIView? = nil
) {
  let state = buttonMenuState(host)
  if let button = view as? SceneButton {
    guard let node, let snapshot = host.snapshot, let target = menuTarget(snapshot, node.node),
      let menu = snapshot.node(target)
    else {
      if button.showsMenuAsPrimaryAction {
        button.showsMenuAsPrimaryAction = false
        button.menu = nil
      }
      if let id = UInt32(exactly: button.tag), state.bound[id]?.owner === button {
        state.bound.removeValue(forKey: id)
      }
      return
    }
    let sig = buttonMenuSignature(host, snapshot, node, target, menu)
    if button.showsMenuAsPrimaryAction, state.bound[node.node]?.sig == sig { return }
    let elements = buttonMenuElements(host, button)
    button.menu = UIMenu(children: elements)
    button.showsMenuAsPrimaryAction = true
    state.bound[node.node] = ButtonMenuEntry(
      owner: button, button: button, mount: nil, target: target, sig: sig)
    return
  }
  guard let control = view as? UIControl else { return }
  guard let node, let snapshot = host.snapshot, let target = menuTarget(snapshot, node.node),
    let menu = snapshot.node(target)
  else {
    detachControlMenu(state, control)
    return
  }
  let mount = mountTarget ?? control
  let overlay: ControlMenuButton
  if let existing = controlMenuOverlay(for: control) {
    overlay = existing
  } else {
    overlay = ControlMenuButton(type: .custom)
    overlay.backgroundColor = .clear
    overlay.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    overlay.isAccessibilityElement = false
    setControlMenuOverlay(overlay, for: control)
  }
  let sig = buttonMenuSignature(host, snapshot, node, target, menu)
  if overlay.menuSignature != sig || !overlay.showsMenuAsPrimaryAction {
    overlay.menuSignature = sig
    overlay.menu = UIMenu(children: buttonMenuElements(host, control))
    overlay.showsMenuAsPrimaryAction = true
  }
  if overlay.isEnabled != control.isEnabled { overlay.isEnabled = control.isEnabled }
  if overlay.superview !== mount {
    overlay.removeFromSuperview()
    overlay.frame = mount.bounds
    mount.addSubview(overlay)
  } else {
    if overlay.frame != mount.bounds { overlay.frame = mount.bounds }
    if mount.subviews.last !== overlay { mount.bringSubviewToFront(overlay) }
  }
  state.bound[node.node] = ButtonMenuEntry(
    owner: control, button: overlay, mount: mount, target: target, sig: sig)
}

@MainActor
func refreshButtonMenus(_ host: SessionView) {
  guard let state = objc_getAssociatedObject(host, buttonMenuStateKey) as? ButtonMenuState,
    !state.bound.isEmpty, let snapshot = host.snapshot
  else { return }
  var stale: [UInt32] = []
  for (id, entry) in state.bound {
    guard let owner = entry.owner, let button = entry.button, host.views[id] === owner else {
      stale.append(id)
      if let owner = entry.owner, owner.tag == Int(id) {
        if let sceneBtn = owner as? SceneButton {
          sceneBtn.showsMenuAsPrimaryAction = false
          sceneBtn.menu = nil
        } else {
          detachControlMenu(state, owner)
        }
      }
      continue
    }
    guard let opener = snapshot.node(id), let target = menuTarget(snapshot, id),
      let menu = snapshot.node(target)
    else {
      stale.append(id)
      if let sceneBtn = owner as? SceneButton {
        sceneBtn.showsMenuAsPrimaryAction = false
        sceneBtn.menu = nil
      } else {
        detachControlMenu(state, owner)
      }
      continue
    }
    if button !== owner {
      if button.isEnabled != owner.isEnabled { button.isEnabled = owner.isEnabled }
      if let mount = button.superview, mount === entry.mount || mount === owner {
        entry.mount = mount
        if button.frame != mount.bounds { button.frame = mount.bounds }
        if mount.subviews.last !== button { mount.bringSubviewToFront(button) }
      }
    }
    let sig = buttonMenuSignature(host, snapshot, opener, target, menu)
    if sig == entry.sig { continue }
    button.menu = UIMenu(children: buttonMenuElements(host, owner))
    (button as? ControlMenuButton)?.menuSignature = sig
    entry.target = target
    entry.sig = sig
  }
  for id in stale { state.bound.removeValue(forKey: id) }
}

// Build UIMenu elements from the current snapshot for a button's menu target.
@MainActor
func buttonMenuElements(_ host: SessionView?, _ button: UIControl?) -> [UIMenuElement] {
  guard let host, let button, let id = UInt32(exactly: button.tag), host.views[id] === button,
    let snapshot = host.snapshot, let opener = snapshot.node(id),
    let target = menuTarget(snapshot, id), let menu = snapshot.node(target)
  else { return [] }
  let opening = snapshot.header
  return menuElements(host, snapshot, menu, allowsGroup: false) { [weak host, weak button] live in
    guard let host, let button, button.isEnabled, host.views[id] === button,
      live.header.session == opening.session, live.header.generation == opening.generation
    else { return false }
    return live.acceptsTarget(id, generation: opener.generation) && menuTarget(live, id) == target
  }
}

@MainActor
private func menuItemLabels(_ snapshot: Snapshot, _ child: UInt32) -> (String, String?, String) {
  let explicit: ExactSceneLabel? = snapshot.row(child, .label)
  let name =
    explicit == nil ? "" : snapshot.name(child).trimmingCharacters(in: .whitespacesAndNewlines)
  var first: String?
  for id in snapshot.children(child) {
    guard let node = snapshot.node(id), node.kind == SceneKind.text.rawValue,
      ((snapshot.row(id, .authored) as ExactSceneAuthored?)?.state ?? 0) & SceneState.displayNone
        == 0
    else { continue }
    let value = snapshot.text(id).trimmingCharacters(in: .whitespacesAndNewlines)
    if value.isEmpty { continue }
    if let first { return (first, value, name) }
    first = value
  }
  return (first ?? name, nil, name)
}

typealias MenuSelection =
  @MainActor (SessionView, @escaping @MainActor (SessionView) -> Void) -> Void

@MainActor
func menuElements(
  _ host: SessionView, _ snapshot: Snapshot, _ menu: ExactSceneNode,
  allowsGroup: Bool = true, pop: MenuSelection? = nil,
  valid: @escaping @MainActor (Snapshot) -> Bool
) -> [UIMenuElement] {
  var sections: [[UIMenuElement]] = [[]]
  for child in snapshot.children(menu.node) {
    func menuState(_ scene: Snapshot) -> UInt32 {
      let role: ExactSceneAuthored? = scene.row(child, .authored)
      return (role?.state ?? 0) & (SceneState.displayNone | SceneState.checked)
    }
    let state = menuState(snapshot)
    if state & SceneState.displayNone != 0 { continue }
    if snapshot.role(child) == .separator {
      if !sections[sections.count - 1].isEmpty { sections.append([]) }
      continue
    }
    guard let row = snapshot.node(child),
      let part: ExactSceneDialogPart = snapshot.row(child, .dialogpart),
      part.owner == menu.node, part.part == 4
    else { continue }
    let enabled =
      row.flags & SceneFlag.disabled == 0 && (row.flags | menu.flags) & SceneFlag.authoredInert == 0
      && (pop != nil || snapshot.acceptsTarget(child, generation: row.generation))
    let (title, subtitle, name) = menuItemLabels(snapshot, child)
    let (symbol, _) = menuSymbol(host, snapshot, child, render: false)
    let (_, image) = cachedMenuSymbol(host, snapshot, child, render: true)
    let current: @MainActor (Snapshot) -> Bool = { [weak host] live in
      guard let host, let owner: ExactSceneDialogPart = live.row(child, .dialogpart),
        owner.owner == menu.node, owner.part == 4, owner.style == part.style,
        live.node(menu.node)?.generation == menu.generation,
        live.parent(child) == Int64(menu.node),
        live.acceptsTarget(child, generation: row.generation),
        let node = live.node(child), node.flags & SceneFlag.disabled == 0
      else { return false }
      return menuState(live) == state
        && menuItemLabels(live, child) == (title, subtitle, name)
        && menuSymbol(host, live, child, render: false).key == symbol
    }
    if let binding: ExactSceneInvocation = snapshot.row(child, .invocation) {
      guard allowsGroup, binding.command == 6, let inner = snapshot.node(binding.target)
      else { continue }
      // A link nests its group. A bar can own sibling popovers in the same visit.
      let owner = snapshot.parent(menu.node)
      let groupOwner = snapshot.parent(inner.node)
      guard groupOwner == Int64(menu.node) || (owner >= 0 && groupOwner == owner)
      else { continue }
      let items =
        enabled
        ? menuElements(host, snapshot, inner, allowsGroup: false, pop: pop) { live in
          valid(live) && current(live) && live.parent(menu.node) == owner
            && live.parent(inner.node) == groupOwner && menuTarget(live, child) == inner.node
        } : []
      sections[sections.count - 1].append(
        UIMenu(title: name.isEmpty ? title : name, image: image, children: items))
      continue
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
      title: title, subtitle: subtitle, image: image, attributes: attributes,
      state: checked ? .on : .off
    ) {
      [weak host] _ in
      guard enabled, let host else { return }
      if let pop { return pop(host, deliver) }
      deliver(host)
    }
    if !name.isEmpty { action.accessibilityLabel = name }
    sections[sections.count - 1].append(action)
  }
  let nonEmpty = sections.filter { !$0.isEmpty }
  if nonEmpty.count <= 1 { return nonEmpty.first ?? [] }
  return nonEmpty.map { UIMenu(title: "", options: .displayInline, children: $0) }
}
