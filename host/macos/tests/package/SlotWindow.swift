import ExactAppModules

private final class SlotWake {
  let entered = DispatchSemaphore(value: 0)
  let resume = DispatchSemaphore(value: 0)
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("Missing card window") }
    func node(_ label: String) -> UInt32? {
      host.views.keys.first { host.snapshot?.name($0) == label }
    }
    func press(_ name: String) {
      precondition(host.performAccessiblePress(node(name)!))
    }
    func wait(_ message: String, _ ready: () -> Bool) {
      let end = Date().addingTimeInterval(10)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        if Date() > end { fatalError(message) }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func child(_ name: String) -> NSView? { node(name).flatMap { host.views[$0] } }
    wait("Initial fit") { child("One")?.frame.size == CGSize(width: 260, height: 104) }
    let inside = child("Inside")!
    let slot = inside.superview!
    guard let container = slot.superview as? SceneNativeViewContainer else {
      fatalError("Missing fallback slot")
    }
    precondition(slot.window === window)
    let point = inside.convert(CGPoint(x: 10, y: 10), to: container.superview)
    precondition(container.hitTest(point)?.isDescendant(of: inside) == true)
    precondition(slot.frame == CGRect(x: 10, y: 0, width: 290, height: 56))
    precondition(inside.frame == CGRect(x: 6, y: 6, width: 278, height: 44))
    func checkOrder(_ names: [String]) {
      host.rebuildKeyViewLoopIfNeeded()
      for (from, to) in zip(names, names.dropFirst()) {
        precondition(child(from)?.nextKeyView === child(to), "Tab from \(from) to \(to)")
      }
    }
    checkOrder(["One", "Two", "Inside", "Resize"])

    // Hold a worker publication while repeated reports fill its input queue.
    let session = host.session!
    let wake = SlotWake()
    exact_worker_set_wake(
      session, Unmanaged.passRetained(wake).toOpaque(),
      { raw in
        guard !Thread.isMainThread else { return }
        let wake = Unmanaged<SlotWake>.fromOpaque(raw!).takeUnretainedValue()
        wake.entered.signal()
        precondition(wake.resume.wait(timeout: .now() + 10) == .success)
      }, { raw in Unmanaged<SlotWake>.fromOpaque(raw!).release() })
    let snapshot = host.snapshot!
    let root = snapshot.node(UInt32(snapshot.parent(node("Inside")!)))!
    let owner = ExactContentOwnerId(node: root.node, generation: root.generation)
    var sample = ExactOwnerSample()
    sample.width = 240
    sample.height = 56
    sample.cover = 1
    func send() -> Int32 { exact_session_update_owner(session, owner, &sample) }
    precondition(send() == 1)
    precondition(wake.entered.wait(timeout: .now() + 10) == .success)
    host.take()
    while send() == 1 {}
    precondition(send() == -2)
    func fit(_ width: CGFloat) {
      _ = (slot as! ExactSlotView).sizeThatFits(CGSize(width: width, height: 0))
    }
    fit(200)
    wait("Full queue") { !host.nativeViewWorkPending }
    fit(180)
    precondition(!host.nativeViewWorkPending, "Retry must wait for the drain")
    WorkerSessionHost.attach(to: host, session: session)
    wake.resume.signal()
    wait("Latest width after drain") { inside.frame.width == 158 }

    let first = child("One")!.superview!
    let second = child("Two")!.superview!
    let card = first.superview!
    precondition(first.window === window && first.frame.minY < second.frame.minY)
    guard let instance = (card.superview as? SceneNativeViewContainer)?.instance else {
      fatalError("Missing mounted card")
    }
    func grows(from height: CGFloat) -> Bool {
      let old = CGSize(width: 300, height: height)
      let next = CGSize(width: 300, height: height + 1)
      return acceptsSlotHeight(instance, next, old, "glass-card")
    }
    precondition(grows(from: 260) && !grows(from: 261))
    press("One")
    wait("Press") { card.accessibilityLabel() == "Total 1" }
    precondition(grows(from: 260), "New props must start a fresh fit")
    press("Resize")
    wait("Resize") {
      child("Two")?.frame.width == 160 && child("One")?.frame.width == 160
        && first.frame.height == 64 && second.frame.minY == first.frame.maxY
    }
    wait("Delayed placement") {
      inside.superview === slot && slot.frame.origin == CGPoint(x: 20, y: 20)
        && inside.frame == CGRect(x: 6, y: 6, width: 238, height: 44)
    }
    press("Swap")
    wait("Order") { first.frame.minY > second.frame.minY }
    precondition(first === child("One")?.superview && second === child("Two")?.superview)
    checkOrder(["Two", "One", "Inside", "Resize"])
    press("Two")
    wait("Reordered press") { card.accessibilityLabel() == "Total 2" }
    press("Remove")
    wait("Unmount") { first.superview == nil && second.superview == nil && node("Two") == nil }
  }
}
