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

  static func read(_ scene: Snapshot, _ id: UInt32) -> [Shortcut] {
    let table = SceneTable.shortcut.rawValue
    let text = stringBytes { exact_snapshot_side_text(scene.raw, table, UInt64(id), $0) }
    return text.isEmpty ? [] : text.split(whereSeparator: \.isWhitespace).compactMap(Shortcut.init)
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

@MainActor private var usesShortcutMenu: Bool {
  if #available(iOS 26, *) { return UIDevice.current.userInterfaceIdiom == .pad }
  return false
}

extension AppDelegate {
  override func buildMenu(with builder: UIMenuBuilder) {
    super.buildMenu(with: builder)
    guard #available(iOS 26, *), usesShortcutMenu, builder.system == .main else { return }
    let screens = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
      .flatMap(\.windows).compactMap { $0.rootViewController as? ScreenController }
    func bindings(_ item: UIMenuElement) -> [UIKeyCommand] {
      if let key = item as? UIKeyCommand { return [key] }
      return (item as? UIMenu)?.children.flatMap(bindings) ?? []
    }
    let native = builder.menu(for: .root).map(bindings) ?? []
    let entries = ScreenController.shortcuts(screens).filter { key in
      !native.contains { $0.input == key.input && $0.modifierFlags == key.modifierFlags }
    }
    let remaining = placeCommands(screens, builder, entries)
    builder.insertElements(remaining, atStartOfMenu: .application)
  }
}

extension ScreenController {
  fileprivate var hasActiveShortcutWindow: Bool {
    guard let host = soleSession, let window = shortcutWindow(host) else { return false }
    return window.isKeyWindow && !window.isHidden
      && window.windowScene?.activationState == .foregroundActive
  }

  fileprivate var windowID: String { String(soleSession?.identity ?? 0) }
  fileprivate typealias WindowButtons = [String: [[UInt32]]]

  // The menu belongs to the app. Each window validates its own candidates when it opens.
  fileprivate static func shortcuts(_ screens: [ScreenController]) -> [UIKeyCommand] {
    var keys = [Shortcut]()
    var buttons = [String: WindowButtons]()
    for screen in screens {
      guard let scene = screen.soleSession?.snapshot else { continue }
      for id in scene.all {
        for key in Shortcut.read(scene, id) {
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
    if usesShortcutMenu, let host = soleSession, shortcutWindow(host) != nil {
      return super.keyCommands
    }
    return (super.keyCommands ?? [])
      + Self.shortcuts([self]).filter { resolve($0, name: true) != nil }
  }

  fileprivate func inShortcutPresentation(_ scene: Snapshot, _ id: UInt32) -> Bool {
    #if ALERTS
      if usesShortcutMenu, let dialogs = soleSession?.dialogues {
        let path = sequence(first: id) { UInt32(exactly: scene.parent($0)) }
        return path.first(where: { dialogs.row($0) != nil }) == dialogs.presentedChain().last
      }
    #endif
    return true
  }

  fileprivate func resolve(_ command: UICommand, name: Bool = false) -> [UInt32]? {
    guard let scene = soleSession?.snapshot, let info = command.propertyList as? [Any],
      let key = info.first as? String, let buttons = info.last as? WindowButtons
    else { return placedTarget(self, command, validating: name) }
    let match = buttons[windowID]?.lazy.filter { target in
      guard target.count == 2, let node = scene.node(target[0]) else { return false }
      guard self.inShortcutPresentation(scene, target[0]) else { return false }
      return node.flags & SceneFlag.pressable != 0
        && (node.width > 0 || node.height > 0 || shortcutBarItem(scene, target[0]))
        && scene.acceptsTarget(target[0], generation: target[1])
        && Shortcut.read(scene, target[0]).contains { $0.id == key }
    }.min { (scene.place($0[0]) ?? .max) < (scene.place($1[0]) ?? .max) }
    if name, let id = match?.first {
      command.title = scene.name(id)
      command.attributes = []
    }
    return match
  }

  override func validate(_ command: UICommand) {
    guard command.action == #selector(activateShortcut) else { return super.validate(command) }
    if resolve(command, name: true) == nil { command.attributes = [.disabled, .hidden] }
  }

  @objc fileprivate func activateShortcut(_ command: UICommand) {
    guard let host = soleSession, let button = resolve(command) else { return }
    if let editor = shortcutEditor(host), editor.markedTextRange != nil {
      editor.unmarkText()
      if usesShortcutMenu { UIMenuSystem.main.setNeedsRevalidate() }
      guard host === soleSession, resolve(command) == button else { return }
    }
    guard let scene = host.snapshot else { return }
    host.dispatchPress(button[0], generation: button[1], snapshot: scene)
  }
}

extension UIKeyCommand {
  fileprivate var shortcutID: String? { (propertyList as? [Any])?.first as? String }

  fileprivate func isShortcut(for id: UInt32, in scene: Snapshot) -> Bool {
    Shortcut.read(scene, id).contains { $0.input == input && $0.flags == modifierFlags }
  }
}

// One menu item may claim a chord. Keep the other commands in discovery order.
@MainActor private struct ShortcutClaims {
  typealias Shared = [String: (command: UIKeyCommand, owner: UInt32?)]
  private let keys: [UIKeyCommand]
  private var available: [String: UIKeyCommand]
  private(set) var shared = Shared()

  init(_ keys: [UIKeyCommand]) {
    self.keys = keys
    available = Dictionary(
      uniqueKeysWithValues: keys.compactMap { command in command.shortcutID.map { ($0, command) } })
  }

  var remaining: [UIKeyCommand] {
    keys.filter { key in key.shortcutID.flatMap { available[$0] } != nil }
  }

  mutating func command(
    _ screen: ScreenController, _ scene: Snapshot, _ id: UInt32, generation: UInt32
  ) -> UICommand {
    let action = #selector(ScreenController.activateShortcut)
    let target = [screen.windowID: [id, generation]]
    for key in Shortcut.read(scene, id) {
      guard let binding = available[key.id] else { continue }
      let buttons = (binding.propertyList as? [Any])?.last as? ScreenController.WindowButtons
      if (buttons?[screen.windowID]?.count ?? 0) > 1 {
        if shared[key.id] == nil { shared[key.id] = (binding, screen.resolve(binding)?.first) }
        if let owner = shared[key.id]?.owner, owner != id { continue }
      }
      available[key.id] = nil
      return UIKeyCommand(
        title: scene.name(id), action: action, input: key.input,
        modifierFlags: key.flags, propertyList: target)
    }
    return UICommand(title: scene.name(id), action: action, propertyList: target)
  }
}

@MainActor private func placeCommands(
  _: [some UIViewController], _: UIMenuBuilder, _ keys: [UIKeyCommand]
) -> [UIKeyCommand] { keys }

@MainActor private func placedTarget(_: some UIViewController, _: UICommand, validating: Bool)
  -> [UInt32]?
{ nil }
