extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    precondition(macCoreOffMain == expectsWorker)
    func node(_ id: String) -> UInt32? { host.testIds.first { $0.value == id }?.key }
    func expect(_ trace: String) {
      let deadline = Date().addingTimeInterval(10)
      var label = ""
      repeat {
        window.layoutIfNeeded()
        label = node("report").flatMap { host.snapshot?.text($0) } ?? ""
        if label == "Events\(trace)" { return }
        RunLoop.main.run(mode: .default, before: deadline)
      } while Date() < deadline
      fatalError("expected Events\(trace), got \(label) \(host.sessionError())")
    }

    expect("")
    let notes = host.views[node("notes")!] as! SceneScrollView
    let page = host.views[node("page")!] as! SceneScrollView
    let center = NotificationCenter.default
    center.post(name: NSScrollView.willStartLiveScrollNotification, object: notes)
    notes.contentView.scrollToPosition(CGPoint(x: 0, y: 32))
    center.post(name: NSScrollView.didEndLiveScrollNotification, object: notes)
    expect("NM")

    precondition(host.performAccessiblePress(node("more")!))
    expect("NMM")
    center.post(name: NSScrollView.willStartLiveScrollNotification, object: page)
    expect("NMMP")
    page.contentView.scrollToPosition(.zero)
    center.post(name: NSScrollView.didEndLiveScrollNotification, object: page)
    expect("NMMPM")
  }
}
