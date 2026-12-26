import ObjectiveC.runtime

/// Stands in for the trackpad, which feels a cue only below a finger.
final class PressRecorder: NSObject, NSHapticFeedbackPerformer {
  var patterns: [NSHapticFeedbackManager.FeedbackPattern] = []
  func perform(
    _ pattern: NSHapticFeedbackManager.FeedbackPattern,
    performanceTime _: NSHapticFeedbackManager.PerformanceTime
  ) { patterns.append(pattern) }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    let recorder = PressRecorder()
    let performer = #selector(getter: NSHapticFeedbackManager.defaultPerformer)
    let answer: @convention(block) (AnyObject) -> AnyObject = { _ in recorder }
    method_setImplementation(
      class_getClassMethod(NSHapticFeedbackManager.self, performer)!,
      imp_implementationWithBlock(answer))
    window.alphaValue = 0
    window.makeKeyAndOrderFront(nil)
    let calm = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion

    func find(_ name: String) -> NSView? {
      host.testIds.first { $0.value == name }.flatMap { host.views[$0.key] }
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(label)") }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func view(_ name: String) -> NSView {
      until(name) { find(name)?.window != nil }
      return find(name)!
    }
    func count() -> String {
      host.testIds.first { $0.value == "count" }.flatMap { host.snapshot?.text($0.key) } ?? ""
    }
    func send(_ kind: NSEvent.EventType, _ target: NSView) {
      let window = target.window!
      if !window.isKeyWindow { window.becomeKey() }
      let middle = NSPoint(x: target.bounds.midX, y: target.bounds.midY)
      let event = NSEvent.mouseEvent(
        with: kind, location: target.convert(middle, to: nil), modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: kind == .leftMouseDown ? 1 : 0)!
      NSApp.postEvent(event, atStart: false)
      if let next = NSApp.nextEvent(
        matching: kind == .leftMouseDown ? .leftMouseDown : .leftMouseUp, until: .distantPast,
        inMode: .eventTracking, dequeue: true)
      {
        NSApp.sendEvent(next)
      }
    }
    func running(_ view: NSView, _ part: String) -> CABasicAnimation? {
      let layer =
        part == "background" ? (view as? SceneBoxView)?.fillLayer ?? view.layer : view.layer
      return layer?.animation(forKey: "exact.press.\(part)") as? CABasicAnimation
    }
    /// The value a held control keeps on screen, over a model that stays at rest.
    func held(_ view: NSView, _ part: String) -> Any? {
      running(view, part).flatMap { $0.isRemovedOnCompletion ? nil : $0.toValue }
    }
    /// The held size as a part of the size at rest, and how far the centre moved.
    func pose(_ view: NSView, _ centre: NSView) -> (width: CGFloat, shift: CGFloat)? {
      guard let layer = view.layer,
        let to = (held(view, "transform") as? NSValue)?.caTransform3DValue
      else { return nil }
      func place(_ point: CGPoint, _ pose: CATransform3D) -> CGPoint {
        let x = point.x - layer.bounds.minX - layer.bounds.width * layer.anchorPoint.x
        let y = point.y - layer.bounds.minY - layer.bounds.height * layer.anchorPoint.y
        return CGPoint(x: x, y: y).applying(CATransform3DGetAffineTransform(pose))
      }
      let middle = view.convert(
        CGPoint(x: centre.bounds.midX, y: centre.bounds.midY), from: centre)
      let (rest, now) = (place(middle, layer.transform), place(middle, to))
      return (to.m11 / layer.transform.m11, hypot(now.x - rest.x, now.y - rest.y))
    }
    func near(_ a: CGFloat?, _ b: CGFloat) -> Bool { a.map { abs($0 - b) < 0.001 } ?? false }

    // Every part of the look is held, and the shadow beside the control follows it.
    let card = view("card")
    let id = (card as! SceneBoxView).nodeId
    let shadows = appOuterShadowCarriers(host, id)
    guard !shadows.isEmpty else { fatalError("the card has no shadow beside it") }
    let size = card.frame
    send(.leftMouseDown, card)
    for part in [card] + shadows {
      guard let pose = pose(part, card), near(pose.width, 0.8), pose.shift < 0.01 else {
        fatalError("\(part) scales to \(String(describing: pose(part, card)))")
      }
      guard near(held(part, "opacity") as? CGFloat, 0.6), near(part.alphaValue, 0.8) else {
        fatalError("\(part) fades to \(String(describing: held(part, "opacity")))")
      }
    }
    guard let red = held(card, "background"),
      CFEqual(red as AnyObject, packedCGColor(0xff00_00ff)), card.frame == size
    else { fatalError("held background \(String(describing: held(card, "background")))") }
    guard near(running(card, "transform").map { CGFloat($0.duration) }, 0.12) else {
      fatalError("wrong duration")
    }
    send(.leftMouseUp, card)
    for part in ["transform", "opacity", "background"] {
      guard held(card, part) == nil, calm == (running(card, part) == nil) else {
        fatalError("\(part) after the release: \(String(describing: running(card, part)))")
      }
    }
    until("one press") { count() == "1 0" }

    // A revision while the button is down keeps the look and fits it to the new box.
    let kept = view("kept")
    let width = kept.frame.width
    send(.leftMouseDown, kept)
    until("the wider button") { kept.frame.width == width + 20 }
    guard let pose = pose(kept, kept), near(pose.width, 0.9), pose.shift < 0.01,
      near(held(kept, "opacity") as? CGFloat, 0.25),
      calm || near(running(kept, "opacity")?.fromValue as? CGFloat, 0.5)
    else { fatalError("the revision changed the look: \(String(describing: pose(kept, kept)))") }
    send(.leftMouseUp, kept)
    guard held(kept, "transform") == nil, held(kept, "opacity") == nil
    else { fatalError("the look stays after the release") }

    // A revision during the press gives the box a fill layer of its own.
    let round = view("round")
    send(.leftMouseDown, round)
    guard held(round, "background") != nil else { fatalError("the round button is not held") }
    until("a fill of its own") {
      round.displayIfNeeded()
      return (round as! SceneBoxView).fillLayer != nil
    }
    send(.leftMouseUp, round)
    guard round.layer?.animation(forKey: "exact.press.background") == nil
    else { fatalError("the box below the fill keeps the look") }

    // Another window takes the keyboard while the button is down.
    send(.leftMouseDown, card)
    guard held(card, "transform") != nil else { fatalError("the card is not held again") }
    window.resignKey()
    guard held(card, "transform") == nil
    else { fatalError("the look stays in a window that lost the keyboard") }
    send(.leftMouseUp, card)

    // A control that becomes disabled or goes away lets go of its look.
    let lock = view("lock")
    send(.leftMouseDown, lock)
    until("the disabled button") { (lock as! SceneControlView).isDisabled }
    guard running(lock, "transform") == nil else { fatalError("a disabled button looks pressed") }
    send(.leftMouseUp, lock)
    let gone = view("drop")
    send(.leftMouseDown, gone)
    let next = view("next")
    guard running(gone, "transform") == nil, running(next, "transform") == nil
    else { fatalError("a removed button leaves its look behind") }
    send(.leftMouseUp, next)

    // The innermost control decides about a cue, when the button goes down.
    func cues(_ name: String, _ expected: [NSHapticFeedbackManager.FeedbackPattern]) {
      recorder.patterns = []
      let target = view(name)
      send(.leftMouseDown, target)
      let down = recorder.patterns
      send(.leftMouseUp, target)
      guard down == expected, recorder.patterns == expected
      else { fatalError("\(name) played \(down), then \(recorder.patterns)") }
    }
    cues("card", [])
    cues("tick", [.alignment])
    cues("never", [])
    cues("words", [.generic])
    cues("plain", [])
    cues("name", [.alignment])
    // A press in the window of another session is not one here.
    let other = NSWindow(
      contentRect: window.frame, styleMask: .titled, backing: .buffered, defer: false)
    other.isReleasedWhenClosed = false
    other.alphaValue = 0
    let twin = SceneControlView(nodeId: (view("tick") as! SceneBoxView).nodeId)
    twin.frame = NSRect(x: 0, y: 0, width: 100, height: 30)
    other.contentView?.addSubview(twin)
    other.orderFront(nil)
    recorder.patterns = []
    send(.leftMouseDown, twin)
    send(.leftMouseUp, twin)
    guard recorder.patterns.isEmpty else { fatalError("a press in another window plays a cue") }
    other.close()

    send(.leftMouseDown, view("cheer"))
    guard recorder.patterns.isEmpty else { fatalError("the action ran before the release") }
    send(.leftMouseUp, view("cheer"))
    until("the cues of the action") { recorder.patterns.count == 3 }
    guard recorder.patterns == [.alignment, .levelChange, .generic]
    else { fatalError("the action played \(recorder.patterns)") }

    // A row that scrolls away gives its view to another row.
    let reused = card as! SceneControlView
    reused.setPressed(true)
    guard held(card, "transform") != nil else { fatalError("the card is not held") }
    reused.resetForRecycle(newId: id)
    host.press.refresh(host)
    guard running(card, "transform") == nil, running(card, "background") == nil
    else { fatalError("a reused view keeps a look") }
  }
}
