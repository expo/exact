import UIKit

private final class RightArrow: UIKey {
  override var keyCode: UIKeyboardHIDUsage { .keyboardRightArrow }
  override var characters: String { UIKeyCommand.inputRightArrow }
  override var charactersIgnoringModifiers: String { characters }
  override var modifierFlags: UIKeyModifierFlags { [] }
}

private final class GridPress: UIPress {
  var origin: UIResponder?
  override var phase: UIPress.Phase { .began }
  override var key: UIKey? { RightArrow() }
  override var responder: UIResponder? { origin }
}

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
    // Supply only the heading of a hardware Tab. UIKit moves focus and delivers the update.
    func tab(_ title: String) -> Bool {
      let getter = #selector(getter: UIFocusUpdateContext.focusHeading)
      guard let method = class_getInstanceMethod(UIFocusUpdateContext.self, getter) else {
        return false
      }
      let heading: @convention(block) (UIFocusUpdateContext) -> UInt = { _ in
        UIFocusHeading.next.rawValue
      }
      let replacement = imp_implementationWithBlock(heading)
      let original = method_setImplementation(method, replacement)
      defer {
        method_setImplementation(method, original)
        imp_removeBlock(replacement)
      }
      return focus(title)
    }
    func observer() -> UIGestureRecognizer? {
      window.gestureRecognizers?.first { $0.name == "exact.focus" }
    }
    func expect(_ title: String) {
      if readerBeforePress !== UIAccessibility.focusedElement(using: .notificationVoiceOver)
        as AnyObject?
      {
        failures.append("Keyboard focus moved the accessibility cursor at step \(step)")
      }
      let focused = system.focusedItem as? UIView
      let actual = focused?.accessibilityLabel ?? "none"
      records.append(["focused": actual, "expected": title])
      if focused == nil || focused !== control(title) {
        failures.append("Expected \(title), found \(actual)")
      }
    }
    func priority(_ chosen: String, _ other: String) {
      if control(chosen)?.focusGroupPriority != .prioritized
        || control(other)?.focusGroupPriority != .ignored
      {
        failures.append("Expected only day \(chosen) to have Tab priority")
      }
    }
    func pixel(_ item: UIControl, _ x: CGFloat, _ y: CGFloat? = nil) -> [UInt8] {
      window.layoutIfNeeded()
      CATransaction.flush()
      let box = item.frame
      let context = CGContext(
        data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
      context.translateBy(x: -floor(box.minX + x), y: -floor(box.minY + (y ?? box.height / 2)))
      item.superview?.layer.presentation()?.render(in: context)
      return Array(
        UnsafeBufferPointer(
          start: context.data!.assumingMemoryBound(to: UInt8.self), count: 3))
    }
    func line(_ item: UIControl, _ x: CGFloat, _ rgb: [UInt8]) {
      let edge = pixel(item, x)
      if edge != rgb || item.focusEffect != nil {
        failures.append(
          "\(item.accessibilityLabel ?? "?") expected outline \(rgb) at \(x), drew \(edge), effect \(String(describing: item.focusEffect))"
        )
      }
    }
    func paint(_ title: String, _ rgb: [UInt8], outline: Bool = false) {
      guard let item = control(title) else { return failures.append("Missing \(title)") }
      let fill = pixel(item, 14)
      if fill != rgb {
        failures.append("\(title) at step \(step) expected \(rgb), drew \(fill)")
      }
      if outline {
        let edge = item.frame.width * 0.1 - 2
        line(item, edge, [255, 0, 255])
        if pixel(item, edge, item.frame.height * 0.1 - 2) == [255, 0, 255] {
          failures.append("\(title) drew a square corner around a rounded card")
        }
      }
    }
    func press(_ title: String) {
      readerBeforePress =
        UIAccessibility.focusedElement(using: .notificationVoiceOver) as AnyObject?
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
      guard focus("Lose") else {
        failures.append("Could not focus Lose")
        return finish()
      }
      press("Lose")
    case 8:
      expect("Remain")
      priority("1", "3")
      guard focus("1"), let keys = window as? KeyWindow,
        let screen = window.rootViewController as? ScreenController,
        let right = host.keyCommands?.first(where: { $0.input == UIKeyCommand.inputRightArrow }),
        let action = right.action
      else {
        failures.append("No grid command or key window")
        return finish()
      }
      let arrow = GridPress()
      arrow.origin = control("1")
      waitingFor = scene.header.revision
      step += 1
      keys.sendPresses([arrow], on: screen) {
        if !UIApplication.shared.sendAction(action, to: nil, from: right, for: nil) {
          failures.append("No responder for Right")
        }
      }
      expect("3")
      poll()
    case 9:
      let heard = scene.all.map { scene.text($0) }.first { $0.hasPrefix("ArrowRight") }
      if heard != "ArrowRightday-3" {
        failures.append("Expected one Right on day 3, heard \(heard ?? "nothing")")
      }
      priority("3", "1")
      paint("3", [0, 255, 0], outline: true)
      guard let card = control("3"),
        let hover = card.gestureRecognizers?.first(where: { $0 is SceneHover }) as? SceneHover,
        let observer = observer()
      else {
        failures.append("Missing hover or touch observer")
        return finish()
      }
      hover.entered = host.deliverHover(card, entered: true)
      paint("3", [0, 255, 0], outline: true)
      observer.touchesBegan([UITouch()], with: UIEvent())
      paint("3", [0, 0, 255])
      hover.entered = false
      host.deliverHover(card, entered: false)
      paint("3", [255, 0, 0])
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
      paint("3", [255, 0, 0])
      paint("6", [0, 255, 0], outline: true)
      move(UIKeyCommand.inputLeftArrow, "5")
      move(UIKeyCommand.inputHome, "4")
      move(UIKeyCommand.inputEnd, "6")
      move(UIKeyCommand.inputUpArrow, "3")
      move(UIKeyCommand.inputHome, "1", .control)
      move(UIKeyCommand.inputEnd, "6", .control)
      move(UIKeyCommand.inputUpArrow, "3")
      press("3")
    case 10:
      expect("6")
      if !focus("Today") || host.gridCommands != nil
        || control("Today")?.focusGroupIdentifier != nil
      {
        failures.append("The app's grid lost its own keys or Tab order")
      }
      for name in ["Visit", "Action"] where !focus(name) {
        failures.append("Could not focus \(name)")
      }
      guard let tile = control("Tile") else {
        failures.append("Missing Tile")
        return finish()
      }
      tile.tintColor = .magenta
      if !tab("Tile") { failures.append("Could not focus Tile") }
      line(tile, -6, [255, 0, 255])
      if pixel(tile, -2) == [255, 0, 255] { failures.append("No outline offset") }
      tile.tintColor = .cyan
      line(tile, -6, [0, 255, 255])
      NotificationCenter.default.post(name: UIWindow.didResignKeyNotification, object: window)
      if observer() != nil || pixel(tile, -6) == [0, 255, 255] {
        failures.append("Focus style outlived the key window")
      }
      guard focus("Ungroup") else {
        failures.append("Could not focus Ungroup")
        return finish()
      }
      fallthrough
    case 11...15:
      let name = ["Lock", "Fade", "Block", "Hide", "Disable", "Ungroup"][step - 10]
      if step > 10 {
        expect(name)
        paint(name, [255, 0, 0])
        if observer() != nil {
          failures.append("Kept the touch observer after recovery to \(name)")
        }
      }
      if name == "Ungroup" {
        if !focus("Tile") || !tab(name) { failures.append("Could not Tab to Ungroup") }
        let item = control(name)
        CATransaction.flush()
        if item?.layer.presentation()?.opacity != 0.5 || item?.focusEffect != nil {
          failures.append("Tab should dim Ungroup and outline none should remove the ring")
        }
      } else {
        guard
          let home = host.gridCommands?.first(where: {
            $0.input == UIKeyCommand.inputHome && $0.modifierFlags.isEmpty
          })
        else {
          failures.append("No Home command at step \(step)")
          return finish()
        }
        host.moveGrid(home)
        paint(name, [0, 255, 0])
        if control(name)?.focusEffect == nil { failures.append("Missing system ring on \(name)") }
      }
      press(name)
    case 16:
      if control("Ungroup")?.focusGroupIdentifier != nil
        || control("Ungroup")?.focusGroupPriority == .prioritized
      {
        failures.append("Kept the Tab group after the grid became a group")
      }
      press("Sheet")
    case 17:
      guard !host.dialogues.moving, focus("Cancel"), tab("Remove"), let remove = control("Remove")
      else { return poll() }
      if focus("Bold") { failures.append("Focus left the sheet") }
      for mode in [UIUserInterfaceStyle.light, .dark] {
        window.overrideUserInterfaceStyle = mode
        window.layoutIfNeeded()
        paint("Remove", mode == .light ? [0, 255, 0] : [0, 0, 255])
        line(remove, -2, mode == .light ? [255, 0, 255] : [255, 255, 0])
      }
      window.overrideUserInterfaceStyle = .unspecified
      press("Remove")
    case 18:
      expect("Done")
      if observer() != nil { failures.append("Kept the touch observer after removal") }
      guard focus("Cancel"), tab("Done"), let done = control("Done") else {
        failures.append("Could not focus Done")
        return finish()
      }
      line(done, -2, [0, 255, 255])
      press("Done")
    default:
      guard !host.dialogues.moving, focus("Action"), tab("Tile") else { return poll() }
      if observer() == nil { failures.append("No active look at disposal") }
      host.dispose()
      if observer() != nil { failures.append("Kept the touch observer after disposal") }
      finish()
    }
  }
}
