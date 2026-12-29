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
    press("Swap")
    wait("Order") { first.frame.minY > second.frame.minY }
    precondition(first === child("One")?.superview && second === child("Two")?.superview)
    press("Two")
    wait("Reordered press") { card.accessibilityLabel() == "Total 2" }
    press("Remove")
    wait("Unmount") { first.superview == nil && second.superview == nil && node("Two") == nil }
  }
}
