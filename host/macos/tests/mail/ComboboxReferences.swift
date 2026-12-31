extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func find(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func view(_ name: String) -> NSView { host.views[find(name)]! }
    func field(_ name: String) -> NSAccessibilityProtocol {
      NSAccessibility.unignoredDescendant(of: view(name)) as! NSAccessibilityProtocol
    }
    var failures: [String] = []
    func wait(_ reason: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(5)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(reason): \(failures)") }
        _ = RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    func press(_ name: String, dialogs: Int) {
      precondition(host.performAccessiblePress(find(name)))
      wait(name) { appOpenDialogsCount(host) == dialogs }
      var settled = false
      DispatchQueue.main.async { settled = true }
      wait("main queue") { settled }
    }
    func expect(_ name: String, _ list: String, _ option: String) {
      let box = field(name)
      if box.accessibilityLinkedUIElements()?.first as? NSView !== view(list)
        || box.accessibilitySharedFocusElements()?.first as? NSView !== view(option)
        || view(list).accessibilitySelectedChildren()?.first as? NSView !== view(option)
      {
        failures.append("\(name) should link to \(list) and select \(option)")
      }
    }
    wait("mount") { host.testIds.values.contains("open") }
    let folder = stringBytes {
      exact_snapshot_combo_reference(host.snapshot!.raw, find("folder"), $0)
    }
    if !folder.isEmpty { failures.append("native select published \(folder.debugDescription)") }
    if field("hidden").accessibilityLinkedUIElements()?.first != nil {
      failures.append("closed dialog linked to the page list")
    }
    expect("fruit", "options", "apple")
    expect("colour", "colours", "blue")
    press("open", dialogs: 1)
    expect("command", "commands", "save")
    let revision = host.snapshot!.header.revision
    press("save", dialogs: 1)
    wait("rename") { host.snapshot!.header.revision != revision }
    expect("command", "commands", "save")
    press("close", dialogs: 0)
    if field("command").accessibilityLinkedUIElements()?.first != nil
      || field("command").accessibilitySharedFocusElements()?.first != nil
    {
      failures.append("dismissed palette kept its list")
    }
    if !failures.isEmpty { fatalError(failures.joined(separator: "\n")) }
    window.orderOut(nil)
  }
}
