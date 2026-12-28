import GameController

/// Hears the buttons of every game controller. A game that reads the same controller keeps its own.
extension PadKeys {
  /// What `aria-keyshortcuts` calls the buttons.
  nonisolated static let names = [
    "GamepadA", "GamepadB", "GamepadX", "GamepadY", "GamepadLeftShoulder", "GamepadRightShoulder",
    "GamepadLeftTrigger", "GamepadRightTrigger", "GamepadView", "GamepadMenu",
    "GamepadLeftThumbstick", "GamepadRightThumbstick", "GamepadDPadUp", "GamepadDPadDown",
    "GamepadDPadLeft", "GamepadDPadRight",
  ]

  // Every window hears one handler for each button. A small controller has no extended profile, so
  // this reads the buttons that it has.
  private static func listen(_ controller: GCController) {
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
    for case (let name, let input?) in zip(names, inputs) {
      input.pressedChangedHandler = handler(
        ObjectIdentifier(controller), name, input.pressedChangedHandler)
    }
  }
}
