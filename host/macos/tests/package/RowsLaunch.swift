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

enum DoubleLaunch: ExactLaunchDefaults {
  static var step: String { ProcessInfo.processInfo.environment["STEP"]! }

  @MainActor static func select(_ app: ExactMacAppDelegate, _ id: String) {
    let activity = NSUserActivity(activityType: CSSearchableItemActionType)
    activity.userInfo = [CSSearchableItemActivityIdentifier: id]
    let delegate: NSApplicationDelegate = app
    check(delegate.application?(NSApp, continue: activity) { _ in fatalError() } == true)
  }

  // Exercise the opening event before the background runner starts a default window.
  static func registrationDefaults() -> [String: Any] {
    IndexDouble.install()
    guard ["cold", "missing", "intent", "reopen", "badCold"].contains(step) else { return [:] }
    let system = NSApplication.shared
    let app = ExactMacAppDelegate()
    system.delegate = app
    system.setActivationPolicy(.accessory)
    if step == "intent" || step == "reopen" || step == "badCold" {
      Task { @MainActor in
        if step == "badCold" {
          await expectRefusal(CollectionRow(id: "team\\general", title: "Backslash", detail: nil))
          print("done")
          exit(0)
        }
        if step == "reopen" {
          app.startIfNeeded()
          await until("home") { app.sessionView?.stepTarget("add").id != nil }
          app.sessionView!.window!.close()
          check(appLiveWindowCount(app) == 0)
        }
        let open = OpenCollectionRow()
        open.target = CollectionRow(id: "general", title: "Lobby", detail: nil)
        _ = try! await open.perform()
        await until("intent") { app.sessionView?.stepTarget("opened-general").id != nil }
        check(appLiveWindowCount(app) == 1)
        print("done")
        exit(0)
      }
    } else {
      app.applicationWillFinishLaunching(
        Notification(name: NSApplication.willFinishLaunchingNotification))
      select(app, step == "cold" ? "general" : "old")
      app.applicationDidFinishLaunching(
        Notification(name: NSApplication.didFinishLaunchingNotification))
    }
    withExtendedLifetime(app) { RunLoop.main.run() }
    fatalError()
  }

  static func launch() throws -> () -> Void {
    let app = NSApp.delegate as! ExactMacAppDelegate
    Task { @MainActor in
      switch step {
      case "cold", "missing":
        await until("first page") { app.sessionView?.firstFrameTime != nil }
        let url = app.sessionView!.startURL
        let count = appLiveWindowCount(app)
        NSLog("first URL %@, windows %d", url, count)
        check(url == (step == "cold" ? "/rooms/general" : "/inbox"))
        check(count == 1)
        check(app.sessionView!.stepTarget(step == "cold" ? "opened-general" : "add").id != nil)
      case "intent", "reopen", "badCold": return
      case "bad":
        await press(app, "bad")
        let query = CollectionRowQuery()
        await until("backslash") { IndexDouble.items.values.contains("Backslash") }
        await expectRefusal(try! await query.entities(matching: "Backslash").first!)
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
      case "blocked":
        await until("cleanup without a writable record") { IndexDouble.items.isEmpty }
      case "quiet", "quietAgain", "lost":
        let all = try! await CollectionRowQuery().suggestedEntities()
        check(all.count == (step == "lost" ? 0 : 4))
        let mark = macOriginDirectory().path + ".rows.given"
        await until("cleanup") {
          IndexDouble.items.isEmpty
            && (try? Data(contentsOf: URL(fileURLWithPath: mark))) == Data("cleared".utf8)
        }
        check(IndexDouble.calls == (step == "quietAgain" ? 0 : 1))
        check(!(CSSearchableIndex.default().indexDelegate is CollectionIndex), "delegate replaced")
      default: await read(app)
      }
      print("done")
      exit(0)
    }
    return {}
  }

  @MainActor static func expectRefusal(_ row: CollectionRow) async {
    let open = OpenCollectionRow()
    open.target = row
    do {
      _ = try await open.perform()
      fatalError("Open succeeded for a refused path")
    } catch is RefusedRowAddress {} catch { fatalError("\(error)") }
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
    let query = CollectionRowQuery()
    let all = try! await query.suggestedEntities()
    check(all.map(\.title) == ["Library", "Lobby"])
    let found = try! await query.entities(matching: "QUIET")
    check(found.map(\.title) == ["Library"])
    let chosen = try! await query.entities(for: ["a b", "old", "never"])
    check(chosen.map(\.id) == ["a b"])

    let open = OpenCollectionRow()
    open.target = chosen[0]
    _ = try! await open.perform()
    await until("chosen row") { app.sessionView!.stepTarget("opened-a b").id != nil }
    open.target = CollectionRow(id: "old", title: "Old", detail: nil)
    do {
      _ = try await open.perform()
      fatalError("a deleted row opened")
    } catch is MissingCollectionRow {} catch { fatalError("\(error)") }
    check(app.sessionView!.stepTarget("opened-a b").id != nil)

    func select(_ id: String, _ page: String) async {
      DoubleLaunch.select(app, id)
      await until(page) { app.sessionView!.stepTarget(page).id != nil }
    }

    await select("general", "opened-general")
    await select("old", "add")
    IndexDouble.suspendNext()
    await press(app, "unicode")
    await IndexDouble.interrupt()
    await until("East") { IndexDouble.items["é"] == "East" }
    let missing = "e\u{301}"
    check(try! await query.entities(for: [missing]).isEmpty, "canonical match")
    open.target = CollectionRow(id: missing, title: "Gone", detail: nil)
    do {
      _ = try await open.perform()
      fatalError("a different spelling opened")
    } catch is MissingCollectionRow {} catch { fatalError("\(error)") }
    for absent in [missing, "", "old/key"] {
      await select("é", "opened-é")
      await select(absent, "add")
    }
  }
}
