extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func page() -> String { find("log").flatMap { host.snapshot?.text($0) } ?? "no log" }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("\(label): \(page())") }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func search() -> NSSearchField? {
      window.toolbar?.items.lazy.compactMap { ($0 as? NSSearchToolbarItem)?.searchField }.first
    }
    until("search field") { search()?.window === window && find("find") != nil }
    if !window.isKeyWindow { window.becomeKey() }
    guard host.focusMacNodeById(find("find")!, notifyEngine: true), let field = search(),
      let editor = field.currentEditor() as? NSTextView
    else { fatalError("the search did not start an edit") }
    editor.setSelectedRange(NSRange(location: 4, length: 3))
    editor.setMarkedText(
      "か", selectedRange: NSRange(location: 1, length: 0),
      replacementRange: NSRange(location: NSNotFound, length: 0))
    let told = "Log:start one two|two;end one か|か;"
    until("the end of a disabled search") { page() == told }
    if field.isEnabled { fatalError("the search is still enabled") }
    guard host.performAccessiblePress(find("unlock")!) else { fatalError("no unlock") }
    // The field sends the text that it kept.
    until("the kept text") { page() == told + "input one か;" }
    if search()?.isEnabled != true { fatalError("the search is still disabled") }
    window.orderOut(nil)
  }
}
