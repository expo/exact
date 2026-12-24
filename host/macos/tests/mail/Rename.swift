extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    let dialogs = MacDialogHost(background: false)
    dialogs.host = host
    host.dialogHostStorage = dialogs
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(label)") }
        _ = RunLoop.main.run(mode: .default, before: deadline)
      }
    }
    until("launch") { find("open") != nil }
    window.orderFront(nil)
    defer { window.orderOut(nil) }
    func open(_ expected: String, button: String = "open", fieldID: String = "name") -> NSTextView {
      precondition(host.performAccessiblePress(find(button)!))
      until("attached alert") { dialogs.inputWindow?.sheetParent === window }
      guard let sheet = dialogs.inputWindow, let id = find(fieldID),
        let field = host.views[id] as? NSTextField, field.window === sheet,
        !field.isHiddenOrHasHiddenAncestor, !field.visibleRect.isEmpty
      else { fatalError("Rename deck has no visible text field on its alert") }
      until("initial focus") { field.currentEditor() != nil }
      guard let editor = field.currentEditor() as? NSTextView,
        sheet.firstResponder === editor, editor.string == expected,
        field.accessibilityLabel() == "Deck name"
      else { fatalError("expected focus on \(expected)") }
      return editor
    }
    func key(_ value: String, _ code: UInt16) {
      let sheet = dialogs.inputWindow!
      NSApp.sendEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: sheet.windowNumber,
          context: nil, characters: value, charactersIgnoringModifiers: value, isARepeat: false,
          keyCode: code)!)
    }
    func action(_ label: String) -> NSButton {
      func button(_ view: NSView) -> NSButton? {
        if let button = view as? NSButton, button.title == label { return button }
        return view.subviews.lazy.compactMap(button).first
      }
      guard let action = button(dialogs.inputWindow!.contentView!) else {
        fatalError("missing \(label)")
      }
      return action
    }
    func click(_ label: String, fieldID: String = "name") {
      action(label).performClick(nil)
      until("dismissal") { window.attachedSheet == nil && dialogs.openDialogCount == 0 }
      guard let field = host.views[find(fieldID)!], field.window === window,
        field.isHiddenOrHasHiddenAncestor
      else { fatalError("prompt field left outside the closed dialog") }
    }
    let parent = host.views[find("name")!]!.superview!
    let order = parent.subviews
    let editor = open("Practice")
    editor.selectAll(nil)
    editor.insertText("Lesson", replacementRange: editor.selectedRange())
    editor.insertText("s", replacementRange: editor.selectedRange())
    precondition(
      dialogs.inputWindow?.defaultButtonCell === action("Save").cell, "Save must be the default")
    key("\r", 36)
    until("Return saves the name") { window.attachedSheet == nil && dialogs.openDialogCount == 0 }
    precondition(parent.subviews == order, "Save changed the field’s sibling order")
    until("saved last character") { host.snapshot?.text(find("saved")!) == "Lessons" }
    for escape in [false, true] {
      precondition(host.performAccessiblePress(find("discard")!))
      until("discard alert") { dialogs.inputWindow?.sheetParent === window }
      let sheet = dialogs.inputWindow!
      let keep = action("Weiter bearbeiten")
      let delete = action("Delete")
      guard sheet.defaultButtonCell === keep.cell, keep.keyEquivalent == "\r",
        delete.keyEquivalent != "\r", delete.hasDestructiveAction
      else { fatalError("Return must keep editing even when Delete comes first") }
      if !escape {
        precondition(host.performAccessiblePress(find("toggle")!))
        until("disabled default") { !keep.isEnabled }
        key("\r", 36)
        precondition(host.performAccessiblePress(find("toggle")!))
        until("enabled default") { keep.isEnabled }
        precondition(sheet.sheetParent === window && delete.isEnabled)
      }
      if escape { key("\u{1b}", 53) } else { key("\r", 36) }
      until("keep editing") { window.attachedSheet == nil && dialogs.openDialogCount == 0 }
      precondition(host.snapshot?.text(find("saved")!) == "Lessons")
    }
    let next = open("Lessons")
    next.selectAll(nil)
    next.insertText("discard", replacementRange: next.selectedRange())
    until("draft edit") { host.snapshot?.text(find("draft")!) == "discard" }
    click("Cancel")
    _ = open("Lessons")
    click("Cancel")

    let pending = open("Lessons", button: "commit", fieldID: "pending")
    pending.selectAll(nil)
    pending.insertText("Review", replacementRange: pending.selectedRange())
    precondition(host.snapshot?.text(find("draft")!) == "Lessons")
    click("Save", fieldID: "pending")
    until("change before Save") { host.snapshot?.text(find("saved")!) == "Review" }

    let deferred = open("Review", button: "commit", fieldID: "pending")
    let save = action("Save")
    precondition(host.performAccessiblePress(find("toggle")!))
    key("\r", 36)
    until("disabling turn before Return") {
      !save.isEnabled || window.attachedSheet == nil
    }
    guard dialogs.openDialogCount == 1, !save.isEnabled else {
      fatalError("Return dismissed the prompt during a pending disable")
    }
    precondition(host.performAccessiblePress(find("toggle")!))
    until("re-enabled Save") { save.isEnabled }
    deferred.selectAll(nil)
    deferred.deleteBackward(nil)
    precondition(action("Save").isEnabled)
    key("\r", 36)
    until("Return commits empty name") { host.snapshot?.text(find("draft")!) == "" }
    guard dialogs.openDialogCount == 1, !action("Save").isEnabled else {
      fatalError("Return closed the prompt after clearing the name")
    }
    deferred.insertText("Changed", replacementRange: deferred.selectedRange())
    precondition(!action("Save").isEnabled)
    key("\r", 36)
    until("Return saves the committed name") {
      window.attachedSheet == nil && host.snapshot?.text(find("saved")!) == "Changed"
    }

    let retiring = open("Changed")
    let opening = dialogs.openAlerts.values.first!
    retiring.selectAll(nil)
    retiring.deleteBackward(nil)
    until("removed field") { find("name") == nil }
    until("retired prompt") { window.attachedSheet == nil && dialogs.openDialogCount == 0 }
    dialogs.finishAlert(opening, .alertFirstButtonReturn)
    precondition(host.snapshot?.text(find("saved")!) == "Changed")
    precondition(host.snapshot?.text(find("draft")!) == "")

    _ = open("", button: "commit", fieldID: "pending")
    let id = find("pending")!
    let field = host.views[id] as! NSTextField
    host.retireWindow()
    until("dismissal on retirement") { window.attachedSheet == nil && host.session == nil }
    guard dialogs.openDialogCount == 0, !dialogs.isExternallyHostedDialog(id),
      field.window === window, field.currentEditor() == nil
    else { fatalError("retirement left the prompt attached") }
  }
}
