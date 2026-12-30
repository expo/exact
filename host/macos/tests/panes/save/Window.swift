extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func text(_ name: String) -> String? { host.snapshot?.text(id(name)) }
    func press(_ name: String) { precondition(host.performAccessiblePress(id(name))) }
    func until(_ what: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(what)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    window.setContentSize(NSSize(width: 900, height: 600))
    until("sidebar") { host.testIds.values.contains("a") }
    press("a")
    until("editor") { host.testIds.values.contains("body") && macDraftReady(host) }
    let workspace = host.workspaceStorage as! MacWorkspace
    let clock = host.wakeStorage
    precondition(clock != nil)
    @discardableResult func save(_ draft: String) -> UInt64 {
      precondition(host.deliverFieldText(nodeId: id("body"), value: draft))
      until("edit") { window.isDocumentEdited && macDraftReady(host) && text("dirty") == draft }
      press("b")
      until("question") { host.editorData.departure != nil }
      let question = host.editorData.departure!
      let alert = question.alert
      precondition(alert.buttons.map(\.title) == ["Save", "Keep Editing", "Discard"])
      alert.buttons[0].performClick(nil)
      return question.ticket
    }
    func resumed() {
      until("return to editor") {
        host.editorData.departure == nil && window.sheets.isEmpty && macDraftReady(host)
      }
      precondition(!workspace.waitingForReview && host.wakeStorage === clock)
    }
    save("Wait")
    func cancelButton() -> NSButton? {
      NSApp.windows.lazy.compactMap { panel in
        panel.contentView?.subviews.compactMap { $0 as? NSButton }.first { $0.title == "Cancel" }
      }.first
    }
    until("pending save") { cancelButton()?.title == "Cancel" }
    precondition(workspace.waitingForReview && host.wakeStorage == nil)
    precondition(!workspace.windowShouldClose(window))
    cancelButton()!.performClick(nil)
    until("cancel") { host.editorData.departure == nil && window.sheets.isEmpty }
    FileManager.default.createFile(atPath: "release", contents: nil)
    resumed()
    precondition(text("selection") == "/notes/1" && text("dirty") == "Wait")
    save("Reject")
    until("failed save") { host.editorData.departure == nil }
    func showsWarning(_ view: NSView) -> Bool {
      (view as? NSTextField)?.stringValue == "Couldn’t save this draft"
        || view.subviews.contains(where: showsWarning)
    }
    guard let warning = NSApp.windows.first(where: { $0.contentView.map(showsWarning) == true })
    else { fatalError("missing save failure alert") }
    window.endSheet(warning)
    resumed()
    precondition(text("selection") == "/notes/1" && text("dirty") == "Reject")
    precondition(host.deliverFieldText(nodeId: id("title"), value: "Another edit"))
    until("title edit") { macDraftReady(host) }
    let first = save("Draft")
    until("question about the unsaved title") {
      host.editorData.departure.map { $0.ticket != first } == true
    }
    precondition(text("selection") == "/notes/1" && !window.isDocumentEdited)
    host.editorData.departure!.alert.buttons[1].performClick(nil)
    resumed()
    precondition(text("title") == "Another edit")
    precondition(host.deliverFieldText(nodeId: id("title"), value: ""))
    until("clear title") { macDraftReady(host) }
    save("Draft")
    resumed()
    until("saved move") { text("selection") == "/notes/2" }
    precondition(try! String(contentsOfFile: "saved", encoding: .utf8) == "Draft")
    precondition(!window.isVisible && !window.isDocumentEdited)
  }
}
