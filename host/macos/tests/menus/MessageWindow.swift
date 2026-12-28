extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, let bar = NSApp.mainMenu else { fatalError("no app") }
    window.becomeKey()
    let keys = DialogKeys(host)
    let moved = keys.node("moved")
    func result() -> String? { host.snapshot?.text(moved) }
    func command(_ key: String, _ code: UInt16) -> Bool {
      let event = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0,
        windowNumber: window.windowNumber, context: nil, characters: key,
        charactersIgnoringModifiers: key, isARepeat: false, keyCode: code)!
      return bar.performKeyEquivalent(with: event)
    }
    let message = bar.item(withTitle: "Message")!.submenu!
    var commands = message.items
    if #available(macOS 14, *) {
      guard commands.first?.isSectionHeader == true, commands.first?.title == "Actions" else {
        fatalError("missing Actions heading \(commands)")
      }
      commands.removeFirst()
    }
    guard commands.map({ $0.isSeparatorItem ? "-" : $0.title }) == ["Reply", "-", "Move to"],
      command("r", 15), result() == "reply"
    else { fatalError("wrong Message rows \(message.items)") }
    let move = commands[2]
    guard let folders = move.submenu else {
      fatalError("Move to has no submenu in \(message.items)")
    }
    func rows(_ names: [String]) -> Bool {
      var items = folders.items
      if #available(macOS 14, *) {
        guard items.first?.isSectionHeader == true, items.first?.title == "Folders" else {
          return false
        }
        items.removeFirst()
      }
      return items.map { $0.isSeparatorItem ? "-" : $0.title } == names + ["-", "Trash"]
    }
    guard rows(["Inbox", "Archive"]), let inbox = folders.item(withTitle: "Inbox"),
      let trash = folders.item(withTitle: "Trash"), trash.keyEquivalent == "k",
      trash.keyEquivalentModifierMask == .command, command("k", 40), result() == "trash"
    else { fatalError("wrong folder rows or shortcut \(folders.items)") }

    folders.performActionForItem(at: folders.index(of: inbox))
    guard result() == "in", inbox.state == .on, !trash.isEnabled else {
      fatalError("stale folder state \(folders.items)")
    }
    func send(_ row: NSMenuItem) {
      precondition(NSApp.sendAction(row.action!, to: row.target, from: row))
    }
    send(trash)
    precondition(result() == "in")
    folders.performActionForItem(at: folders.indexOfItem(withTitle: "Archive"))
    precondition(result() == "ar" && inbox.state == .off && trash.isEnabled)

    keys.press("replace")
    guard move.submenu === folders, rows(["Saved", "Work"]),
      let work = folders.item(withTitle: "Work")
    else { fatalError("mounted menu did not follow folders \(folders.items)") }
    send(work)
    send(inbox)
    precondition(result() == "new")
    keys.press("lock")
    let liveTrash = folders.item(withTitle: "Trash")!
    send(liveTrash)
    keys.send("k", .command)
    precondition(!move.isEnabled && result() == "new")
    keys.press("lock")
    // Seed the original fault on the real menu and try its detached shortcut target.
    move.submenu = nil
    send(liveTrash)
    precondition(result() == "new")
    move.submenu = folders
    folders.update()
    precondition(rows(["Saved", "Work"]) && command("k", 40) && result() == "trash")
    precondition(keys.dialogs.openDialogIds.isEmpty)
  }
}
