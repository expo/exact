import UIKit

// The length counts UTF-8 bytes. A custom title can contain spaces and placement words.
private struct MenuPlacement {
  private static let standard: [Substring: UIMenu.Identifier] = [
    "about": .application, "app": .application, "file": .file, "edit": .edit, "view": .view,
    "go": UIMenu.Identifier("exact.menu.Go"), "window": .window, "help": .help,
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

private struct MenuSlot: Hashable {
  let index: Int
  let separator: Bool
  let chord: String?
}

@available(iOS 26, *)
@MainActor private func placeCommands(
  _ screens: [ScreenController], _ builder: UIMenuBuilder, _ keys: [UIKeyCommand]
) -> [UIKeyCommand] {
  struct Item {
    let title: String
    let key: Shortcut?
    var targets = [String: [UInt32]]()
  }
  let available = Dictionary(
    uniqueKeysWithValues: keys.compactMap { command in
      ((command.propertyList as? [Any])?.first as? String).map { ($0, command) }
    })
  var menus = [MenuPlacement]()
  var rows = [UIMenu.Identifier: [MenuSlot: Item]]()
  var claimed = [String: Set<String>]()
  for screen in screens {
    guard let host = screen.soleSession, let scene = host.snapshot else { continue }
    var positions = [UIMenu.Identifier: Int]()
    for id in scene.all {
      guard let place = MenuPlacement(scene, id), let node = scene.node(id) else { continue }
      let key = Shortcut.read(scene, id).first { key in
        guard let binding = available[key.id], claimed[key.id]?.contains(screen.windowID) != true
        else { return false }
        return (screen.resolve(binding)?.first ?? id) == id
      }
      if let key { claimed[key.id, default: []].insert(screen.windowID) }
      // UIKit builds one menu for all windows. Share a slot only when its structure agrees.
      let menu = place.menu
      if rows[menu] == nil { menus.append(place) }
      let slot = MenuSlot(
        index: positions[menu, default: 0], separator: place.separator, chord: key?.id)
      positions[menu, default: 0] += 1
      rows[menu, default: [:]][slot, default: Item(title: scene.name(id), key: key)]
        .targets[String(host.identity)] = [id, node.generation]
    }
  }
  for place in menus {
    var groups = [UIMenu]()
    var section = [UICommand]()
    let action = #selector(ScreenController.activateShortcut)
    for (slot, item) in rows[place.menu]!.sorted(by: { $0.key.index < $1.key.index }) {
      if slot.separator && !section.isEmpty {
        groups.append(UIMenu(options: .displayInline, children: section))
        section = []
      }
      if let key = item.key {
        section.append(
          UIKeyCommand(
            title: item.title, action: action, input: key.input,
            modifierFlags: key.flags, propertyList: item.targets))
      } else {
        section.append(UICommand(title: item.title, action: action, propertyList: item.targets))
      }
    }
    groups.append(UIMenu(options: .displayInline, children: section))
    if builder.menu(for: place.menu) != nil {
      builder.insertElements(groups, atEndOfMenu: place.menu)
    } else {
      builder.insertSibling(
        UIMenu(title: place.title, identifier: place.menu, children: groups), beforeMenu: .window)
    }
  }
  // Leave the application shortcut available in windows without that placement.
  return keys.compactMap { command in
    guard let info = command.propertyList as? [Any], let key = info.first as? String,
      let owners = claimed[key], var buttons = info.last as? ScreenController.WindowButtons
    else { return command }
    for window in owners { buttons[window] = nil }
    guard !buttons.isEmpty, let input = command.input else { return nil }
    return UIKeyCommand(
      title: "", action: #selector(ScreenController.activateShortcut), input: input,
      modifierFlags: command.modifierFlags,
      propertyList: [key, buttons] as [Any])
  }
}

@MainActor private func placedTarget(
  _ screen: ScreenController, _ command: UICommand, validating: Bool
) -> [UInt32]? {
  guard let host = screen.soleSession, let scene = host.snapshot,
    let window = host.window, window.isKeyWindow, !window.isHidden,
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
  _ revision: Revision, _ whole: Bool, _ generations: [UInt32]
) {
  guard usesShortcutMenu else { return }
  // The revision starts its child list with the roots. A second entry can change menu order.
  if whole || revision.children.count > 1 || !generations.isEmpty || !revision.shortcuts.isEmpty
    || revision.removals.contains(where: {
      $0.table == SceneTable.shortcut.rawValue || $0.table == SceneTable.menucommand.rawValue
    })
  {
    UIMenuSystem.main.setNeedsRebuild()
  } else if !revision.menu_commands.isEmpty || !revision.nodes.isEmpty || !revision.roles.isEmpty
    || !revision.texts.isEmpty || !revision.labels.isEmpty || !revision.entries.isEmpty
    || !revision.dialogs.isEmpty || !revision.removals.isEmpty
  {
    UIMenuSystem.main.setNeedsRevalidate()
  }
}
