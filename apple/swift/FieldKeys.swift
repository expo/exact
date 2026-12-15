import UIKit

// Observe one hardware press before UIKit edits, including presses for alert-owned fields.
final class KeyWindow: UIWindow {
  weak var editing: UIView?

  override func sendEvent(_ event: UIEvent) {
    if let keys = event as? UIPressesEvent {
      for press in keys.allPresses where press.key != nil {
        route(press)
      }
    }
    super.sendEvent(event)
  }

  private func route(_ press: UIPress) {
    var responder = press.responder
    while let current = responder, !(current is any UIKeyInput) {
      responder = current.next
    }
    #if FIELD
      if let field = (responder as? any TextInputView) ?? (editing as? any TextInputView),
        field.isFirstResponder
      {
        let id = UInt32(clamping: field.tag)
        guard let host = field.textInputHost, host.views[id] === field, field.textInputIsEnabled,
          let scene = host.snapshot, !scene.fieldInert(id), let node = scene.node(id),
          node.flags & SceneFlag.disabled == 0,
          node.flags & SceneFlag.fieldKey != 0 || scene.capturesKey(above: id)
        else { return }
        // Keep the field as the event target so the recorder masks secure edits.
        host.receiveKey(press, id, scene, composing: field.markedTextRange != nil)
        return
      }
    #endif
    // Another editor or a presented controller owns its own shortcuts.
    guard responder == nil, isKeyWindow, let screen = rootViewController as? ScreenController,
      screen.presentedViewController == nil, screen.sessions.count == 1,
      let host = screen.sessions.first, host.window === self, let scene = host.snapshot,
      let id = host.keyListener(press.responder as? UIView, scene)
    else { return }
    host.receiveKey(press, id, scene, composing: false)
  }
}

extension Snapshot {
  fileprivate func capturesKey(above id: UInt32) -> Bool {
    var current = UInt32(exactly: parent(id))
    while let at = current, let item = node(at) {
      if item.flags & (SceneFlag.keyCapture | SceneFlag.disabled) == SceneFlag.keyCapture {
        return true
      }
      current = UInt32(exactly: parent(at))
    }
    return false
  }
}

extension SessionView {
  fileprivate func keyListener(_ responder: UIView?, _ scene: Snapshot) -> UInt32? {
    func eligible(_ id: UInt32) -> Bool {
      guard let node = scene.node(id), node.kind != SceneKind.field.rawValue,
        node.flags & (SceneFlag.fieldKey | SceneFlag.disabled) == SceneFlag.fieldKey
      else { return false }
      return !scene.inert(id)
    }
    var view = responder
    while let current = view, current !== self {
      if let id = UInt32(exactly: current.tag), views[id] === current {
        var next: UInt32? = id
        while let at = next {
          if eligible(at) { return at }
          next = UInt32(exactly: scene.parent(at))
        }
        break
      }
      view = current.superview
    }
    guard !scene.hasModal else { return nil }
    return mountedRoots.first(where: eligible)
  }

  fileprivate func receiveKey(_ press: UIPress, _ id: UInt32, _ scene: Snapshot, composing: Bool) {
    guard let key = press.key else { return }
    switch press.phase {
    case .ended, .cancelled:
      heldKeys[key.keyCode] = nil
    case .began, .changed:
      guard let target = scene.nativeTarget(id) else { return }
      let repeated = heldKeys[key.keyCode] == id
      let value = keyboardPayload(key, repeated: repeated, composing: composing)
      guard nativeInput(target, .key, value: value) else { return }
      heldKeys[key.keyCode] = id
    default:
      break
    }
  }
}

private func keyboardPayload(_ key: UIKey, repeated: Bool, composing: Bool) -> String {
  let modifiers = key.modifierFlags
  let chord = [
    (UIKeyModifierFlags.shift, "Shift+"), (.control, "Control+"),
    (.alternate, "Alt+"), (.command, "Meta+"),
  ].compactMap { modifiers.contains($0.0) ? $0.1 : nil }.joined()
  let (name, code) = keyboardNames(Int(key.keyCode.rawValue))
  let typed =
    modifiers.intersection([.command, .control]).isEmpty && !key.characters.isEmpty
    ? key.characters : key.charactersIgnoringModifiers
  return
    "\(chord)\(name ?? (typed.isEmpty ? "Unidentified" : typed))\n\(code)\n\(repeated)\n\(composing)"
}

private func keyboardNames(_ hid: Int) -> (String?, String) {
  switch hid {
  case 0x04...0x1d:
    return (nil, "Key" + String(UnicodeScalar(65 + hid - 0x04)!))
  case 0x1e...0x27:
    return (nil, "Digit\((hid - 0x1d) % 10)")
  case 0x28: return ("Enter", "Enter")
  case 0x29: return ("Escape", "Escape")
  case 0x2a: return ("Backspace", "Backspace")
  case 0x2b: return ("Tab", "Tab")
  case 0x2c: return (" ", "Space")
  case 0x2d...0x38:
    return (
      nil,
      [
        "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash", "IntlHash",
        "Semicolon", "Quote", "Backquote", "Comma", "Period", "Slash",
      ][hid - 0x2d]
    )
  case 0x39: return ("CapsLock", "CapsLock")
  case 0x3a...0x45:
    let name = "F\(hid - 0x39)"
    return (name, name)
  case 0x49: return ("Insert", "Insert")
  case 0x4a: return ("Home", "Home")
  case 0x4b: return ("PageUp", "PageUp")
  case 0x4c: return ("Delete", "Delete")
  case 0x4d: return ("End", "End")
  case 0x4e: return ("PageDown", "PageDown")
  case 0x4f: return ("ArrowRight", "ArrowRight")
  case 0x50: return ("ArrowLeft", "ArrowLeft")
  case 0x51: return ("ArrowDown", "ArrowDown")
  case 0x52: return ("ArrowUp", "ArrowUp")
  case 0x58: return ("Enter", "NumpadEnter")
  case 0xe0...0xe7:
    let name = ["Control", "Shift", "Alt", "Meta"][hid % 4]
    return (name, name + (hid < 0xe4 ? "Left" : "Right"))
  default: return (nil, "")
  }
}
