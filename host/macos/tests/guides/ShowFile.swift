import AppKit
import QuickLookUI

enum CheckLaunch: ExactLaunchPart {
  static func launch() throws -> () -> Void {
    let folder = URL(fileURLWithPath: NSHomeDirectory())
      .appendingPathComponent("Library/Application Support/org.example.plans/data/plans")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    for file in ["budget", "minutes", "../private"] {
      try Data(file.utf8).write(to: folder.appendingPathComponent("\(file).txt"))
    }
    // A volume without symbolic links has a missing file here, which is refused too.
    try? FileManager.default.createSymbolicLink(
      atPath: folder.path + "/link.txt", withDestinationPath: "budget.txt")
    freopen(log, "w", stderr)
    Task { @MainActor in await check() }
    return {}
  }
}

private let log = NSHomeDirectory() + "/log.txt"
private var logged: String { (try? String(contentsOfFile: log, encoding: .utf8)) ?? "" }

/// Send the words of one command, so that several can start in one turn.
@MainActor private func show(
  _ preview: MacFilePreview, _ host: SessionView, _ path: String, _ title: String
) {
  _ = preview.apply(host, 118, 0)
  for scalar in path.unicodeScalars { _ = preview.apply(host, 119, scalar.value) }
  for scalar in title.unicodeScalars { _ = preview.apply(host, 120, scalar.value) }
  _ = preview.apply(host, 121, 0)
}

@MainActor private func observeWindow(
  _ name: Selector, _ body: @escaping @MainActor (NSWindow, Any?) -> Void
) -> () -> Void {
  typealias Call = @convention(c) (NSWindow, Selector, Any?) -> Void
  let method = class_getInstanceMethod(NSWindow.self, name)!
  let original = unsafeBitCast(method_getImplementation(method), to: Call.self)
  let replacement: @convention(block) (NSWindow, Any?) -> Void = { window, sender in
    original(window, name, sender)
    MainActor.assumeIsolated { body(window, sender) }
  }
  let hook = imp_implementationWithBlock(replacement)
  let previous = method_setImplementation(method, hook)
  return {
    method_setImplementation(method, previous)
    imp_removeBlock(hook)
  }
}

@MainActor private func check() async {
  func require(_ condition: Bool, line: Int = #line) {
    if !condition {
      print("showFile failed at line \(line)\n\(logged)")
      exit(1)
    }
  }
  func until(_ ready: () -> Bool, line: Int = #line) async {
    let deadline = Date(timeIntervalSinceNow: 5)
    while !ready() {
      require(Date() < deadline, line: line)
      try? await Task.sleep(nanoseconds: 5_000_000)
    }
  }
  func press(_ key: String, _ code: UInt16, in target: NSWindow) {
    for type in [NSEvent.EventType.keyDown, .keyUp] {
      target.sendEvent(
        NSEvent.keyEvent(
          with: type, location: .zero, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: target.windowNumber,
          context: nil, characters: key, charactersIgnoringModifiers: key, isARepeat: false,
          keyCode: code)!)
    }
  }
  var window: ExactWindow? { NSApp.windows.compactMap { $0 as? ExactWindow }.first }
  func view(_ name: String) -> NSView? {
    guard let host = window?.sessionView, let id = host.testIds.first(where: { $0.value == name })
    else { return nil }
    return host.views[id.key]
  }
  func selected(_ name: String) -> Bool {
    (view(name) as? SceneControlView)?.isAccessibilitySelected() == true
  }
  var panels: [NSWindow] {
    NSApp.windows.filter { $0.isVisible && $0.contentView is QLPreviewView }
  }
  func file(_ panel: NSWindow) -> URL? {
    (panel.contentView as? QLPreviewView)?.previewItem?.previewItemURL
  }
  func inFront(_ window: NSWindow, of other: NSWindow) -> Bool {
    let order = NSWindow.windowNumbers(options: []) ?? []
    guard let first = order.firstIndex(of: window.windowNumber as NSNumber),
      let second = order.firstIndex(of: other.windowNumber as NSNumber)
    else { return false }
    return first < second
  }
  await until { selected("budget") }
  let owner = window!
  let host = owner.sessionView!
  require(macCoreOffMain)
  func click(_ name: String) {
    let id = host.testIds.first { $0.value == name }!
    require(host.performAccessiblePress(id.key))
  }
  let list = (view("plans") as! SceneScrollView).flippedDoc
  require(owner.makeFirstResponder(list))
  press(" ", 49, in: owner)
  await until { panels.count == 1 || owner.sessionView !== host }
  require(owner.sessionView === host)
  let panel = panels[0]
  require(panel.title == "Current" && file(panel)?.lastPathComponent == "budget.txt")
  panel.setFrameOrigin(NSPoint(x: 50, y: 80))
  let frame = panel.frame
  let first = file(panel)!
  press("\u{F701}", 125, in: panel)
  await until { selected("minutes") && file(panel)?.lastPathComponent == "minutes.txt" }
  require(panels.count == 1 && panels.first === panel && panel.frame == frame)
  require(panel.title == "Minutes" && (try? Data(contentsOf: file(panel)!)) == Data("minutes".utf8))
  require(!FileManager.default.fileExists(atPath: first.path))

  // The list can prevent its usual action while the preview has the keys.
  press("\u{F700}", 126, in: panel)
  await until { panel.title == "minutes.txt" }
  require(selected("minutes"))

  // The app's responder can change behind the preview.
  require(owner.makeFirstResponder(nil))
  press("\u{1B}", 53, in: panel)
  await until { panels.isEmpty }
  require(owner.firstResponder === list && selected("minutes"))
  press("\u{F700}", 126, in: owner)
  await until { selected("budget") }
  require(panels.isEmpty)
  press(" ", 49, in: owner)
  await until { panels.count == 1 }
  press(" ", 49, in: panels[0])
  await until { panels.isEmpty }
  require(owner.firstResponder === list)

  // A preview behind the window comes forward and serves the control that now has the focus.
  press(" ", 49, in: owner)
  await until { panels.count == 1 }
  let reused = panels[0]
  // The order can be read while another app is active, as under a locked screen.
  reused.hidesOnDeactivate = false
  await until { inFront(reused, of: owner) }
  owner.makeKey()
  owner.orderFrontRegardless()
  await until { inFront(owner, of: reused) }
  let other = (view("others") as! SceneScrollView).flippedDoc
  require(owner.makeFirstResponder(other))
  var cameForward = false
  // In an inactive app, AppKit soon undoes makeKeyAndOrderFront. Read the order inside the call.
  let stopOrder = observeWindow(#selector(NSWindow.makeKeyAndOrderFront(_:))) { window, _ in
    if window === reused { cameForward = inFront(reused, of: owner) }
  }
  press(" ", 49, in: owner)
  await until { cameForward }
  stopOrder()
  require(reused.title == "Other")
  press("\u{F701}", 125, in: reused)
  await until { selected("second") }
  require(selected("budget") && panels.count == 1 && panels.first === reused)

  // Its window comes forward when the preview closes.
  let between = NSWindow(
    contentRect: owner.frame, styleMask: .titled, backing: .buffered, defer: false)
  between.isReleasedWhenClosed = false
  between.orderFrontRegardless()
  reused.orderFrontRegardless()
  await until { inFront(between, of: owner) }
  press("\u{1B}", 53, in: reused)
  await until { panels.isEmpty && inFront(owner, of: between) }
  require(owner.firstResponder === other)
  between.close()

  let preview = host.editorData.filePreview
  show(preview, host, "app:/data/plans/budget.txt", "Budget")
  await until { panels.first?.title == "Budget" }
  let open = panels[0]
  let shown = file(open)
  let refused = ["private", "plans/../private", "plans/link", "plans/missing"]
  for (index, name) in refused.enumerated() {
    show(preview, host, "app:/data/\(name).txt", "Refused")
    await until { logged.components(separatedBy: "showFile could not").count == index + 2 }
    require(panels == [open] && open.title == "Budget" && file(open) == shown)
  }

  var titles = [String]()
  let watch = open.observe(\.title, options: .new) { _, change in titles.append(change.newValue!) }
  for _ in 0..<50 { show(preview, host, "app:/data/plans/budget.txt", "Replaced") }
  show(preview, host, "app:/data/plans/minutes.txt", "Last")
  await until { open.title == "Last" }
  require(titles == ["Last"] && file(open)?.lastPathComponent == "minutes.txt")
  watch.invalidate()

  // A separate preview that starts later shows when the dismissed request has had its time.
  show(preview, host, "app:/data/plans/budget.txt", "Dismissed")
  open.close()
  let later = MacFilePreview()
  show(later, host, "app:/data/plans/budget.txt", "Later")
  await until { panels.contains { $0.title == "Later" } }
  require(panels.count == 1)
  later.close()

  // A sheet can take over the document's preview. Once dismissed it must not get keys or focus.
  show(preview, host, "app:/data/plans/minutes.txt", "Document")
  await until { panels.first?.title == "Document" }
  let shared = panels[0]
  click("open")
  await until { owner.attachedSheet?.isVisible == true && selected("draft") }
  let sheet = owner.attachedSheet!
  let copies = (view("copies") as! SceneScrollView).flippedDoc
  require(sheet.makeFirstResponder(copies))
  press(" ", 49, in: sheet)
  await until { shared.title == "Other" }
  require(panels == [shared] && file(shared)?.lastPathComponent == "budget.txt")
  // Dismissal detaches the list. Count the events at the window even after the list has gone.
  var arrows = 0
  let stopKeys = observeWindow(#selector(NSWindow.sendEvent(_:))) { window, value in
    if window === sheet, let key = value as? NSEvent,
      key.type == .keyDown || key.type == .keyUp, key.keyCode == 125
    {
      arrows += 1
    }
  }
  press("\u{F701}", 125, in: shared)
  require(arrows == 2)
  await until { selected("final") }
  click("done")
  await until { owner.attachedSheet == nil && !sheet.isVisible }
  arrows = 0
  press("\u{F701}", 125, in: shared)
  stopKeys()
  require(arrows == 0)
  press("\u{1B}", 53, in: shared)
  require(panels.isEmpty && !sheet.isVisible)

  click("restart")
  await until { owner.sessionView !== host && owner.sessionView?.snapshot != nil }
  exit(0)
}
