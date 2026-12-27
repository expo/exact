// AppKit's tracking loop waits for hardware input. Replay the clip movement and
// notifications on the view that received the routed event.
class ReplayScrollView: NSScrollView {
  override func scrollWheel(with event: NSEvent) {
    let center = NotificationCenter.default
    if event.phase == .began {
      center.post(name: NSScrollView.willStartLiveScrollNotification, object: self)
    }
    if event.scrollingDeltaY != 0 {
      var point = contentView.scrollPosition
      point.y -= event.scrollingDeltaY
      contentView.scrollToPosition(point)
      center.post(name: NSScrollView.didLiveScrollNotification, object: self)
    }
    if event.momentumPhase == .ended || event.phase == .cancelled {
      center.post(name: NSScrollView.didEndLiveScrollNotification, object: self)
    }
  }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong owner")
    }
    window.layoutIfNeeded()
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func status() -> String { id("status").flatMap { host.snapshot?.text($0) } ?? "missing" }
    func awaitStatus(_ expected: String, when ready: () -> Bool = { true }) {
      let deadline = Date().addingTimeInterval(4)
      while !ready() || status() != expected {
        if Date() > deadline { fatalError("expected \(expected), saw \(status())") }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    awaitStatus("0/0/0/0/visible")
    let outer = host.views[id("outer")!] as! SceneScrollView
    let inner = host.views[id("inner")!] as! SceneScrollView
    precondition(host.performAccessiblePress(id("button")!))
    awaitStatus("0/0/0/0/visible") { outer.mainAxis().offset > 10 }
    let destination = outer.mainAxis().position
    outer.revealPosition(.zero)
    host.flushMacScrollReports()

    func wheel(
      _ view: SceneScrollView, _ phase: CGScrollPhase?, _ delta: Int32,
      _ momentum: CGMomentumScrollPhase = .none
    ) {
      let raw = CGEvent(
        scrollWheelEvent2Source: nil, units: phase == nil && momentum == .none ? .line : .pixel,
        wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0)!
      raw.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase?.rawValue ?? 0))
      raw.setIntegerValueField(.scrollWheelEventMomentumPhase, value: Int64(momentum.rawValue))
      view.scrollWheel(with: NSEvent(cgEvent: raw)!)
    }
    wheel(inner, .began, 0)
    wheel(inner, .changed, -32)
    wheel(inner, .cancelled, 0)
    awaitStatus("0/0/0/1/visible") { !inner.isLiveScrolling }
    inner.revealPosition(CGPoint(x: 0, y: inner.contentView.scrollRange.height))
    wheel(inner, .began, 0)
    wheel(inner, .changed, -Int32(destination.y))
    precondition(outer.mainAxis().position == destination)
    wheel(inner, .ended, 0)
    wheel(inner, nil, 0, .begin)
    awaitStatus("1/1/1/1/hidden")
    wheel(inner, nil, 0, .end)
    awaitStatus("1/1/1/1/hidden") { !outer.isLiveScrolling }
    wheel(outer, nil, 1)
    wheel(outer, nil, 1)
    awaitStatus("2/2/1/1/hidden") { !outer.isLiveScrolling }

    let center = NotificationCenter.default
    center.post(name: NSScrollView.willStartLiveScrollNotification, object: outer)
    outer.contentView.scrollToPosition(CGPoint(x: 0, y: 24))
    awaitStatus("3/2/1/1/hidden")
    center.post(name: NSScrollView.didEndLiveScrollNotification, object: outer)
    awaitStatus("3/3/1/1/hidden")

    let snap = host.views[id("snap")!] as! SceneScrollView
    center.post(name: NSScrollView.willStartLiveScrollNotification, object: snap)
    snap.contentView.scrollToPosition(CGPoint(x: 0, y: 63))
    center.post(name: NSScrollView.didEndLiveScrollNotification, object: snap)
    awaitStatus("3/4/2/1/hidden") { !snap.isLiveScrolling && snap.mainAxis().offset == 80 }

    let key = String(NSEvent.SpecialKey.pageUp.unicodeScalar)
    inner.flippedDoc.keyDown(
      with: NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, characters: key, charactersIgnoringModifiers: key, isARepeat: false,
        keyCode: 116)!)
    awaitStatus("3/4/2/2/hidden")
  }
}
