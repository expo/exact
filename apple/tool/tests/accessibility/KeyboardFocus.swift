import UIKit

extension AccessibilityChecks {
  func checkKeyboardFocus(_ host: SessionView, _ scene: Snapshot) {
    guard let window = host.controlWindow, window.isKeyWindow else { return poll() }
    guard UIDevice.current.userInterfaceIdiom == .pad,
      let system = UIFocusSystem.focusSystem(for: window)
    else {
      failures.append("No iPad focus system")
      return finish()
    }
    func control(_ title: String) -> UIControl? {
      host.views.values.first { $0 is UIControl && $0.accessibilityLabel == title } as? UIControl
    }
    func focus(_ title: String) -> Bool {
      guard let item = control(title), let stop = scene.controlStop(UInt32(item.tag))
      else { return false }
      return host.focusControl(stop) && system.focusedItem === item
    }
    func expect(_ title: String) {
      let focused = system.focusedItem as? UIView
      let actual = focused?.accessibilityLabel ?? "none"
      records.append(["focused": actual, "expected": title])
      if focused == nil || focused !== control(title) {
        failures.append("Expected \(title), found \(actual)")
      }
    }
    func press(_ title: String) {
      waitingFor = scene.header.revision
      step += 1
      control(title)?.sendActions(for: .touchUpInside)
      poll()
    }
    switch step {
    case 0:
      guard control("Underline") != nil else { return poll() }
      // Simulate keyboard focus already in use on a headless iPad without a preceding Tab.
      if #available(iOS 18, *) {
        let mode: @convention(block) (UIView) -> Int = { _ in
          UIFocusItemDeferralMode.never.rawValue
        }
        let implementation = imp_implementationWithBlock(mode)
        for case let view as UIControl in host.views.values {
          class_addMethod(
            type(of: view), NSSelectorFromString("focusItemDeferralMode"),
            implementation, "q@:")
        }
      }
      step = 1
      fallthrough
    case 1:
      window.layoutIfNeeded()
      guard focus("Underline") else { return poll() }
      press("Underline")
    case 2:
      if control("Underline") != nil { failures.append("Underline is still present") }
      expect("Code")
      press("Code")
    case 3:
      expect("Italic")
      press("Italic")
    case 4, 5, 6:
      expect(["Check", "Sound", "Help"][step - 4])
      press("Next")
    case 7:
      expect("Next")
      guard focus("1") else {
        failures.append("Could not focus the first grid cell")
        return finish()
      }
      let group = control("1")?.focusGroupIdentifier
      if group == nil || control("6")?.focusGroupIdentifier != group
        || control("Bold")?.focusGroupIdentifier == group
      {
        failures.append("The grid does not have its own Tab stop")
      }
      let commands = host.keyCommands ?? []
      func move(_ input: String, _ target: String, _ flags: UIKeyModifierFlags = []) {
        guard let key = commands.first(where: { $0.input == input && $0.modifierFlags == flags }),
          let action = key.action
        else { return failures.append("No command for \(input)") }
        guard UIApplication.shared.sendAction(action, to: nil, from: key, for: nil) else {
          return failures.append("No responder for \(input)")
        }
        expect(target)
      }
      move(UIKeyCommand.inputRightArrow, "3")
      move(UIKeyCommand.inputRightArrow, "3")
      move(UIKeyCommand.inputDownArrow, "6")
      move(UIKeyCommand.inputLeftArrow, "5")
      move(UIKeyCommand.inputHome, "4")
      move(UIKeyCommand.inputEnd, "6")
      move(UIKeyCommand.inputUpArrow, "3")
      move(UIKeyCommand.inputHome, "1", .control)
      move(UIKeyCommand.inputEnd, "6", .control)
      move(UIKeyCommand.inputUpArrow, "3")
      press("3")
    case 8:
      expect("6")
      if !focus("Today") || host.gridCommands != nil
        || control("Today")?.focusGroupIdentifier != nil
      {
        failures.append("The app's grid lost its own keys or Tab order")
      }
      for name in ["Visit", "Action", "Tile"] where !focus(name) {
        failures.append("Could not focus \(name)")
      }
      guard focus("Lock") else {
        failures.append("Could not focus Lock")
        return finish()
      }
      press("Lock")
    case 9...12:
      let name = ["Fade", "Block", "Hide", "Ungroup"][step - 9]
      expect(name)
      press(name)
    case 13:
      if control("Ungroup")?.focusGroupIdentifier != nil
        || control("Ungroup")?.focusGroupPriority == .prioritized
      {
        failures.append("Kept the Tab group after the grid became a group")
      }
      press("Sheet")
    case 14:
      guard !host.dialogues.moving, focus("Remove") else { return poll() }
      if focus("Bold") { failures.append("Focus left the sheet") }
      press("Remove")
    default:
      expect("Done")
      finish()
    }
  }
}
