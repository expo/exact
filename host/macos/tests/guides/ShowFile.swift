import AppKit
import QuickLookUI

enum CheckLaunch: ExactLaunchPart {
  static func launch() throws -> () -> Void {
    let folder = URL(fileURLWithPath: NSHomeDirectory())
      .appendingPathComponent("Library/Application Support/org.example.plans/data/plans")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    for file in ["budget", "minutes"] {
      try Data(file.utf8).write(to: folder.appendingPathComponent("\(file).txt"))
    }
    Task { @MainActor in await check() }
    return {}
  }
}

@MainActor private func check() async {
  func require(_ condition: Bool, line: Int = #line) {
    if !condition {
      fputs("showFile failed at line \(line)\n", stderr)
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
  await until { selected("budget") }
  let owner = window!
  let list = (view("plans") as! SceneScrollView).flippedDoc
  require(owner.makeFirstResponder(list))
  press(" ", 49, in: owner)
  await until { panels.count == 1 }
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
  exit(0)
}
