extension NSAccessibility {
  @MainActor static func post(
    element: NSWindow, notification: NSAccessibility.Notification,
    userInfo: [NSAccessibility.NotificationUserInfoKey: Any]
  ) {
    guard notification == .layoutChanged, let elements = userInfo[.uiElements] as? [Any],
      elements.count == 1
    else { return }
    element.suggestedRow = elements.first as AnyObject?
  }
}

extension NSWindow {
  fileprivate var suggestedRow: AnyObject? {
    get {
      objc_getAssociatedObject(self, unsafeBitCast(NSWindow.self, to: UnsafeRawPointer.self))
        as AnyObject?
    }
    set {
      objc_setAssociatedObject(
        self, unsafeBitCast(NSWindow.self, to: UnsafeRawPointer.self), newValue,
        .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong engine")
    }
    func check(_ condition: Bool, _ message: String = #function) {
      guard condition else {
        FileHandle.standardError.write(Data("\(message)\n".utf8))
        fatalError(message)
      }
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > deadline { check(false, "waiting for \(label)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func element(_ key: String) -> NSAccessibilityProtocol {
      guard let label = find("label-\(key)"), let view = host.views[label] else {
        check(false, "missing label for \(key)")
        fatalError()
      }
      return NSAccessibility.unignoredDescendant(of: view) as! NSAccessibilityProtocol
    }
    func actions(_ key: String) -> [NSAccessibilityCustomAction] {
      element(key).accessibilityCustomActions() ?? []
    }
    func invoke(_ key: String, _ name: String) {
      let names = actions(key).map(\.name)
      check(names == ["Archive", "Delete", "Save"], "\(key) offers \(names)")
      check(actions(key).first { $0.name == name }?.handler?() == true, name)
    }
    let dialogs = MacDialogHost(background: false)
    dialogs.host = host
    host.dialogHostStorage = dialogs
    until("the rows") { find("label-D") != nil }
    _ = NSApp.nextEvent(matching: .any, until: nil, inMode: .default, dequeue: false)
    invoke("D", "Save")
    until("D alone") { host.snapshot?.text(find("saved")!) == "Archived [D]" }
    invoke("B", "Archive")
    until("the selection") { host.snapshot?.text(find("saved")!) == "Archived [A,B,C]" }
    check(host.performAccessiblePress(find("clear")!))
    let stale = actions("B").first { $0.name == "Delete" }!
    for (i, item) in [("B", "Cancel", "B"), ("B", "Delete", "C"), ("D", "Delete", "C")].enumerated()
    {
      let (key, answer, next) = item
      window.suggestedRow = nil
      invoke(key, "Delete")
      until("one confirmation") {
        dialogs.openAlerts[find("confirm")!]?.alert?.window.sheetParent === window
      }
      let alert = dialogs.openAlerts[find("confirm")!]!.alert!
      check(
        dialogs.openAlerts.count == 1 && alert.messageText == "Delete \(key)?", alert.messageText)
      check(alert.informativeText == "Request \(i + 1)", alert.informativeText)
      alert.buttons.first { $0.title == answer }!.performClick(nil)
      until("focus on \(next)") {
        dialogs.openAlerts.isEmpty && window.suggestedRow === element(next)
      }
      if answer == "Delete" { check(find("label-\(key)") == nil) }
    }
    check(stale.handler?() == false)
    check(host.performAccessiblePress(find("lock")!))
    until("disabled actions removed") { actions("C").isEmpty }
  }
}
