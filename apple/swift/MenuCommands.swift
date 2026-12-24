import UIKit

// The length counts UTF-8 bytes. A custom title can contain spaces and placement words.
private struct MenuPlacement: Equatable {
  static let go = UIMenu.Identifier("exact.menu.Go")
  private static let standard: [Substring: UIMenu.Identifier] = [
    "about": .application, "app": .application, "file": .file, "edit": .edit, "view": .view,
    "go": go, "window": .window, "help": .help,
  ]
  let menu: UIMenu.Identifier
  let title: String
  let separator: Bool

  init?(_ scene: Snapshot, _ id: UInt32) {
    guard let _: ExactSceneMenuCommand = scene.row(id, .menucommand) else { return nil }
    let bytes = stringBytes {
      exact_snapshot_side_text(scene.raw, SceneTable.menucommand.rawValue, UInt64(id), $0)
    }.utf8
    guard let colon = bytes.firstIndex(of: 58),
      let count = Int(String(decoding: bytes[..<colon], as: UTF8.self)), count > 0
    else { return nil }
    var placement = String(
      decoding: bytes[bytes.index(after: colon)...].prefix(count), as: UTF8.self)
    if let start = placement.range(of: "menu("), let end = placement.firstIndex(of: ")") {
      title = String(placement[start.upperBound..<end])
      menu = UIMenu.Identifier("exact.menu.\(title)")
      placement.removeSubrange(start.lowerBound...end)
    } else {
      let words = placement.split(whereSeparator: \.isWhitespace)
      guard let name = words.first(where: { Self.standard[$0] != nil }) else { return nil }
      title = name.capitalized
      menu = Self.standard[name]!
    }
    separator = placement.split(whereSeparator: \.isWhitespace).contains("separator")
  }
}

// Retain only the structure UIKit built. Labels, state and press targets stay live.
@MainActor private final class MenuBindings {
  static let key = unsafeBitCast(MenuBindings.self, to: UnsafeRawPointer.self)
  weak var screen: ScreenController?
  var placements = [UInt32: MenuPlacement]()
  var shared = [String: (command: UIKeyCommand, owner: UInt32?)]()

  @available(iOS 26, *)
  static func observe(_ host: SessionView, _ screen: ScreenController) -> MenuBindings {
    if let current = objc_getAssociatedObject(host, key) as? MenuBindings { return current }
    let bindings = MenuBindings()
    bindings.screen = screen
    objc_setAssociatedObject(host, key, bindings, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    let center = NotificationCenter.default
    center.addObserver(
      bindings, selector: #selector(activated), name: UIScene.didActivateNotification,
      object: shortcutWindow(host)?.windowScene)
    center.addObserver(
      bindings, selector: #selector(activated), name: UIWindow.didBecomeKeyNotification,
      object: shortcutWindow(host))
    screen.registerForTraitChanges([UITraitActiveAppearance.self]) {
      (_: ScreenController, _: UITraitCollection) in
      UIMenuSystem.main.setNeedsRebuild()
    }
    return bindings
  }

  @objc private func activated() { UIMenuSystem.main.setNeedsRebuild() }

  func changed(_ scene: Snapshot, _ revision: Revision) -> Bool {
    revision.menu_commands.contains { placements[$0.node] != MenuPlacement(scene, $0.node) }
      || shared.values.contains { screen?.resolve($0.command)?.first != $0.owner }
  }
}

@available(iOS 26, *)
@MainActor private func placeCommands(
  _ screens: [ScreenController], _ builder: UIMenuBuilder, _ keys: [UIKeyCommand]
) -> [UIKeyCommand] {
  // UIKit checks for duplicate chords across the entire menu before validating its rows.
  var active: ScreenController?
  for screen in screens {
    guard let host = screen.soleSession, let window = shortcutWindow(host) else { continue }
    _ = MenuBindings.observe(host, screen)
    guard window.isKeyWindow, !window.isHidden,
      window.windowScene?.activationState == .foregroundActive
    else { continue }
    if active == nil || screen.traitCollection.activeAppearance == .active { active = screen }
  }
  guard let screen = active, let host = screen.soleSession, let scene = host.snapshot else {
    return []
  }
  let bindings = MenuBindings.observe(host, screen)
  bindings.placements.removeAll(keepingCapacity: true)
  bindings.shared.removeAll(keepingCapacity: true)
  var available = Dictionary(
    uniqueKeysWithValues: keys.compactMap { command in
      ((command.propertyList as? [Any])?.first as? String).map { ($0, command) }
    })
  var menus = [MenuPlacement]()
  var rows = [UIMenu.Identifier: [[UICommand]]]()
  let action = #selector(ScreenController.activateShortcut)
  for id in scene.all {
    guard let place = MenuPlacement(scene, id), let node = scene.node(id) else { continue }
    bindings.placements[id] = place
    let key = Shortcut.read(scene, id).first { key in
      guard let binding = available[key.id] else { return false }
      let buttons = (binding.propertyList as? [Any])?.last as? ScreenController.WindowButtons
      guard (buttons?[screen.windowID]?.count ?? 0) > 1 else { return true }
      if bindings.shared[key.id] == nil {
        bindings.shared[key.id] = (binding, screen.resolve(binding)?.first)
      }
      return (bindings.shared[key.id]?.owner ?? id) == id
    }
    let targets = [screen.windowID: [id, node.generation]]
    let command: UICommand
    if let key {
      available[key.id] = nil
      command = UIKeyCommand(
        title: scene.name(id), action: action, input: key.input,
        modifierFlags: key.flags, propertyList: targets)
    } else {
      command = UICommand(title: scene.name(id), action: action, propertyList: targets)
    }
    let menu = place.menu
    if rows[menu] == nil { menus.append(place) }
    if rows[menu] == nil || place.separator { rows[menu, default: []].append([]) }
    let section = rows[menu]!.count - 1
    rows[menu]![section].append(command)
  }
  for place in menus {
    let groups = rows[place.menu]!.map { UIMenu(options: .displayInline, children: $0) }
    if place.menu == .application {
      builder.insertElements(groups, atStartOfMenu: .application)
    } else if builder.menu(for: place.menu) != nil {
      builder.insertElements(groups, atEndOfMenu: place.menu)
    } else {
      let menu = UIMenu(title: place.title, identifier: place.menu, children: groups)
      if place.menu == MenuPlacement.go {
        builder.insertSibling(menu, afterMenu: .view)
      } else {
        builder.insertSibling(menu, beforeMenu: .window)
      }
    }
  }
  return keys.filter { command in
    guard let id = (command.propertyList as? [Any])?.first as? String else { return false }
    return available[id] != nil
  }
}

@MainActor private func placedTarget(
  _ screen: ScreenController, _ command: UICommand, validating: Bool
) -> [UInt32]? {
  guard let host = screen.soleSession, let scene = host.snapshot,
    let window = shortcutWindow(host), window.isKeyWindow, !window.isHidden,
    window.windowScene?.activationState == .foregroundActive,
    let targets = command.propertyList as? [String: [UInt32]],
    let target = targets[String(host.identity)], target.count == 2,
    let id = target.first, let node = scene.node(id), node.generation == target[1],
    let row: ExactSceneMenuCommand = scene.row(id, .menucommand),
    screen.inShortcutPresentation(scene, id),
    ((node.width > 0 || node.height > 0) && !scene.inert(id))
      || exact_snapshot_native_chrome_control_exposed(scene.raw, id)
  else { return nil }
  for owner in sequence(first: id, next: { UInt32(exactly: scene.parent($0)) }) {
    if let role: ExactSceneAuthored = scene.row(owner, .authored),
      role.state & menuDisplayNone != 0
    {
      return nil
    }
  }
  if let key = command as? UIKeyCommand,
    !Shortcut.read(scene, id).contains(where: {
      $0.input == key.input && $0.flags == key.modifierFlags
    })
  {
    return nil
  }
  let enabled = row.flags & 1 == 0 && scene.acceptsTarget(id, generation: target[1])
  if validating {
    command.title = scene.name(id)
    command.state = row.flags & 2 != 0 ? .on : .off
    command.attributes = enabled ? [] : [.disabled]
  }
  return validating || enabled ? target : nil
}

extension AppDelegate {
  func application(
    _: UIApplication, didDiscardSceneSessions _: Set<UISceneSession>
  ) {
    if usesShortcutMenu { UIMenuSystem.main.setNeedsRebuild() }
  }
}

@MainActor private func updatePlacedCommands(
  _ host: SessionView, _ revision: Revision, _ structureChanged: Bool
) {
  guard usesShortcutMenu, let scene = host.snapshot else { return }
  if structureChanged || !revision.shortcuts.isEmpty
    || revision.removals.contains(where: {
      $0.table == SceneTable.shortcut.rawValue || $0.table == SceneTable.menucommand.rawValue
    })
  {
    UIMenuSystem.main.setNeedsRebuild()
  } else if !revision.menu_commands.isEmpty || !revision.nodes.isEmpty || !revision.roles.isEmpty
    || !revision.texts.isEmpty || !revision.labels.isEmpty || !revision.entries.isEmpty
    || !revision.dialogs.isEmpty || !revision.removals.isEmpty
  {
    if let bindings = objc_getAssociatedObject(host, MenuBindings.key) as? MenuBindings,
      !bindings.changed(scene, revision)
    {
      UIMenuSystem.main.setNeedsRevalidate()
    } else {
      UIMenuSystem.main.setNeedsRebuild()
    }
  }
}
