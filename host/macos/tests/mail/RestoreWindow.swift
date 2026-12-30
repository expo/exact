extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    precondition(macCoreOffMain == expectsWorker)
    var registry: MacWindowRegistry { windowRegistryStorage as! MacWindowRegistry }
    func wait<T>(_ read: () -> T?) -> T {
      let deadline = Date().addingTimeInterval(10)
      while Date() < deadline {
        if let value = read() { return value }
        _ = RunLoop.main.run(mode: .default, before: deadline)
      }
      fatalError("Window did not settle")
    }
    func press(_ view: SessionView, _ name: String) {
      let id = wait { view.testIds.first { $0.value == name }?.key }
      precondition(view.performAccessiblePress(id))
    }
    func check(_ win: ExactWindow, _ expected: String) {
      let view = win.sessionView!
      let _: Bool = wait {
        win.layoutIfNeeded()
        guard let id = view.testIds.first(where: { $0.value == "value" })?.key else { return nil }
        return view.snapshot?.text(id) == expected ? true : nil
      }
    }
    func fresh(_ id: UInt64) -> ExactWindow {
      press(sessionView!, "new")
      let win = wait { registry.findWindow(sessionId: id, targetId: nil) }
      check(win, "Selected  open")
      return win
    }
    func file(_ id: Int) -> URL { URL(fileURLWithPath: "window-\(id)") }
    if CommandLine.arguments.contains("--decode") {
      applicationWillFinishLaunching(
        Notification(name: NSApplication.willFinishLaunchingNotification))
      precondition(!started)
      let bad = CommandLine.arguments.contains("--bad")
      var opened: [Int: ExactWindow] = [:]
      let link = CommandLine.arguments.contains("--link")
      for id in [3, 2, 1] {
        var coder = try! NSKeyedUnarchiver(forReadingFrom: Data(contentsOf: file(id)))
        let name = coder.decodeObject(of: NSString.self, forKey: "id")! as String
        let type = coder.decodeObject(of: NSString.self, forKey: "class")! as String
        let restore = NSClassFromString(type) as! NSWindowRestoration.Type
        if bad && id == 2 {
          let truncated = NSKeyedArchiver(requiringSecureCoding: true)
          truncated.encode(Data("EXWS1 0 ".utf8), forKey: "exact.window")
          coder = try! NSKeyedUnarchiver(forReadingFrom: truncated.encodedData)
        }
        restore.restoreWindow(withIdentifier: .init(name), state: coder) { win, error in
          precondition(error == nil)
          opened[id] = win as? ExactWindow
        }
      }
      if link { startIfNeeded(at: "/") }
      applicationDidFinishLaunching(
        Notification(name: NSApplication.didFinishLaunchingNotification))
      for id in [3, 2, 1] {
        let win = wait { opened[id] }
        let defaults = (link && id == 1) || (bad && id == 2)
        check(win, defaults ? "Selected  open" : id == 3 ? "Selected B open" : "Selected A closed")
      }
      let last = fresh(4)
      if expectsWorker {
        press(last.sessionView!, "second")
        var finished = false
        precondition(saveMacWindows(self) { finished = true })
        let _: Bool = wait { finished ? true : nil }
        let record = MacWindowRecord.state(last).saved!
        precondition(record.range(of: Data(#"selection="B""#.utf8)) != nil)
      }
      precondition(registry.liveCount == 4)
    } else {
      startIfNeeded()
      for (id, win) in [(1, window!), (2, fresh(2)), (3, fresh(3))] {
        press(win.sessionView!, id == 3 ? "second" : "first")
        check(win, id == 3 ? "Selected B open" : "Selected A closed")
        precondition(win.isRestorable && win.restorationClass != nil, "window cannot return")
        let coder = NSKeyedArchiver(requiringSecureCoding: true)
        coder.encode(NSStringFromClass(win.restorationClass!), forKey: "class")
        coder.encode(win.identifier!.rawValue, forKey: "id")
        let queue = OperationQueue()
        win.encodeRestorableState(with: coder, backgroundQueue: queue)
        queue.waitUntilAllOperationsAreFinished()
        try! coder.encodedData.write(to: file(id))
      }
    }
  }
}
