extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("wrong session owner")
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    var opened: [String] = []
    host.externalLinks.open = { url in
      precondition(find("again") != nil, "URL arrived before the scene")
      opened.append(url.absoluteString)
      return true
    }
    func until(_ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        window.layoutIfNeeded()
        precondition(Date() < deadline, "waiting for the scene or URL")
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    until { find("show") != nil }
    precondition(find("again") == nil)
    precondition(host.performAccessiblePress(find("show")!))
    until { opened.count >= 2 }
    precondition(host.performAccessiblePress(find("again")!))
    until { opened.count >= 3 }
    let expected = ["https://example.test/%E5%B1%B1", "mailto:inbox@example.test", "tel:1234"]
    precondition(opened == expected)

    func start(_ url: String) -> [(UInt32, UInt32)] {
      [(57, 0)] + url.unicodeScalars.map { (58, $0.value) }
    }
    let end: [(UInt32, UInt32)] = [(59, 0)]
    for text in [
      "//example.test", "file:///tmp", "data:,a", "javascript:void(0)", "app:foo",
      "https://example.test/a\nb", "",
    ] {
      host.applyMacHostCommands(start(text) + end)
    }
    let partial = start("https://example.test/")
    host.applyMacHostCommands(partial)
    host.applyMacHostCommands(end)
    host.applyMacHostCommands(partial + [(58, 0xD800)] + end)
    host.applyMacHostCommands(partial + [(0, 0)] + end)
    precondition(opened == expected)

    var installed = false
    var checks = 0
    var handoffs = 0
    host.externalLinks.queries.canOpen = { url in
      precondition(url.absoluteString == "reader://book/1")
      checks += 1
      return installed
    }
    host.externalLinks.handoff = { url, complete in
      precondition(url.absoluteString == "reader://book/1")
      handoffs += 1
      complete(installed)
    }
    func press(_ name: String) {
      precondition(host.performAccessiblePress(find(name)!))
    }
    func expect(_ value: String) {
      until { find("result").flatMap { host.snapshot?.text($0) } == value }
    }
    func returnToApp(_ available: Bool) {
      let center = NotificationCenter.default
      center.post(name: NSApplication.didResignActiveNotification, object: NSApp)
      installed = available
      center.post(name: NSApplication.didBecomeActiveNotification, object: NSApp)
    }
    press("check")
    expect("unavailable")
    host.externalLinks.queries.visibilityChanged(hidden: true)
    returnToApp(true)
    host.externalLinks.queries.visibilityChanged(hidden: false)
    precondition(checks == 1)
    returnToApp(true)
    expect("available")
    installed = false
    press("read")
    expect("failed")
    installed = true
    press("read")
    expect("opened")
    returnToApp(false)
    expect("unavailable")
    press("blocked")
    expect("failed")
    press("undeclared")
    expect("unavailable")
    returnToApp(true)
    precondition(checks == 3 && handoffs == 2 && opened == expected)
  }
}
