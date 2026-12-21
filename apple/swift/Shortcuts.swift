import UIKit

private struct Shortcut {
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

  var id: String { "\(flags.rawValue):\(input)" }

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

@MainActor private var usesShortcutMenu: Bool {
  if #available(iOS 26, *) { return UIDevice.current.userInterfaceIdiom == .pad }
  return false
}

@MainActor func refreshShortcutMenu(_: SessionView, _ revision: Revision, _ replaced: Bool) {
  if replaced || revision.tableMask & (1 << SceneTable.shortcut.rawValue) != 0, usesShortcutMenu {
    UIMenuSystem.main.setNeedsRebuild()
  }
}

extension AppDelegate {
  override func buildMenu(with builder: UIMenuBuilder) {
    super.buildMenu(with: builder)
    guard usesShortcutMenu, builder.system === UIMenuSystem.main else { return }
    let screens = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
      .flatMap(\.windows).compactMap { $0.rootViewController as? ScreenController }
    let entries = ScreenController.shortcuts(screens)
    guard !entries.isEmpty else { return }
    builder.insertChild(
      UIMenu(options: .displayInline, children: entries), atStartOfMenu: .application)
  }
}

extension Snapshot {
  fileprivate func shortcuts(_ id: UInt32) -> [Shortcut] {
    let text = stringBytes {
      exact_snapshot_side_text(raw, SceneTable.shortcut.rawValue, UInt64(id), $0)
    }
    return text.isEmpty ? [] : text.split(whereSeparator: \.isWhitespace).compactMap(Shortcut.init)
  }
}

extension ScreenController {
  private var windowID: String {
    viewIfLoaded?.window?.windowScene?.session.persistentIdentifier ?? ""
  }
  private typealias WindowButtons = [String: [[UInt32]]]

  // The menu belongs to the app. Each window validates its own candidates when it opens.
  fileprivate static func shortcuts(_ screens: [ScreenController]) -> [UIKeyCommand] {
    var keys = [Shortcut]()
    var buttons = [String: WindowButtons]()
    for screen in screens {
      guard let scene = screen.soleSession?.snapshot else { continue }
      for id in scene.all {
        for key in scene.shortcuts(id) {
          guard let node = scene.node(id) else { continue }
          if buttons[key.id] == nil { keys.append(key) }
          buttons[key.id, default: [:]][screen.windowID, default: []].append([id, node.generation])
        }
      }
    }
    return keys.map { key in
      UIKeyCommand(
        title: "", action: #selector(ScreenController.activateShortcut), input: key.input,
        modifierFlags: key.flags, propertyList: [key.id, buttons[key.id]!] as [Any])
    }
  }

  override var keyCommands: [UIKeyCommand]? {
    // A responder binding masks the same chord in the iPad menu bar.
    if usesShortcutMenu && viewIfLoaded?.window != nil { return super.keyCommands }
    return (super.keyCommands ?? [])
      + Self.shortcuts([self]).filter {
        validate($0)
        return !$0.attributes.contains(.hidden)
      }
  }

  private func target(_ command: UICommand) -> [UInt32]? {
    guard let scene = soleSession?.snapshot, let info = command.propertyList as? [Any],
      let key = info.first as? String, let buttons = info.last as? WindowButtons
    else { return nil }
    return buttons[windowID]?.first { target in
      guard target.count == 2, let node = scene.node(target[0]) else { return false }
      return node.flags & SceneFlag.pressable != 0
        && (node.width > 0 || node.height > 0 || shortcutBarItem(scene, target[0]))
        && scene.acceptsTarget(target[0], generation: target[1])
        && scene.shortcuts(target[0]).contains { $0.id == key }
    }
  }

  override func validate(_ command: UICommand) {
    guard command.action == #selector(activateShortcut) else { return super.validate(command) }
    if let id = target(command)?.first, let scene = soleSession?.snapshot {
      command.title = scene.name(id)
    } else {
      command.attributes = [.disabled, .hidden]
    }
  }

  @objc private func activateShortcut(_ command: UIKeyCommand) {
    guard let host = soleSession, let button = target(command) else { return }
    if let editor = shortcutEditor(host), editor.markedTextRange != nil {
      editor.unmarkText()
      guard host === soleSession, target(command) == button else { return }
    }
    guard let scene = host.snapshot else { return }
    host.dispatchPress(button[0], generation: button[1], snapshot: scene)
  }
}
