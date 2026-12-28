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
      return items.map { $0.isSeparatorItem ? "-" : $0.title } == names + ["-", "Trash", "Keep"]
    }
    guard rows(["Inbox", "Archive"]), let inbox = folders.item(withTitle: "Inbox"),
      let trash = folders.item(withTitle: "Trash"), trash.keyEquivalent == "k",
      trash.keyEquivalentModifierMask == .command, command("k", 40), result() == "trash"
    else { fatalError("wrong folder rows or shortcut \(folders.items)") }

    keys.send("i", [])
    keys.check(result() == "keep", "printable i gave \(String(describing: result()))")
    precondition(command("r", 15) && result() == "reply")
    keys.send("u", [])
    keys.check(result() == "keep", "secondary printable shortcut ignored")
    keys.send("j", .command)
    keys.check(result() == "trash", "enabled secondary shortcut")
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

    keys.press("trim")
    keys.check(
      rows(["Archive"]) && folders.item(withTitle: "Trash") === trash,
      "removing Inbox displaced Trash")
    NotificationCenter.default.post(name: NSApplication.willHideNotification, object: NSApp)
    window.resignKey()
    keys.press("replace")
    keys.check(
      commands[0].title == "Reply" && rows(["Archive"]),
      "inactive window changed \(commands[0].title) or \(folders.items.map(\.title))")
    window.becomeKey()
    NotificationCenter.default.post(name: NSApplication.didBecomeActiveNotification, object: NSApp)
    keys.check(commands[0].title == "Respond", "stale command on return")
    keys.check(folders.item(withTitle: "Trash") === trash, "replaced unchanged trailing item")
    guard move.submenu === folders, rows(["Saved", "Work"]),
      let work = folders.item(withTitle: "Work")
    else { fatalError("mounted menu did not follow folders \(folders.items)") }
    send(work)
    send(inbox)
    precondition(result() == "new")
    let hide = bar.items[0].submenu!.items.first { $0.action == #selector(NSApplication.hide(_:)) }!
    keys.check(hide.keyEquivalent.isEmpty, "Keep did not claim Hide's key")
    keys.press("lock")
    keys.check(hide.keyEquivalent == "h", "disabled submenu kept Hide's key")
    let liveTrash = folders.item(withTitle: "Trash")!
    send(liveTrash)
    keys.check(!move.isEnabled && result() == "new", "disabled parent accepted click")
    keys.send("j", .command)
    keys.check(result() == "new", "disabled parent accepted secondary shortcut")
    keys.check(
      liveTrash.keyEquivalent.isEmpty && command("k", 40) && result() == "other",
      "disabled parent kept shared key")
    keys.press("lock")
    keys.check(hide.keyEquivalent.isEmpty, "Keep did not reclaim Hide's key")
    keys.check(command("k", 40) && result() == "trash", "reenabled parent lost key")
    send(work)
    // Seed the original fault on the real menu and try its detached shortcut target.
    move.submenu = nil
    send(liveTrash)
    precondition(result() == "new")
    move.submenu = folders
    folders.update()
    precondition(rows(["Saved", "Work"]) && command("k", 40) && result() == "trash")
    let menus = host.menuHostStorage as! MacMenuHost
    precondition(host.triggerContextMenu(for: keys.node("message"), at: .zero))
    if #available(macOS 14, *) {
      let first = menus.activeContextMenu?.items.first
      keys.check(first?.isSectionHeader == true && first?.title == "Actions", "context header")
      keys.press("rename")
      keys.check(message.items.first?.title == "Mail", "stale bar label")
      keys.check(folders.items.first?.title == "Destinations", "stale submenu label")
      keys.check(folders.item(withTitle: "Trash") === liveTrash, "header replaced Trash")
      keys.press("name")
      keys.check(message.items.first?.title == "Respond", "empty label left header")
      keys.press("name")
      keys.check(message.items.first?.title == "Mail", "missing restored header")
    }
    keys.press("menu")
    keys.check(move.submenu == nil, "detached menu still attached")
    keys.press("menu")
    keys.check(move.submenu != nil, "menu failed to reattach")
    precondition(keys.dialogs.openDialogIds.isEmpty)
    keys.press("add")
    let extra = bar.items.compactMap(\.submenu).compactMap { $0.item(withTitle: "Extra") }.first
    keys.check(extra?.submenu?.item(withTitle: "Saved") != nil, "new command missing submenu")
    keys.finish()
  }
}
