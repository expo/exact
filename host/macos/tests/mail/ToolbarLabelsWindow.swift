extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView, let window else { fatalError("missing window") }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ step: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline {
          fatalError("waiting for \(step), mode \(String(describing: window.toolbar?.displayMode))")
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    func reported(_ mode: String) -> Bool {
      find("mode").flatMap { host.snapshot?.text($0) } == mode
    }
    until("commands") { window.toolbar?.items.count == 2 }
    let bar = window.toolbar!
    guard let command = (bar.delegate as? MacToolbarHost)?.items.first,
      let row: ExactSceneChromeItem = host.snapshot?.row(command.nodeId, .chromeitem),
      row.flags >> 26 & 3 == 1
    else { fatalError("missing initial display mode") }
    let restored = CommandLine.arguments.contains("--restored")
    guard bar.allowsUserCustomization, bar.displayMode == (restored ? .iconOnly : .iconAndLabel)
    else { fatalError("unexpected initial mode \(bar.displayMode.rawValue)") }
    until("initial report") { reported(restored ? "icons" : "both") }
    let other = NSWindow(
      contentRect: window.frame, styleMask: [.titled], backing: .buffered, defer: false)
    let owner = MacToolbarHost(identifier: "other", host: host)
    let separate = MacSavedToolbar(identifier: "exact.window.library", flags: 2 << 26)
    owner.toolbar = separate
    owner.sync(items: (bar.delegate as! MacToolbarHost).items, showBack: false)
    other.toolbar = separate
    defer { other.toolbar = nil }
    if restored {
      guard separate.displayMode == .labelOnly else { fatalError("lost library preference") }
      return
    }
    guard separate.displayMode == .iconOnly else { fatalError("ignored library default") }
    separate.displayMode = .labelOnly
    func toggle(_ status: String) {
      guard host.performAccessiblePress(find("toggle")!) else { fatalError("toggle refused") }
      until(status) { find("status").flatMap { host.snapshot?.text($0) } == status }
    }
    toggle("paused")
    bar.displayMode = .iconOnly
    var drained = false
    DispatchQueue.main.async { drained = true }
    until("mode notification") { drained }
    toggle("active")
    until("icons") { reported("icons") }
    guard host.performAccessiblePress(find("next")!) else { fatalError("detail refused") }
    until("Back") { window.toolbar?.items.first?.itemIdentifier == MacToolbarHost.backId }
    let page = window.toolbar!
    guard page.displayMode == .iconOnly else { fatalError("lost choice") }
    page.displayMode = .labelOnly
    until("labels") { reported("labels") }
    page.displayMode = .iconOnly
    until("icons again") { reported("icons") }
    guard separate.displayMode == .labelOnly else { fatalError("shared preferences across ids") }
  }
}
