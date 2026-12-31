extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing primary window") }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(20)
      while !ready() {
        precondition(Date() < deadline, label)
        window.layoutIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    func press(_ name: String) {
      until(name) {
        guard let id = host.testIds.first(where: { $0.value == name })?.key else { return false }
        return host.performAccessiblePress(id)
      }
    }
    until("first frame") { host.firstFrameTime != nil }
    window.performClose(nil)
    precondition(!host.retired)
    press("stay")
    var replies: [Bool] = []
    for approve in [false, true] {
      let count = replies.count
      precondition(reviewMacQuit { replies.append($0) } == .terminateLater)
      press(approve ? "finish" : "stay")
      let deadline = Date().addingTimeInterval(10)
      while replies.count == count {
        precondition(Date() < deadline, "missing quit reply")
        _ = RunLoop.main.run(mode: .modalPanel, before: deadline)
      }
      precondition(replies.count == count + 1 && replies.last == approve && !host.retired)
    }
    press("save")
    precondition(applicationShouldTerminate(NSApp) == .terminateNow)
    window.performClose(nil)
    until("clean close") { host.retired }
  }
}
