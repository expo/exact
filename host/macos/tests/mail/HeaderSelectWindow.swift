extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong owner")
    }
    func button() -> NSPopUpButton? {
      window.toolbar?.items.compactMap { $0.view as? NSPopUpButton }.first
    }
    func wait(_ step: String, until ready: () -> Bool) {
      let end = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > end {
          fatalError("\(step), toolbar \(window.toolbar?.items.map(\.label) ?? [])")
        }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    wait("select") { button()?.window === window }
    guard let popup = button(), popup.titleOfSelectedItem == "System",
      popup.accessibilityLabel() == "Appearance", popup.item(at: 1)?.isEnabled == false,
      let mode = host.testIds.first(where: { $0.value == "mode" })?.key,
      let reset = host.testIds.first(where: { $0.value == "reset" })?.key
    else { fatalError("initial option, name or disabled state") }
    popup.selectItem(at: 2)
    guard popup.sendAction(popup.action, to: popup.target) else { fatalError("choose Dark") }
    wait("change") {
      host.snapshot?.text(mode) == "dark" && button()?.titleOfSelectedItem == "Dark"
    }
    guard host.performAccessiblePress(reset) else { fatalError("press Reset") }
    wait("external write") {
      button()?.titleOfSelectedItem == "System" && button()?.isEnabled == true
    }
    guard host.performAccessiblePress(reset) else { fatalError("disable select") }
    wait("disabled") { button()?.isEnabled == false }
  }
}
