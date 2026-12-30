#if TEST_WORKER_ENGINE
  func exportForTest(
    _ raw: UnsafeMutableRawPointer, _ context: UnsafeMutableRawPointer,
    _ receive: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void
  ) {
    if CommandLine.arguments.contains("--empty") {
      receive(context, nil, 0)
    } else {
      exact_worker_export_window(raw, context, receive)
    }
  }
#endif

final class ReviewApplication: NSApplication {
  var deferReview = false
  var review: ((Bool) -> Void)?
  var services: NSApplication.TerminateReply = .terminateNow
  var replies: [Bool] = []
  var observe: () -> Void = {}
  override func reply(toApplicationShouldTerminate approved: Bool) {
    observe()
    replies.append(approved)
  }
}

extension ExactMacAppDelegate {
  @MainActor var reviewApp: ReviewApplication { NSApp as! ReviewApplication }

  @MainActor func reviewForTest(_ completion: @escaping @MainActor (Bool) -> Void)
    -> NSApplication.TerminateReply
  {
    guard reviewApp.deferReview else { return .terminateNow }
    reviewApp.review = completion
    return .terminateLater
  }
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
      let refused = CommandLine.arguments.contains("--refused")
      let full = CommandLine.arguments.contains("--full")
      let missing = CommandLine.arguments.contains("--missing")
      let secondaryOnly = CommandLine.arguments.contains("--secondaries")
      let ids = missing ? [2] : secondaryOnly ? [3, 2] : [3, 2, 1]
      for id in ids {
        var coder = try! NSKeyedUnarchiver(forReadingFrom: Data(contentsOf: file(id)))
        let name = coder.decodeObject(of: NSString.self, forKey: "id")! as String
        let type = coder.decodeObject(of: NSString.self, forKey: "class")! as String
        let restore = NSClassFromString(type) as! NSWindowRestoration.Type
        if (bad || refused) && id == 2 {
          let truncated = NSKeyedArchiver(requiringSecureCoding: true)
          var invalid = Data("EXWS1 0 ".utf8)
          if refused {
            invalid = coder.decodeObject(of: NSData.self, forKey: "exact.window")! as Data
            invalid[invalid.range(of: Data("selection=".utf8))!.lowerBound] = 0x58
          }
          truncated.encode(invalid, forKey: "exact.window")
          coder = try! NSKeyedUnarchiver(forReadingFrom: truncated.encodedData)
        }
        var completed = false
        restore.restoreWindow(withIdentifier: .init(name), state: coder) { win, error in
          completed = true
          precondition(error == nil)
          opened[id] = win as? ExactWindow
        }
        precondition(completed, "AppKit is still waiting for a window")
      }
      if link { startIfNeeded(at: "/") }
      applicationDidFinishLaunching(
        Notification(name: NSApplication.didFinishLaunchingNotification))
      if missing {
        precondition(!macosHasMultiWindow)
        precondition(opened.isEmpty && sessionView != nil, "missing first window")
        check(window!, "Selected  open")
        return
      }
      for id in ids {
        let win = wait { opened[id] }
        let defaults = (link && id == 1) || ((bad || refused) && id == 2) || full
        check(win, defaults ? "Selected  open" : id == 3 ? "Selected B open" : "Selected A closed")
      }
      if secondaryOnly {
        precondition(sessionView == nil && registry.liveCount == 2)
        return
      }
      if full || refused || bad || link { return }
      let large = CommandLine.arguments.contains("--large")
      if large || CommandLine.arguments.contains("--empty") {
        let win = opened[2]!
        if large { press(win.sessionView!, "large") }
        let coder = NSKeyedArchiver(requiringSecureCoding: true)
        let queue = OperationQueue()
        win.encodeRestorableState(with: coder, backgroundQueue: queue)
        queue.waitUntilAllOperationsAreFinished()
        let decoded = try! NSKeyedUnarchiver(forReadingFrom: coder.encodedData)
        precondition(!decoded.containsValue(forKey: "exact.window"))
        return
      }
      let last = fresh(4)
      precondition(registry.liveCount == 4)
      let other = registry.openAuxiliaryWindow(
        planData: planData, url: "/", title: "Library", size: ExactWindow.openingRect.size,
        reuse: false, epoch: exact_app_auth_epoch(appHandle!), present: false)
      precondition(other.isRestorable)
      let record = MacWindowRecord.state(last)
      let app = reviewApp
      app.deferReview = true
      precondition(applicationShouldTerminate(app) == .terminateLater)
      app.review!(false)
      precondition(app.replies == [false] && record.saved == nil)
      app.replies.removeAll()
      app.deferReview = false
      if expectsWorker {
        func captured(_ choice: String) -> Bool {
          record.saved?.range(of: Data("selection=\"\(choice)\"".utf8)) != nil
        }
        press(last.sessionView!, "second")
        app.observe = { precondition(captured("B"), "reply preceded capture") }
        app.services = .terminateCancel
        precondition(
          applicationShouldTerminate(app) == .terminateLater, "worker quit skipped capture")
        let _: Bool = wait { app.replies.first }
        precondition(app.replies == [false])
        press(last.sessionView!, "first")
        check(last, "Selected A closed")
        precondition(record.saved == nil, "stale quit record")
        app.replies.removeAll()
        app.deferReview = true
        app.observe = {
          precondition(captured("B") && record.saved!.range(of: Data("collapsed=true".utf8)) != nil)
        }
        app.services = .terminateNow
        precondition(applicationShouldTerminate(app) == .terminateLater)
        precondition(record.saved == nil && app.replies.isEmpty)
        press(last.sessionView!, "second")
        app.review!(true)
        let _: Bool = wait { app.replies.first }
        precondition(app.replies == [true])
        app.observe = {}
      } else {
        precondition(applicationShouldTerminate(app) == .terminateNow)
        app.deferReview = true
        precondition(applicationShouldTerminate(app) == .terminateLater)
        app.review!(true)
        precondition(app.replies == [true])
      }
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
