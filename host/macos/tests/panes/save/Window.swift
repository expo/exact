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
    func edit(_ draft: String) {
      precondition(host.deliverFieldText(nodeId: id("body"), value: draft))
      until("edit") { window.isDocumentEdited && macDraftReady(host) && text("dirty") == draft }
    }
    @discardableResult func answer(_ choice: String, movingTo row: String = "b") -> UInt64 {
      press(row)
      until("question") { host.editorData.departure != nil }
      let question = host.editorData.departure!
      let alert = question.alert
      precondition(alert.buttons.map(\.title) == ["Save", "Keep Editing", "Discard"])
      alert.buttons.first { $0.title == choice }!.performClick(nil)
      return question.ticket
    }
    func resumed() {
      until("return to editor") {
        host.editorData.departure == nil && window.sheets.isEmpty && macDraftReady(host)
      }
      precondition(!workspace.waitingForReview && host.wakeStorage === clock)
    }
    func failedSave() {
      let prior = NSApp.windows
      let ticket = answer("Save")
      func showsWarning(_ view: NSView) -> Bool {
        (view as? NSTextField)?.stringValue == "Couldn’t save this draft"
          || view.subviews.contains(where: showsWarning)
      }
      func warning() -> NSWindow? {
        NSApp.windows.first { !prior.contains($0) && $0.contentView.map(showsWarning) == true }
      }
      until("save failure alert") { warning() != nil }
      precondition(!workspace.waitingForReview && host.wakeStorage === clock)
      precondition(host.editorData.departure?.ticket == ticket)
      window.endSheet(warning()!)
      until("warning dismissal") { host.editorData.departure == nil }
    }
    edit("Wait")
    answer("Save")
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
    precondition(!macDraftReady(host))
    failedSave()
    FileManager.default.createFile(atPath: "release", contents: nil)
    resumed()
    precondition(text("selection") == "/notes/1" && text("dirty") == "Wait")
    edit("Reject")
    failedSave()
    resumed()
    precondition(text("selection") == "/notes/1" && text("dirty") == "Reject")
    precondition(host.deliverFieldText(nodeId: id("title"), value: "Another edit"))
    until("title edit") { macDraftReady(host) }
    edit("Draft")
    let first = answer("Save")
    until("question about the unsaved title") {
      host.editorData.departure.map { $0.ticket != first } == true
    }
    precondition(text("selection") == "/notes/1" && !window.isDocumentEdited)
    host.editorData.departure!.alert.buttons[1].performClick(nil)
    resumed()
    precondition(text("title") == "Another edit")
    precondition(host.deliverFieldText(nodeId: id("title"), value: ""))
    until("clear title") { macDraftReady(host) }
    edit("Draft")
    answer("Save")
    resumed()
    until("saved move") { text("selection") == "/notes/2" }
    precondition(try! String(contentsOfFile: "saved", encoding: .utf8) == "Draft")
    edit("Discard me")
    answer("Discard", movingTo: "a")
    resumed()
    precondition(text("selection") == "/notes/1" && !window.isDocumentEdited)
    precondition(!window.isVisible)
  }
}
