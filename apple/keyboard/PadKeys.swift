import GameController

/// Hears the buttons of every game controller. A game that reads the same controller keeps its own.
@MainActor final class PadKeys {
  /// What `aria-keyshortcuts` calls the buttons.
  static let names = [
    "GamepadA", "GamepadB", "GamepadX", "GamepadY", "GamepadLeftShoulder", "GamepadRightShoulder",
    "GamepadLeftTrigger", "GamepadRightTrigger", "GamepadView", "GamepadMenu",
    "GamepadLeftThumbstick", "GamepadRightThumbstick", "GamepadDPadUp", "GamepadDPadDown",
    "GamepadDPadLeft", "GamepadDPadRight",
  ]
  typealias Release = @MainActor () -> Void
  private struct Button: Hashable {
    let controller: ObjectIdentifier
    let name: String
  }
  private nonisolated static let changed = Notification.Name("ExactPadChanged")
  private var tokens: [NSObjectProtocol] = []
  private var held: [Button: Release] = [:]
  private var connected: Set<ObjectIdentifier> = []

  init(
    inactive: Notification.Name, belongs: @escaping @MainActor (Any?) -> Bool,
    press: @escaping @MainActor (String) -> Release?
  ) {
    GCController.controllers().forEach(listen)
    observe(.GCControllerDidConnect) { pads, object in
      if let controller = object as? GCController { pads.listen(controller) }
    }
    observe(.GCControllerDidDisconnect) { pads, object in
      guard let controller = object as? GCController else { return }
      let id = ObjectIdentifier(controller)
      pads.connected.remove(id)
      for button in pads.held.keys where button.controller == id {
        pads.held.removeValue(forKey: button)?()
      }
    }
    observe(inactive) { pads, object in
      guard belongs(object) else { return }
      let releases = pads.held.values
      pads.held.removeAll()
      for release in releases { release() }
    }
    observe(Self.changed) { pads, object in
      guard let (button, down) = object as? (Button, Bool),
        pads.connected.contains(button.controller)
      else { return }
      if !down {
        pads.held.removeValue(forKey: button)?()
      } else if pads.held[button] == nil {
        pads.held[button] = press(button.name)
      }
    }
  }

  private func observe(
    _ name: Notification.Name, _ act: @escaping @MainActor (PadKeys, Any?) -> Void
  ) {
    tokens.append(
      NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) {
        [weak self] note in
        MainActor.assumeIsolated {
          if let self { act(self, note.object) }
        }
      })
  }

  // Only the down goes through shortcut lookup. A sheet can cover the owner before release.
  static func hold(_ name: String, _ host: SessionView, _ node: ExactSceneNode) -> Release? {
    let id = node.node
    let generation = node.generation
    let value = "\(name)\n\(name)\nfalse\nfalse"
    guard host.sendPadKey(id, value) else { return nil }
    return { [weak host] in
      guard let host, host.snapshot?.node(id)?.generation == generation else { return }
      _ = host.sendPadKey(id, value + "\nup")
    }
  }

  deinit { tokens.forEach(NotificationCenter.default.removeObserver) }

  // Every window hears one handler for each button. A small controller has no extended profile, so
  // this reads the buttons that it has.
  private func listen(_ controller: GCController) {
    let id = ObjectIdentifier(controller)
    connected.insert(id)
    let key = unsafeBitCast(PadKeys.self, to: UnsafeRawPointer.self)
    guard objc_getAssociatedObject(controller, key) == nil else { return }
    objc_setAssociatedObject(controller, key, true, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    let buttons = controller.physicalInputProfile.buttons
    let pad = controller.physicalInputProfile.dpads[GCInputDirectionPad]
    let inputs = [
      buttons[GCInputButtonA], buttons[GCInputButtonB], buttons[GCInputButtonX],
      buttons[GCInputButtonY], buttons[GCInputLeftShoulder], buttons[GCInputRightShoulder],
      buttons[GCInputLeftTrigger], buttons[GCInputRightTrigger], buttons[GCInputButtonOptions],
      buttons[GCInputButtonMenu], buttons[GCInputLeftThumbstickButton],
      buttons[GCInputRightThumbstickButton], pad?.up, pad?.down, pad?.left, pad?.right,
    ]
    for case (let name, let input?) in zip(Self.names, inputs) {
      input.pressedChangedHandler = Self.handler(
        Button(controller: id, name: name), input.pressedChangedHandler)
    }
  }

  // A game can have its controllers report on a queue of its own.
  private nonisolated static func handler(
    _ button: Button, _ game: GCControllerButtonValueChangedHandler?
  ) -> GCControllerButtonValueChangedHandler {
    { input, value, down in
      game?(input, value, down)
      DispatchQueue.main.async {
        NotificationCenter.default.post(name: changed, object: (button, down))
      }
    }
  }
}
