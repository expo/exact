extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing strip window") }
    for rtl in [false, true] {
      let name = rtl ? "backward" : "forward"
      func find(_ suffix: String) -> UInt32? {
        let id = suffix.isEmpty ? name : name + "-" + suffix
        return host.testIds.first { $0.value == id }?.key
      }
      func require(_ test: Bool, _ line: Int = #line) {
        if !test { fatalError("strip \(name) check at line \(line)") }
      }
      func text(_ name: String) -> String { find(name).flatMap { host.snapshot?.text($0) } ?? "" }
      func until(_ label: String, _ ready: () -> Bool) {
        let deadline = Date().addingTimeInterval(10)
        while !ready() {
          guard Date() < deadline else {
            fatalError(
              "\(name) \(label), saw \(text("drop")), \(text("order")) \(host.sessionError())")
          }
          _ = RunLoop.main.run(mode: .default, before: deadline)
        }
      }
      until("clips") { find("grip-D") != nil }
      window.layoutIfNeeded()
      let strip = host.views[find("")!] as! SceneScrollView
      let clip = strip.contentView
      func grip(_ name: String) -> NSView { host.views[find("grip-" + name)!]! }
      func actions(_ name: String) -> [NSAccessibilityCustomAction] {
        grip(name).accessibilityCustomActions() ?? []
      }
      func send(_ type: NSEvent.EventType, _ x: CGFloat) {
        let point = clip.convert(
          NSPoint(x: rtl ? clip.bounds.maxX - x : clip.bounds.minX + x, y: clip.bounds.minY + 15),
          to: nil)
        let event = NSEvent.mouseEvent(
          with: type, location: point, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime,
          windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1,
          pressure: type == .leftMouseUp ? 0 : 0.5)!
        if window.isKeyWindow {
          window.sendEvent(event)
        } else {
          _ = host.pointerInput.route(host, event)
        }
      }
      let earlier = rtl ? "Move right" : "Move left"
      let later = rtl ? "Move left" : "Move right"
      require(actions("A").map(\.name) == [later])
      require(actions("B").map(\.name) == [earlier, later])
      require(grip("D").visibleContentBounds.isEmpty)
      require(!grip("A").visibleContentBounds.isEmpty)
      func lifted() -> Bool {
        host.layer?.sublayers?.contains { $0.zPosition == 10_000 } == true
      }
      send(.leftMouseDown, 18)
      send(.leftMouseDragged, 160)
      until("lift before cancellation", lifted)
      host.pointerInput.cancel()
      send(.leftMouseUp, 160)
      require(text("drop") == "Ready" && text("order") == "A B C D")
      send(.leftMouseDown, 18)
      send(.leftMouseDragged, 210)
      until("edge scroll") {
        (rtl ? clip.bounds.minX <= 1 : clip.bounds.minX >= 183)
          && !grip("D").visibleContentBounds.isEmpty
      }
      send(.leftMouseDragged, 108)
      send(.leftMouseUp, 108)
      until("keyed drop") { text("drop") == "1 moved A before D" && text("order") == "B C A D" }
      until("settle the lift") { !lifted() }
      require(actions("D").first?.name == earlier)
      require(actions("D").first?.handler?() == true)
      until(earlier) { text("drop") == "2 moved D before A" && text("order") == "B C D A" }

      func moveD(left: Bool) {
        let view = grip("D")
        require(window.makeFirstResponder(view) && window.firstResponder === view)
        let arrow = left ? "\u{f702}" : "\u{f703}"
        for repeated in [false, true] {
          window.sendEvent(
            NSEvent.keyEvent(
              with: .keyDown, location: .zero, modifierFlags: [.command, .option],
              timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
              context: nil, characters: arrow, charactersIgnoringModifiers: arrow,
              isARepeat: repeated, keyCode: left ? 123 : 124)!)
        }
      }
      moveD(left: rtl)
      until("key to end") { text("drop") == "3 moved D before end" && text("order") == "B C A D" }
      moveD(left: !rtl)
      until("key before A") { text("drop") == "4 moved D before A" && text("order") == "B C D A" }
    }
  }
}
