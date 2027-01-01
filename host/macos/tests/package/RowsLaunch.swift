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

enum DoubleLaunch: ExactLaunchPart {
  static func launch() throws -> () -> Void {
    IndexDouble.install()
    let app = NSApp.delegate as! ExactMacAppDelegate
    Task { @MainActor in
      switch ProcessInfo.processInfo.environment["STEP"]! {
      case "write": await write(app)
      case "refused": await deleteWhileRefused(app)
      case "stop":
        await until("interrupted submission") { false }
      case "quiet", "quietAgain":
        let all = try! await CollectionRowQuery().suggestedEntities()
        check(all.count == 3)
        let mark = macOriginDirectory().path + ".rows.given"
        await until("cleanup") {
          !FileManager.default.fileExists(atPath: mark) && IndexDouble.items.isEmpty
        }
        if ProcessInfo.processInfo.environment["STEP"] == "quietAgain" {
          check(IndexDouble.calls == 0)
        }
        check(!(CSSearchableIndex.default().indexDelegate is CollectionIndex), "delegate replaced")
      default: await read(app)
      }
      print("done")
      exit(0)
    }
    return {}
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
      let activity = NSUserActivity(activityType: CSSearchableItemActionType)
      activity.userInfo = [CSSearchableItemActivityIdentifier: id]
      let delegate: NSApplicationDelegate = app
      check(delegate.application?(NSApp, continue: activity) { _ in fatalError() } == true)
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
