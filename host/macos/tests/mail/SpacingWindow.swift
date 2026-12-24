extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func find(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func verify(_ zoom: CGFloat) {
      let scale = window.backingScaleFactor * zoom
      // SwiftUI's texts are 16 and 13 points high, whatever the display.
      let distances = scale == 1 ? 4.742 + 2 + 6.731 : 4.742 + 1.5 + 6.231
      let deadline = Date().addingTimeInterval(5)
      while true {
        let apart = host.snapshot.map {
          $0.node(find("button"))!.frame.minY - $0.node(find("image"))!.frame.maxY
        }
        if host.textScale == scale, let apart, abs(apart - (distances + 16 + 13)) < 0.1 { return }
        if Date() > deadline {
          fatalError("scale \(host.textScale) of \(scale): \(String(describing: apart))")
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    verify(1)
    precondition(host.performAccessiblePress(find("button")))
    verify(2)
  }
}
