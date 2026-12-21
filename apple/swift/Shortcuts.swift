import UIKit

private struct Shortcut: Hashable {
  private static let named = [
    "space": " ", "spacebar": " ", "enter": "\r", "return": "\r", "tab": "\t", "plus": "+",
    "comma": ",", "escape": UIKeyCommand.inputEscape, "esc": UIKeyCommand.inputEscape,
    "arrowup": UIKeyCommand.inputUpArrow, "arrowdown": UIKeyCommand.inputDownArrow,
    "arrowleft": UIKeyCommand.inputLeftArrow, "arrowright": UIKeyCommand.inputRightArrow,
    "home": UIKeyCommand.inputHome, "end": UIKeyCommand.inputEnd,
    "pageup": UIKeyCommand.inputPageUp, "pagedown": UIKeyCommand.inputPageDown,
    "delete": UIKeyCommand.inputDelete, "backspace": "\u{8}",
    "f1": UIKeyCommand.f1, "f2": UIKeyCommand.f2, "f3": UIKeyCommand.f3,
    "f4": UIKeyCommand.f4, "f5": UIKeyCommand.f5, "f6": UIKeyCommand.f6,
    "f7": UIKeyCommand.f7, "f8": UIKeyCommand.f8, "f9": UIKeyCommand.f9,
    "f10": UIKeyCommand.f10, "f11": UIKeyCommand.f11, "f12": UIKeyCommand.f12,
  ]
  let input: String
  var flags: UIKeyModifierFlags = []

  func hash(into hasher: inout Hasher) {
    hasher.combine(flags.rawValue)
    hasher.combine(input)
  }

  init?(_ chord: Substring) {
    var token = chord.lowercased()
    if token == "+" || token.hasSuffix("++") { token = token.dropLast() + "plus" }
    let parts = token.split(separator: "+", omittingEmptySubsequences: false)
    guard let key = parts.last, let value = key.count == 1 ? String(key) : Self.named[String(key)]
    else { return nil }
    input = value
    for part in parts.dropLast() {
      switch part {
      case "meta", "command", "cmd": flags.insert(.command)
      case "control", "ctrl": flags.insert(.control)
      case "shift": flags.insert(.shift)
      case "alt", "option": flags.insert(.alternate)
      default: return nil
      }
    }
  }
}

extension Snapshot {
  fileprivate func shortcuts(_ visit: (Shortcut, UInt32) -> Void) {
    for id in all {
      let text = stringBytes {
        exact_snapshot_side_text(raw, SceneTable.shortcut.rawValue, UInt64(id), $0)
      }
      guard !text.isEmpty else { continue }
      for token in text.split(whereSeparator: \.isWhitespace) {
        if let key = Shortcut(token) { visit(key, id) }
      }
    }
  }

  // UIKit can move bar items into More without changing the scene or its press targets.
  fileprivate func shortcutTarget(_ id: UInt32) -> UInt32? {
    guard let node = node(id), node.flags & SceneFlag.pressable != 0,
      node.width > 0 || node.height > 0 || shortcutBarItem(self, id),
      acceptsTarget(id, generation: node.generation)
    else { return nil }
    return node.generation
  }
}

@MainActor func refreshShortcutMenu(_: SessionView, _ revision: Revision, _ replaced: Bool) {
  guard #available(iOS 26, *),
    replaced || revision.tableMask & (1 << SceneTable.shortcut.rawValue) != 0,
    UIDevice.current.userInterfaceIdiom == .pad
  else { return }
  UIMenuSystem.main.setNeedsRebuild()
}

private typealias WindowButtons = [String: [[UInt32]]]

extension AppDelegate {
  override func buildMenu(with builder: UIMenuBuilder) {
    super.buildMenu(with: builder)
    guard #available(iOS 26, *), builder.system === UIMenuSystem.main,
      UIDevice.current.userInterfaceIdiom == .pad
    else { return }
    // The menu belongs to the app. Each window validates its own candidates when it opens.
    var keys = [Shortcut]()
    var buttons = [Shortcut: WindowButtons]()
    for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
      let window = scene.session.persistentIdentifier
      for case let screen as ScreenController in scene.windows.compactMap(\.rootViewController) {
        guard let snapshot = screen.soleSession?.snapshot else { continue }
        snapshot.shortcuts { key, id in
          guard let node = snapshot.node(id) else { return }
          if buttons[key] == nil { keys.append(key) }
          buttons[key, default: [:]][window, default: []].append([id, node.generation])
        }
      }
    }
    guard !keys.isEmpty else { return }
    let entries = keys.map { key in
      UIKeyCommand(
        title: "", action: #selector(ScreenController.menuShortcut),
        input: key.input, modifierFlags: key.flags,
        propertyList: [key.input, key.flags.rawValue, buttons[key]!] as [Any])
    }
    builder.insertChild(
      UIMenu(options: .displayInline, children: entries), atStartOfMenu: .application)
  }
}

extension ScreenController {
  override var keyCommands: [UIKeyCommand]? {
    // A responder binding masks the same chord in the iPad menu bar.
    if #available(iOS 26, *), UIDevice.current.userInterfaceIdiom == .pad,
      viewIfLoaded?.window != nil
    {
      return super.keyCommands
    }
    return (super.keyCommands ?? []) + buttonCommands
  }

  private var buttonCommands: [UIKeyCommand] {
    var commands = [UIKeyCommand]()
    guard let scene = soleSession?.snapshot else { return commands }
    var seen = Set<Shortcut>()
    scene.shortcuts { key, id in
      guard let generation = scene.shortcutTarget(id), seen.insert(key).inserted else { return }
      commands.append(
        UIKeyCommand(
          title: scene.name(id), action: #selector(activateShortcut),
          input: key.input, modifierFlags: key.flags, propertyList: [id, generation]))
    }
    return commands
  }

  private func menuTarget(_ command: UICommand) -> [UInt32]? {
    guard let scene = soleSession?.snapshot,
      let window = viewIfLoaded?.window?.windowScene?.session.persistentIdentifier,
      let buttons = (command.propertyList as? [Any])?.last as? WindowButtons,
      let targets = buttons[window]
    else { return nil }
    return targets.first { $0.count == 2 && scene.shortcutTarget($0[0]) == $0[1] }
  }

  override func validate(_ command: UICommand) {
    guard command.action == #selector(menuShortcut) else { return super.validate(command) }
    if let id = menuTarget(command)?.first, let scene = soleSession?.snapshot {
      command.title = scene.name(id)
    } else {
      command.attributes = [.disabled, .hidden]
    }
  }

  @objc fileprivate func menuShortcut(_ command: UIKeyCommand) {
    guard let target = menuTarget(command) else { return }
    pressShortcut(command, target)
  }

  @objc private func activateShortcut(_ command: UIKeyCommand) {
    guard let target = command.propertyList as? [UInt32], target.count == 2 else { return }
    pressShortcut(command, target)
  }

  private func pressShortcut(_ command: UIKeyCommand, _ target: [UInt32]) {
    func current() -> Bool {
      buttonCommands.contains {
        $0.input == command.input && $0.modifierFlags == command.modifierFlags
          && $0.propertyList as? [UInt32] == target
      }
    }
    guard let host = soleSession, current() else { return }
    if let editor = shortcutEditor(host), editor.markedTextRange != nil {
      editor.unmarkText()
      guard host === soleSession, current() else { return }
    }
    guard let scene = host.snapshot else { return }
    host.dispatchPress(target[0], generation: target[1], snapshot: scene)
  }
}
