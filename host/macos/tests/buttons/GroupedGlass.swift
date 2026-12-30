extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard #available(macOS 26, *) else { return }
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func view(_ name: String) -> NSView {
      guard let id = host.testIds.first(where: { $0.value == name })?.key,
        let view = mountedMacView(host, id)
      else { fatalError("missing \(name)") }
      return view
    }
    let label = view("label")
    let button = view("action")
    for step in 0...2 {
      window.layoutIfNeeded()
      for child in [label, button] {
        let box = view(child === label ? "first" : "second")
        let grouped = step != 1
        guard child.isDescendant(of: box) else { fatalError("lost child at step \(step)") }
        if grouped {
          guard let glass = box.subviews.first?.subviews.first as? NSGlassEffectView,
            let content = glass.contentView, child.isDescendant(of: content),
            content.frame.size == box.bounds.size
          else { fatalError("content outside grouped glass at step \(step)") }
        } else {
          precondition(child.superview === box, "stale glass content at step \(step)")
        }
      }
      let center = NSPoint(x: button.bounds.midX, y: button.bounds.midY)
      precondition(host.contentHit(at: button.convert(center, to: nil)) === button)
      if step < 2 { precondition(button.accessibilityPerformPress()) }
    }
  }
}
