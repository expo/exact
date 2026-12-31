extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing offscreen window or wrong engine owner")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func wait(_ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        precondition(Date() < deadline, "scroll position did not arrive")
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    wait { id("pane") != nil && id("down") != nil }
    let clip = (host.views[id("pane")!] as! SceneScrollView).contentView
    precondition(clip.scrollPosition == CGPoint(x: 30, y: 50))
    clip.scrollToPosition(CGPoint(x: 120, y: 160))
    precondition(host.performAccessiblePress(id("down")!))
    var intermediate = false
    wait {
      let point = clip.scrollPosition
      precondition(point.x == 120)
      if point.y > 160 && point.y < 430 { intermediate = true }
      return point.y == 430
    }
    precondition(intermediate || NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
  }
}
