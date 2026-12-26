extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let windows = windowRegistryStorage as? MacWindowRegistry, macCoreOffMain == expectsWorker
    else { fatalError("missing app or wrong window owner") }
    var closed: [ObjectIdentifier] = []
    let watch = NotificationCenter.default.addObserver(
      forName: NSWindow.willCloseNotification, object: nil, queue: nil
    ) { note in
      if let window = note.object as? ExactWindow { closed.append(ObjectIdentifier(window)) }
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(20)
      while !ready() {
        if Date() > deadline {
          fatalError("waiting for \(label), \(windows.liveCount) windows, \(closed.count) closed")
        }
        window.layoutIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    func press(_ name: String, in view: SessionView) {
      var node: UInt32?
      until(name) {
        view.window?.layoutIfNeeded()
        node = view.testIds.first { $0.value == name }?.key
        return node.map { view.performAccessiblePress($0) } ?? false
      }
    }
    func another(_ id: UInt64) -> SessionView {
      press("another", in: host)
      until("window \(id)") { windows.findWindow(sessionId: id, targetId: nil) != nil }
      return windows.findWindow(sessionId: id, targetId: nil)!.sessionView!
    }
    func ends(_ view: SessionView, _ way: String) {
      let ending = ObjectIdentifier(view.window!)
      let count = closed.count
      press(way, in: view)
      until("\(way) to close its window") { closed.count > count && view.session == nil }
      guard closed.count == count + 1, closed.last == ending, windows.liveCount == 1,
        !host.retired, window.sheets.isEmpty
      else { fatalError("\(way) closed \(closed.count - count) windows") }
    }

    ends(another(2), "done-1")

    let asking = another(3)
    press("ask", in: asking)
    until("dialog") { appOpenDialogsCount(asking) > 0 }
    press("dismiss", in: asking)
    until("dialog to end") { appOpenDialogsCount(asking) == 0 }
    guard windows.liveCount == 2 else { fatalError("closing a dialog closed its window") }
    press("ask", in: asking)
    until("dialog again") { appOpenDialogsCount(asking) > 0 }
    ends(asking, "dialog-done")

    let presenting = another(4)
    press("present", in: presenting)
    until("modal page") { presenting.window?.attachedSheet != nil }
    ends(presenting, "sheet-done")

    guard applicationShouldTerminateAfterLastWindowClosed(NSApp) else {
      fatalError("the app would go on without a window")
    }
    press("done-0", in: host)
    until("last window") { host.retired && windows.liveCount == 0 }
    NotificationCenter.default.removeObserver(watch)
    print("Checked close() from a row, a dialog, a modal page and the last window")
  }
}
