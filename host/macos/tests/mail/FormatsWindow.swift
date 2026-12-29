extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("wrong session")
    }
    FormatProbe(host).run()
  }
}

/// Formats Markdown through AppKit's editor and the engine of the app.
@MainActor final class FormatProbe {
  private let host: SessionView
  private var window: NSWindow? { host.window }

  init(_ host: SessionView) { self.host = host }

  private func find(_ name: String, _ index: Int = 0) -> UInt32? {
    let ids = host.testIds.filter { $0.value == name }.keys.sorted()
    return ids.indices.contains(index) ? ids[index] : nil
  }

  private func area(_ name: String) -> NSTextView? {
    find(name).flatMap { (host.views[$0] as? SceneTextAreaScroll)?.textArea }
  }

  private var area: NSTextView { area("draft") ?? NSTextView() }

  var isOpen: Bool { area("draft")?.window != nil && macEditsSettled(host) }
  var isEditing: Bool { isFocused("draft") }
  var isComposing: Bool { area.hasMarkedText() }
  var source: String { area.string }
  var selection: NSRange {
    get { area.selectedRange() }
    set { area.setSelectedRange(newValue) }
  }

  func isFocused(_ name: String) -> Bool { window?.firstResponder === area(name) }
  func focus() { window?.makeFirstResponder(area) }
  func leave() { window?.makeFirstResponder(nil) }
  func undo() { _ = area.tryToPerform(Selector(("undo:")), with: nil) }

  func finish(_ text: String) {
    area.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
  }

  func mark(_ text: String) {
    area.setMarkedText(
      text, selectedRange: NSRange(location: text.utf16.count, length: 0),
      replacementRange: NSRange(location: NSNotFound, length: 0))
  }

  func press(_ name: String, _ index: Int = 0) {
    if find(name, index).map({ host.performAccessiblePress($0) }) != true { fail("no \(name)") }
  }

  func text(_ name: String, _ index: Int = 0) -> String {
    find(name, index).flatMap { host.snapshot?.text($0) } ?? ""
  }

  func fail(_ step: String) {
    // The checks hold the standard error, so the test reads this file.
    let report = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(
      "report.json")
    try? Data(step.utf8).write(to: report)
    exit(1)
  }
}
