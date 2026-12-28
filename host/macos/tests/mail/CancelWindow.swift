extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    defer { window.orderOut(nil) }

    func until(_ condition: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !condition() {
        precondition(Date() < deadline, "selection did not settle")
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func row() -> NSView? {
      host.testIds.first { $0.value == "row" }.flatMap { host.views[$0.key] }
    }
    until { row()?.accessibilityLabel() == "Selected 0" }
    let cancel = #selector(NSView.accessibilityPerformCancel)
    precondition(row()?.isAccessibilitySelectorAllowed(cancel) == true)
    let focus = window.firstResponder
    precondition(row()?.accessibilityPerformCancel() == true)
    until { row()?.accessibilityLabel() == "Selected 1" }
    precondition(window.firstResponder === focus)
    precondition(row()?.isAccessibilitySelectorAllowed(cancel) == false)
    precondition(!host.accessibilityPerformCancel())
    precondition(row()?.accessibilityPerformCancel() == false)
  }
}
