import UIKit

// The length counts UTF-8 bytes. A custom title can contain spaces and placement words.
private struct MenuPlacement {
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
      guard let name = words.first(where: { $0 != "separator" && $0 != "dock" }) else { return nil }
      title = name.capitalized
      switch name {
      case "about", "app": menu = .application
      case "file": menu = .file
      case "edit": menu = .edit
      case "view": menu = .view
      case "go": menu = UIMenu.Identifier("exact.menu.Go")
      case "window": menu = .window
      case "help": menu = .help
      default: return nil
      }
    }
    separator = placement.split(whereSeparator: \.isWhitespace).contains("separator")
  }
}

@available(iOS 26, *)
@MainActor private func placeCommands(
  _ screens: [ScreenController], _ builder: UIMenuBuilder, _ keys: [UIKeyCommand]
) -> [UIKeyCommand] {
  var menus = [MenuPlacement]()
  var sections = [UIMenu.Identifier: [[UICommand]]]()
  for screen in screens {
    guard let host = screen.soleSession, let scene = host.snapshot else { continue }
    for id in scene.all {
      guard let place = MenuPlacement(scene, id), let node = scene.node(id) else { continue }
      let item = UICommand(
        title: scene.name(id), action: #selector(ScreenController.activateShortcut),
        propertyList: [String(host.identity): [id, node.generation]])
      if sections[place.menu] == nil {
        menus.append(place)
        sections[place.menu] = [[]]
      } else if place.separator {
        sections[place.menu]!.append([])
      }
      let last = sections[place.menu]!.count - 1
      sections[place.menu]![last].append(item)
    }
  }
  for place in menus {
    let groups = sections[place.menu]!.map { UIMenu(options: .displayInline, children: $0) }
    if builder.menu(for: place.menu) != nil {
      builder.insertElements(groups, atEndOfMenu: place.menu)
    } else {
      let menu = UIMenu(
        title: place.title, identifier: place.menu, children: groups)
      builder.insertSibling(menu, beforeMenu: .window)
    }
  }
  return keys
}

@MainActor private func placedTarget(_ screen: ScreenController, _ command: UICommand) -> [UInt32]?
{
  guard let host = screen.soleSession, let scene = host.snapshot,
    let window = host.window, window.isKeyWindow, !window.isHidden,
    let targets = command.propertyList as? [String: [UInt32]],
    let target = targets[String(host.identity)], target.count == 2,
    let id = target.first, let node = scene.node(id), node.generation == target[1],
    MenuPlacement(scene, id) != nil, screen.inShortcutPresentation(scene, id),
    node.width > 0 || node.height > 0
      || exact_snapshot_native_chrome_control_exposed(scene.raw, id),
    scene.acceptsTarget(id, generation: target[1])
  else { return nil }
  command.title = scene.name(id)
  command.attributes = []
  return target
}

extension SessionView {
  fileprivate func updatePlacedCommands(
    _ revision: Revision, _ whole: Bool, _ generations: [UInt32]
  ) {
    guard usesShortcutMenu else { return }
    if whole, let scene = window?.windowScene {
      let center = NotificationCenter.default
      center.removeObserver(self, name: UIScene.didDisconnectNotification, object: scene)
      center.addObserver(
        self, selector: #selector(retireCommands), name: UIScene.didDisconnectNotification,
        object: scene)
    }
    if whole || !generations.isEmpty || !revision.menu_commands.isEmpty
      || !revision.removals.isEmpty
    {
      UIMenuSystem.main.setNeedsRebuild()
    }
  }

  @objc private func retireCommands() { UIMenuSystem.main.setNeedsRebuild() }
}
