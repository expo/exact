import AppKit
import CoreSpotlight
import os

/// A release build traps without the message of a failed precondition.
private func check(_ holds: Bool, _ message: @autoclosure () -> String = "", line: Int = #line) {
  if !holds { fatalError("line \(line): \(message())") }
}

/// Writes each item into the folder `INDEX` and refuses while the file `INDEX.refuses` exists.
/// AppKit has items of its own in the app's index, which stay out of the folder.
private final class IndexDouble: NSObject {
  static var folder: URL { URL(fileURLWithPath: ProcessInfo.processInfo.environment["INDEX"]!) }
  private struct State {
    var calls = 0
    var hold = false
    var held: ((Error?) -> Void)?
    var acknowledged = false
  }
  private static let state = OSAllocatedUnfairLock(uncheckedState: State())
  static var calls: Int { state.withLockUnchecked { $0.calls } }

  static func acknowledge() { state.withLockUnchecked { $0.acknowledged = true } }
  static var acknowledged: Bool { state.withLockUnchecked { $0.acknowledged } }

  static func suspendNext() { state.withLockUnchecked { $0.hold = true } }

  @MainActor static func interrupt() async {
    await DoubleLaunch.until("suspended send") { state.withLockUnchecked { $0.held != nil } }
    let actor = CSSearchableIndex.default().indexDelegate as! CollectionIndex
    await actor.reindex {
      check(items["é"] == "East", "early acknowledgement")
      state.withLockUnchecked { $0.acknowledged = true }
    }
    let resume = state.withLockUnchecked { state in
      defer { state.held = nil }
      return state.held!
    }
    resume(CSIndexError(.remoteConnectionError))
    await DoubleLaunch.until("reindex") { state.withLockUnchecked { $0.acknowledged } }
  }

  static func answer(_ completion: ((Error?) -> Void)?, _ change: () -> Void) {
    let refuses = FileManager.default.fileExists(atPath: folder.path + ".refuses")
    state.withLockUnchecked {
      $0.calls += 1
      if !refuses { change() }
    }
    completion?(refuses ? CSIndexError(.remoteConnectionError) : nil)
  }

  @objc func index(_ items: [CSSearchableItem], completion: ((Error?) -> Void)?) {
    let items = items.filter { $0.domainIdentifier == "exact.rows" }
    guard !items.isEmpty else { return completion?(nil) ?? () }
    let held = Self.state.withLockUnchecked { state in
      guard state.hold else { return false }
      state.hold = false
      state.held = completion
      return true
    }
    if held { return }
    Self.answer(completion) {
      for item in items {
        let attributes = item.attributeSet
        let text = [attributes.title!, attributes.contentDescription].compactMap { $0 }
        try! text.joined(separator: ": ").write(
          to: Self.folder.appendingPathComponent(item.uniqueIdentifier), atomically: true,
          encoding: .utf8)
      }
      if ProcessInfo.processInfo.environment["STEP"] == "stop" { exit(0) }
    }
  }
  @objc func delete(_ ids: [String], completion: ((Error?) -> Void)?) {
    let kept = Self.items
    guard ids.contains(where: { kept[$0] != nil }) else { return completion?(nil) ?? () }
    Self.answer(completion) {
      for id in ids {
        try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(id))
      }
    }
  }
  @objc func deleteDomains(_ domains: [String], completion: ((Error?) -> Void)?) {
    guard domains.contains("exact.rows") else { return completion?(nil) ?? () }
    Self.answer(completion) {
      for (id, _) in Self.contents() {
        try! FileManager.default.removeItem(at: Self.folder.appendingPathComponent(id))
      }
    }
  }

  static var items: [String: String] { state.withLockUnchecked { _ in contents() } }

  private static func contents() -> [String: String] {
    let ids = try! FileManager.default.contentsOfDirectory(atPath: folder.path)
    return Dictionary(
      uniqueKeysWithValues: ids.map {
        ($0, try! String(contentsOf: folder.appendingPathComponent($0), encoding: .utf8))
      })
  }

  static func install() {
    let system = type(of: CSSearchableIndex.default())
    for (name, double) in [
      ("indexSearchableItems:completionHandler:", #selector(index)),
      ("deleteSearchableItemsWithIdentifiers:completionHandler:", #selector(delete)),
      ("deleteSearchableItemsWithDomainIdentifiers:completionHandler:", #selector(deleteDomains)),
    ] {
      let method = class_getInstanceMethod(IndexDouble.self, double)!
      let replaced = class_getInstanceMethod(system, Selector((name)))!
      method_setImplementation(replaced, method_getImplementation(method))
    }
  }
}

/// Keep the real directory leased after the window disappears.
@MainActor private final class HeldWriter: RowOrigin {
  var session: UnsafeMutableRawPointer?

  override func mount(_ raw: UnsafeMutableRawPointer, first: UInt64) { session = raw }
  override func refuse(_ message: String) { fatalError(message) }
}

enum DoubleLaunch: ExactLaunchDefaults {
  static var step: String { ProcessInfo.processInfo.environment["STEP"]! }

  @MainActor static func select(_ app: ExactMacAppDelegate, _ id: String, accepted: Bool = true) {
    let activity = NSUserActivity(activityType: CSSearchableItemActionType)
    activity.userInfo = [CSSearchableItemActivityIdentifier: id]
    let delegate: NSApplicationDelegate = app
    check(
      delegate.application?(NSApp, continue: activity) { _ in fatalError() } == accepted,
      "unexpected Spotlight answer for \(id)")
  }

  static func transitions() {
    let cases: [(RowStep, RowStep)] = [
      (.next(expired: true, queued: true), .refuse),
      (.next(expired: true, retiring: true), .refuse),
      (.next(expired: true, busy: true), .refuse),
      (.next(expired: true, store: .ready), .refuse),
      (.next(queued: true), .wait),
      (.next(retiring: true), .wait),
      (.next(), .start),
      (.next(store: .opening), .wait),
      (.next(store: .failed), .refuse),
      (.next(store: .ready), .lookup),
      (.next(store: .ready, found: false), .missing),
      (.next(store: .ready, found: false, busy: true), .missing),
      (.next(store: .ready, found: true, busy: true), .wait),
      (.next(store: .ready, found: true), .present),
    ]
    for (actual, expected) in cases {
      check(actual == expected, "\(actual) instead of \(expected)")
    }
  }

  // Exercise the opening event before the background runner starts a default window.
  static func registrationDefaults() -> [String: Any] {
    transitions()
    IndexDouble.install()
    if step == "blocked" {
      Task {
        let path = macOriginDirectory().path
        let folder = URL(fileURLWithPath: path).deletingLastPathComponent().path
        let files = FileManager.default
        let mode = try! files.attributesOfItem(atPath: folder)[.posixPermissions]!
        try! files.setAttributes([.posixPermissions: 0o555], ofItemAtPath: folder)
        await CollectionIndex.leave(path)
        try! files.setAttributes([.posixPermissions: mode], ofItemAtPath: folder)
        check(IndexDouble.calls == 0, "deleted the domain despite a valid, locked record")
        check(IndexDouble.items["general"] == "Lobby")
        print("done")
        exit(0)
      }
      RunLoop.main.run()
      fatalError()
    }
    guard ["intent", "cold", "gone"].contains(step) else { return [:] }
    let system = NSApplication.shared
    let app = ExactMacAppDelegate()
    system.delegate = app
    system.setActivationPolicy(.accessory)
    if step == "intent" {
      app.applicationWillFinishLaunching(
        Notification(name: NSApplication.willFinishLaunchingNotification))
      app.applicationDidFinishLaunching(
        Notification(
          name: NSApplication.didFinishLaunchingNotification,
          userInfo: [NSApplication.launchIsDefaultUserInfoKey: false]))
      check(!app.started)

      Task { @MainActor in
        let source = RowSource.of(app)
        let held = HeldWriter()
        held.begin(first: 1, size: ExactWindow.openingRect.size)
        await until("writer lease") { held.session != nil }
        let expires = ContinuousClock.now + .milliseconds(200)
        do {
          _ = try await RowSource.request(nil, until: expires)
          fatalError("read from the previous writer")
        } catch is RefusedRowAddress {} catch { fatalError("\(error)") }
        check(ContinuousClock.now >= expires, "gave up before the lease deadline")
        exact_session_free(held.session!)
        let previous = try! await RowSource.request(nil, until: .now + .seconds(10))
        check(source.live == nil, "kept a retired writer")
        let delegate: NSApplicationDelegate = app
        _ = delegate.applicationShouldHandleReopen?(system, hasVisibleWindows: false)
        guard let home = app.sessionView else { fatalError("Dock reopen left the app windowless") }
        check(home.firstFrameTime != nil || home.window?.isVisible == false, "empty Dock window")
        await until("Dock home") { app.sessionView?.stepTarget("add").id != nil }
        check(home.window?.isVisible == true)
        source.accept(previous)
        check(source.live?.raw != previous.raw, "accepted a retired writer")
        home.window!.close()
        await until("retired") { app.retiringSessions.isEmpty }
        let opening = Task { try await RowSource.request("general", until: .now + .seconds(10)) }
        await until("cold writer") { source.pendingCount == 1 }
        app.finishWindowLaunch(
          Notification(
            name: NSApplication.didFinishLaunchingNotification,
            userInfo: [NSApplication.launchIsDefaultUserInfoKey: true]))
        check(app.sessionView != nil, "default launch skipped the primary window")
        _ = try! await opening.value
        await until("racing window") { app.sessionView?.stepTarget("opened-general").id != nil }
        app.sessionView!.window!.close()
        await until("closed") { app.retiringSessions.isEmpty }
        openMacProtocol(app, "/rooms/general")
        let linked = app.sessionView!
        check(
          linked.firstFrameTime != nil || linked.window?.isVisible == false, "empty link window")
        await until("visible link") { linked.window?.isVisible == true }
        check(linked.stepTarget("opened-general").id != nil)
        linked.window!.close()
        let query = CollectionRowQuery()
        check(try! await query.entities(matching: "Quiet").map(\.id) == ["a b"])
        check(try! await query.suggestedEntities().allSatisfy { !$0.id.isEmpty })
        await expectMissing("old")
        check(app.sessionView == nil)
        do {
          try await open("z")
          fatalError("accepted a page with invalid layout")
        } catch is RefusedRowAddress {} catch { fatalError("\(error)") }
        check(app.sessionView == nil, "kept the failed session")
        try! await open("general")
        await until("cold") { app.sessionView?.stepTarget("opened-general").id != nil }
        let view = app.sessionView!
        check(view.firstFrameTime != nil && view.window?.isVisible == true)
        view.protocolOpens.waiting = 1
        let first = Task { try await RowSource.request("a b", until: .now + .seconds(10)) }
        await until("first request") { source.pendingCount == 1 }
        openMacProtocol(app, "/rooms/old")
        check(source.pendingCount == 2 && view.protocolOpens.pending.isEmpty, "link bypassed Open")
        let limit = ContinuousClock.now + .milliseconds(100)
        do {
          _ = try await RowSource.request(nil, until: limit)
          fatalError("query overtook Open")
        } catch is RefusedRowAddress {} catch { fatalError("\(error)") }
        check(ContinuousClock.now >= limit && source.pendingCount == 2)
        view.protocolOpens.waiting = 0
        _ = try! await first.value
        await until("drained link") { view.stepTarget("opened-old").id != nil }
        check(source.pendingCount == 0)
        view.protocolOpens.waiting = 1
        do {
          _ = try await RowSource.request("a b", until: .now + .milliseconds(100))
          fatalError("ignored the pending link")
        } catch is RefusedRowAddress {} catch { fatalError("\(error)") }
        view.protocolOpens.waiting = 0
        view.window!.close()
        try! await open("a b")
        await until("reopen") { app.sessionView?.stepTarget("opened-a b").id != nil }
        print("done")
        exit(0)
      }
      withExtendedLifetime(app) { RunLoop.main.run() }
      fatalError()
    }
    app.applicationWillFinishLaunching(
      Notification(name: NSApplication.willFinishLaunchingNotification))
    check(!app.started, "the launch did not wait for the selection")
    select(app, step == "gone" ? "old" : "general")
    app.applicationDidFinishLaunching(
      Notification(name: NSApplication.didFinishLaunchingNotification))
    withExtendedLifetime(app) { RunLoop.main.run() }
    fatalError()
  }

  static func launch() throws -> () -> Void {
    let app = NSApp.delegate as! ExactMacAppDelegate
    Task { @MainActor in
      switch step {
      case "cold", "gone":
        let id = step == "gone" ? "old" : "general"
        await until("first page") { app.sessionView?.stepTarget("opened-\(id)").id != nil }
        check(app.sessionView!.startURL == "/rooms/\(id)")
        check(appLiveWindowCount(app) == 1)
      case "intent": return
      case "hidden", "several":
        await until("home") { app.sessionView?.stepTarget("add").id != nil }
        if step == "hidden" { check(hideMacWindowIfKept(app.sessionView!.window as! ExactWindow)) }
        await expectMissing("old")
        check(app.keptWindow.active == (step == "hidden"))
        check(try! await CollectionRowQuery().entities(for: ["general"]).first?.title == "Lobby")
        try! await open("general")
        await until("opened") {
          NSApp.windows.contains {
            ($0 as? ExactWindow)?.sessionView?.stepTarget("opened-general").id != nil
          }
        }
        check(!app.keptWindow.active)
        check(appLiveWindowCount(app) == (step == "hidden" ? 1 : 2))
      case "policy":
        await until("home") { app.sessionView?.stepTarget("add").id != nil }
        select(app, "general")
        await until("second window") {
          NSApp.windows.contains {
            ($0 as? ExactWindow)?.sessionView?.stepTarget("opened-general").id != nil
          }
        }
        check(appLiveWindowCount(app) == 2)
        check(app.sessionView!.stepTarget("add").id != nil, "the first window left its page")
      case "bad":
        // No later write follows the refusal.
        let refuses = IndexDouble.folder.path + ".refuses"
        check(FileManager.default.createFile(atPath: refuses, contents: nil))
        let calls = IndexDouble.calls
        await press(app, "bad")
        await until("refusal") { IndexDouble.calls > calls }
        check(!IndexDouble.items.values.contains("Last"))
        try! FileManager.default.removeItem(atPath: refuses)
        await until("last") { IndexDouble.items.values.contains("Last") }
        check(!IndexDouble.items.values.contains("Backslash"))
      case "retry", "io":
        await until("startup") { app.sessionView?.firstFrameTime != nil }
        let index = CSSearchableIndex.default().indexDelegate as! CollectionIndex
        let mark = macOriginDirectory().path + ".rows.given"
        try! FileManager.default.removeItem(
          at: IndexDouble.folder.appendingPathComponent("general"))
        let fault = step == "io" ? mark : IndexDouble.folder.path + ".refuses"
        if step == "retry" {
          check(FileManager.default.createFile(atPath: fault, contents: nil))
        } else {
          try! FileManager.default.removeItem(atPath: mark)
          try! FileManager.default.createDirectory(atPath: mark, withIntermediateDirectories: false)
        }
        await index.reindex {
          check(IndexDouble.items["general"] == "Lobby")
          IndexDouble.acknowledge()
        }
        check(!IndexDouble.acknowledged)
        try! FileManager.default.removeItem(atPath: fault)
        await until("acknowledgement") { IndexDouble.acknowledged }
      case "write": await write(app)
      case "refused": await deleteWhileRefused(app)
      case "stop":
        await until("interrupted submission") { false }
      case "quiet", "lost":
        let directory = macOriginDirectory().path
        let mark = URL(fileURLWithPath: directory + ".rows.given")
        await until("cleanup") {
          IndexDouble.items.isEmpty && (try? Data(contentsOf: mark)) == Data("cleared".utf8)
        }
        await CollectionIndex.leave(directory)
        check(IndexDouble.calls == 1, "a cleared domain was deleted again")
        check(!(CSSearchableIndex.default().indexDelegate is CollectionIndex), "delegate replaced")
      default: await read(app)
      }
      print("done")
      exit(0)
    }
    return {}
  }

  @MainActor static func open(_ id: String) async throws {
    let open = OpenCollectionRow()
    open.target = CollectionRow(id: id, title: "Row", detail: nil)
    _ = try await open.perform()
  }

  @MainActor static func expectMissing(_ id: String) async {
    do {
      try await open(id)
      fatalError("\(id) opened")
    } catch is MissingCollectionRow {} catch { fatalError("\(error)") }
  }

  @MainActor static func until(_ label: String, _ condition: () -> Bool) async {
    let deadline = Date().addingTimeInterval(10)
    while !condition() {
      check(Date() < deadline, "missing \(label), index \(IndexDouble.items)")
      try! await Task.sleep(for: .milliseconds(20))
    }
  }

  @MainActor static func press(_ app: ExactMacAppDelegate, _ label: String) async {
    await until(label) { app.sessionView?.stepTarget(label).id != nil }
    let view = app.sessionView!
    check(view.performAccessiblePress(view.stepTarget(label).id!), label)
  }

  @MainActor static func write(_ app: ExactMacAppDelegate) async {
    await press(app, "add")
    await until("rows") {
      IndexDouble.items == ["general": "General", "a b": "Library: Quiet, please", "old": "Old"]
    }
    // No list shows the rows on this page.
    await press(app, "about")
    await press(app, "rename")
    await until("rename") { IndexDouble.items["general"] == "Lobby" }
    let calls = IndexDouble.calls
    await press(app, "visit")
    await until("visit") { app.sessionView!.testIds.values.contains("visited") }
    check(IndexDouble.calls == calls, "a write that kept the title reached the index")
  }

  @MainActor static func deleteWhileRefused(_ app: ExactMacAppDelegate) async {
    await press(app, "about")
    await until("remove") { app.sessionView?.stepTarget("remove").id != nil }
    let calls = IndexDouble.calls
    await press(app, "remove")
    await until("refusal") { IndexDouble.calls > calls }
    check(IndexDouble.items["old"] == "Old")
  }

  @MainActor static func read(_ app: ExactMacAppDelegate) async {
    // The deletion of the earlier run reaches the index at launch.
    await until("deletion") {
      IndexDouble.items == ["general": "Lobby", "a b": "Library: Quiet, please"]
    }
    IndexDouble.suspendNext()
    await press(app, "unicode")
    await IndexDouble.interrupt()
    await until("East") { IndexDouble.items["é"] == "East" }

    // A link to a deleted row opens the same page, which knows what to say.
    for id in ["general", "a b", "é", "old"] {
      select(app, id)
      await until(id) { app.sessionView!.stepTarget("opened-\(id)").id != nil }
    }
    select(app, "", accepted: false)
    check(app.sessionView!.stepTarget("opened-old").id != nil)
    check(appLiveWindowCount(app) == 1)
  }
}
